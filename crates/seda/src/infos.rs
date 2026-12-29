//! `seda info` : résumé de la machine, lu dans les fichiers du système.

use std::fs;

const LOGO: &str = include_str!("logo.txt");

/// Valeur d'une clé de `os-release`, sans guillemets.
fn cle<'a>(texte: &'a str, nom: &str) -> Option<&'a str> {
    texte
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| *k == nom)
        .map(|(_, v)| v.trim().trim_matches('"'))
}

/// Retire les caractères de contrôle : un fichier trafiqué ne peut pas
/// envoyer de séquences au terminal.
fn propre(texte: &str) -> String {
    texte.trim().chars().filter(|c| !c.is_control()).take(60).collect()
}

fn duree(secondes: u64) -> String {
    let (j, h, m) = (secondes / 86400, secondes / 3600 % 24, secondes / 60 % 60);
    match (j, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m:02}"),
        _ => format!("{j} j {h} h"),
    }
}

/// Mémoire utilisée et totale, en Go, d'après `/proc/meminfo`.
fn memoire(texte: &str) -> Option<String> {
    let ko = |nom: &str| -> Option<u64> {
        texte.lines().find_map(|l| l.strip_prefix(nom))?.split_whitespace().next()?.parse().ok()
    };
    let (total, libre) = (ko("MemTotal:")?, ko("MemAvailable:")?);
    let dixiemes = |v: u64| v * 10 / 1_048_576;
    let (u, t) = (dixiemes(total.saturating_sub(libre)), dixiemes(total));
    Some(format!("{},{} sur {},{} Go", u / 10, u % 10, t / 10, t % 10))
}

fn lignes() -> Vec<(&'static str, String)> {
    let lire = |chemin: &str| fs::read_to_string(chemin).unwrap_or_default();
    let os = lire("/etc/os-release");
    let mut l = Vec::new();
    let mut ajouter = |nom, valeur: Option<String>| {
        if let Some(v) = valeur.map(|v| propre(&v)).filter(|v| !v.is_empty()) {
            l.push((nom, v));
        }
    };
    ajouter("système", cle(&os, "PRETTY_NAME").map(String::from));
    ajouter("noyau", Some(format!("Linux {}", lire("/proc/sys/kernel/osrelease"))));
    ajouter("machine", Some(lire("/sys/devices/virtual/dmi/id/product_name")));
    ajouter(
        "allumé",
        lire("/proc/uptime").split('.').next().and_then(|s| s.parse().ok()).map(duree),
    );
    ajouter("mémoire", memoire(&lire("/proc/meminfo")));
    let e = crate::etat();
    ajouter("mode", Some(e.mode.texte().into()));
    ajouter("barre", e.disposition.map(|d| match d {
        crate::Disposition::Dock => "fine en haut, dock en bas".into(),
        crate::Disposition::Barre => "unique, en bas".into(),
        crate::Disposition::Toile => "fondue en haut, applis sur l'Orbe".into(),
    }));
    l
}

/// Met le logo à gauche et les informations à droite.
#[must_use]
pub fn afficher(couleurs: bool) -> String {
    let accent = crate::etat().couleur.map_or(seda_theme::PALETTES[0].accent_sombre, |c| c.palette().accent_sombre);
    let [r, v, b] = [16, 8, 0].map(|d| accent >> d & 255);
    let (violet, fin) = if couleurs {
        (format!("\x1b[38;2;{r};{v};{b}m"), "\x1b[0m")
    } else {
        (String::new(), "")
    };
    let infos = lignes();
    let logo: Vec<&str> = LOGO.lines().collect();
    let decalage = logo.len().saturating_sub(infos.len()) / 2;
    let mut sortie = String::from("\n");
    for i in 0..logo.len().max(infos.len() + decalage) {
        let dessin = logo.get(i).copied().unwrap_or("");
        let vide = " ".repeat(18_usize.saturating_sub(dessin.chars().count()));
        sortie.push_str(&format!("  {violet}{dessin}{fin}{vide}"));
        if let Some((nom, valeur)) = i.checked_sub(decalage).and_then(|i| infos.get(i)) {
            sortie.push_str(&format!("   {violet}{nom:<9}{fin}{valeur}"));
        }
        sortie.truncate(sortie.trim_end().len());
        sortie.push('\n');
    }
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_os_release() {
        let t = "NAME=\"Seda OS\"\nPRETTY_NAME=\"Seda OS 0.2\"\nLIGNE BIZARRE\n";
        assert_eq!(cle(t, "PRETTY_NAME"), Some("Seda OS 0.2"));
        assert_eq!(cle(t, "ABSENT"), None);
        assert_eq!(cle("", "NAME"), None);
    }

    #[test]
    fn sequences_de_terminal_neutralisees() {
        assert_eq!(propre("Seda\x1b[2J\x07 OS\n"), "Seda[2J OS");
        assert_eq!(propre(&"x".repeat(5000)).len(), 60);
    }

    #[test]
    fn durees() {
        assert_eq!(duree(59), "0 min");
        assert_eq!(duree(3_660), "1 h 01");
        assert_eq!(duree(200_000), "2 j 7 h");
    }

    #[test]
    fn memoire_lisible() {
        let t = "MemTotal:       32768000 kB\nMemFree: 1 kB\nMemAvailable:   16384000 kB\n";
        assert_eq!(memoire(t).as_deref(), Some("15,6 sur 31,2 Go"));
        assert_eq!(memoire("n'importe quoi"), None);
        assert!(memoire("MemTotal: 1 kB\nMemAvailable: 9 kB").is_some());
    }

    #[test]
    fn sans_couleur_pas_de_sequence() {
        assert!(!afficher(false).contains('\x1b'));
        assert!(afficher(true).contains('\x1b'));
    }
}
