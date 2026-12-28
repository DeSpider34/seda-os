//! `seda materiel` : le matériel est-il bien reconnu ? Lecture seule, sans droits
//! particuliers et sans lancer de programme.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Verdict {
    Bon,
    Absent,
    /// Présent, mais aucun pilote ne s'en occupe.
    SansPilote,
}

struct Ligne {
    nom: &'static str,
    verdict: Verdict,
    detail: String,
}

fn propre(texte: &str) -> String {
    texte.trim().chars().filter(|c| !c.is_control()).take(90).collect()
}

fn lire(chemin: impl AsRef<Path>) -> String {
    fs::read_to_string(chemin).unwrap_or_default()
}

/// Contenu trié d'un dossier. Vide s'il n'existe pas.
fn dossiers(chemin: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        fs::read_dir(chemin).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

fn nom(chemin: &Path) -> String {
    chemin.file_name().map(|n| propre(&n.to_string_lossy())).unwrap_or_default()
}

/// Nom du pilote qui gère un périphérique.
fn pilote(peripherique: &Path) -> Option<String> {
    fs::read_link(peripherique.join("driver")).ok().map(|l| nom(&l))
}

/// Cartes son : « 0 [PCH ]: HDA-Intel - HDA Intel PCH ».
fn cartes_son(texte: &str) -> Vec<String> {
    texte
        .lines()
        .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        .filter_map(|l| l.split_once("]: "))
        .map(|(_, d)| propre(d.split_once(" - ").map_or(d, |(_, n)| n)))
        .collect()
}

fn avec(nom: &'static str, trouves: Vec<String>) -> Ligne {
    let verdict = if trouves.is_empty() { Verdict::Absent } else { Verdict::Bon };
    Ligne { nom, verdict, detail: trouves.join(", ") }
}

/// Classes PCI pour lesquelles l'absence de pilote gêne vraiment.
fn famille(classe: &str) -> Option<&'static str> {
    match classe.trim().trim_start_matches("0x").get(..4)? {
        "0300" | "0302" | "0380" => Some("carte graphique"),
        "0401" | "0403" => Some("son"),
        "0200" | "0280" => Some("réseau"),
        "0108" | "0106" => Some("disque"),
        _ => None,
    }
}

/// Une webcam crée plusieurs entrées (image, métadonnées) : on n'en montre qu'une.
fn webcams(sys: &Path) -> Vec<String> {
    let mut noms: Vec<String> = Vec::new();
    for d in dossiers(sys.join("class/video4linux")) {
        // « HP Camera: HP Camera » répète parfois son nom, coupé ou non.
        let nom = propre(&lire(d.join("name")));
        let nom = match nom.split_once(": ") {
            Some((a, b)) if a.starts_with(b.trim()) || b.trim().starts_with(a) => a.to_string(),
            _ => nom,
        };
        if !nom.is_empty() && !noms.contains(&nom) {
            noms.push(nom);
        }
    }
    noms
}

fn examiner(racine: &Path) -> Vec<Ligne> {
    let mut lignes = Vec::new();
    let sys = racine.join("sys");
    let asound = racine.join("proc/asound");
    lignes.push(avec("Son", cartes_son(&lire(asound.join("cards")))));

    let pcm = lire(asound.join("pcm"));
    let micros = pcm
        .lines()
        .filter(|l| l.contains("capture"))
        .filter_map(|l| l.split(": ").nth(1).map(propre))
        .collect();
    lignes.push(avec("Micro", micros));

    let (mut gpus, mut ecrans) = (Vec::new(), Vec::new());
    for d in dossiers(sys.join("class/drm")) {
        let n = nom(&d);
        if !n.starts_with("card") {
            continue;
        }
        if let Some((_, prise)) = n.split_once('-') {
            if lire(d.join("status")).trim() == "connected" {
                let mode = lire(d.join("modes")).lines().next().map(propre).unwrap_or_default();
                ecrans.push(format!("{prise} {mode}").trim().to_string());
            }
        } else if let Some(p) = pilote(&d.join("device")) {
            gpus.push(p);
        }
    }
    lignes.push(avec("Graphismes", gpus));
    lignes.push(avec("Écrans", ecrans));

    let reseau = |sans_fil: bool| {
        dossiers(sys.join("class/net"))
            .iter()
            .filter(|d| d.join("device").exists() && d.join("phy80211").exists() == sans_fil)
            .map(|d| pilote(&d.join("device")).map_or_else(|| nom(d), |p| format!("{} ({p})", nom(d))))
            .collect::<Vec<_>>()
    };
    lignes.push(avec("Wi-Fi", reseau(true)));
    lignes.push(avec("Câble réseau", reseau(false)));
    lignes.push(avec("Bluetooth", dossiers(sys.join("class/bluetooth")).iter().map(|d| nom(d)).collect()));
    lignes.push(avec(
        "Webcam",
        webcams(&sys),
    ));

    for d in dossiers(sys.join("bus/pci/devices")) {
        if let (Some(f), None) = (famille(&lire(d.join("class"))), pilote(&d)) {
            let id = |c: &str| propre(&lire(d.join(c))).trim_start_matches("0x").to_string();
            lignes.push(Ligne {
                nom: "Sans pilote",
                verdict: Verdict::SansPilote,
                detail: format!("{f}, {}:{} ({})", id("vendor"), id("device"), nom(&d)),
            });
        }
    }
    lignes
}

/// Texte affiché par `seda materiel`.
#[must_use]
pub fn rapport() -> String {
    mise_en_page(&examiner(Path::new("/")))
}

fn mise_en_page(lignes: &[Ligne]) -> String {
    let mut s = String::new();
    for l in lignes {
        let (signe, detail) = match l.verdict {
            Verdict::Bon => ("✔", l.detail.as_str()),
            Verdict::Absent => ("·", "rien trouvé"),
            Verdict::SansPilote => ("✘", l.detail.as_str()),
        };
        let _ = writeln!(s, "{signe} {:<14}{detail}", l.nom);
    }
    if lignes.iter().any(|l| l.verdict == Verdict::SansPilote) {
        s.push_str("\nUn appareil n'a pas de pilote. Essaie : sudo seda-pilotes\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    fn ecrire(racine: &Path, chemin: &str, texte: &str) {
        let p = racine.join(chemin);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, texte).unwrap();
    }

    fn portable() -> TempDir {
        let t = TempDir::new().unwrap();
        let r = t.path();
        ecrire(r, "proc/asound/cards", " 0 [sofhdadsp      ]: sof-hda-dsp - sof-hda-dsp\n                      HP-OMEN\n 1 [NVidia         ]: HDA-Intel - HDA NVidia\n");
        ecrire(r, "proc/asound/pcm", "00-00: HDA Analog (*) :  : playback 1 : capture 1\n00-06: DMIC (*) :  : capture 1\n01-03: HDMI 0 : HDMI 0 : playback 1\n");
        ecrire(r, "sys/class/drm/card1-HDMI-A-1/status", "connected\n");
        ecrire(r, "sys/class/drm/card1-HDMI-A-1/modes", "3440x1440\n1920x1080\n");
        ecrire(r, "sys/class/drm/card1-DP-1/status", "disconnected\n");
        ecrire(r, "sys/class/drm/card1/device/vendor", "0x8086\n");
        symlink("/pilotes/xe", r.join("sys/class/drm/card1/device/driver")).unwrap();
        ecrire(r, "sys/bus/pci/devices/0000:01:00.0/class", "0x030000\n");
        ecrire(r, "sys/bus/pci/devices/0000:01:00.0/vendor", "0x10de\n");
        ecrire(r, "sys/bus/pci/devices/0000:01:00.0/device", "0x2820\n");
        ecrire(r, "sys/bus/pci/devices/0000:00:1f.0/class", "0x060100\n");
        t
    }

    #[test]
    fn portable_complet() {
        let t = portable();
        let r = mise_en_page(&examiner(t.path()));
        assert!(r.contains("✔ Son           sof-hda-dsp, HDA NVidia"), "{r}");
        assert!(r.contains("DMIC"), "{r}");
        assert!(r.contains("✔ Graphismes    xe"), "{r}");
        assert!(r.contains("HDMI-A-1 3440x1440") && !r.contains("DP-1"), "{r}");
        assert!(r.contains("✘ Sans pilote   carte graphique, 10de:2820"), "{r}");
        assert_eq!(r.matches('✘').count(), 1, "le pont ISA n'a pas besoin de pilote");
    }

    #[test]
    fn webcam_une_seule_fois() {
        let t = TempDir::new().unwrap();
        for (i, n) in [(0, "HP Wide Vision HD Camera: HP Wi"), (1, "HP Wide Vision HD Camera: HP Wi"), (2, "Logitech C920")] {
            ecrire(t.path(), &format!("sys/class/video4linux/video{i}/name"), n);
        }
        let r = mise_en_page(&examiner(t.path()));
        assert!(r.contains("✔ Webcam        HP Wide Vision HD Camera, Logitech C920\n"), "{r}");
    }

    #[test]
    fn colonnes_alignees() {
        let t = portable();
        for l in mise_en_page(&examiner(t.path())).lines().take_while(|l| !l.is_empty()) {
            let debut: String = l.chars().take(16).collect();
            assert!(debut.ends_with(' ') && l.chars().nth(16).is_some_and(|c| c != ' '), "{l}");
        }
    }

    #[test]
    fn machine_vide() {
        let t = TempDir::new().unwrap();
        let r = mise_en_page(&examiner(t.path()));
        assert!(!r.contains('✔') && !r.contains('✘'), "{r}");
    }

    #[test]
    fn contenu_hostile() {
        let t = TempDir::new().unwrap();
        ecrire(t.path(), "proc/asound/cards", " 0 [x]: a - \x1b[2J\x07méchant\n]: \n0 ]: \n");
        ecrire(t.path(), "sys/bus/pci/devices/z/class", "0x");
        ecrire(t.path(), "sys/bus/pci/devices/é/class", "éééé");
        assert!(!mise_en_page(&examiner(t.path())).contains('\x1b'));
    }

    #[test]
    fn vraie_machine() {
        assert!(rapport().contains("Son"));
    }
}
