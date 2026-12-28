//! Mises à jour : ce qui est disponible, et l'avancement de l'installation.
//!
//! Cette partie ne fait que lire. L'installation est faite par le service système
//! `seda-maj`, qui continue même si la fenêtre se ferme : couper apt en plein travail
//! laisserait un système à moitié installé.

use std::path::Path;
use std::process::Command;
use std::{fs, io};

const ETAT: &str = "/run/seda-maj/etat";
const REDEMARRER: &str = "/run/reboot-required";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Famille {
    Securite,
    Seda,
    Demarrage,
    Bureau,
    Autre,
}

impl Famille {
    #[must_use]
    pub const fn titre(self) -> &'static str {
        match self {
            Self::Securite => "Sécurité",
            Self::Seda => "Seda OS",
            Self::Demarrage => "Noyau et pilotes",
            Self::Bureau => "Bureau",
            Self::Autre => "Autres programmes",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paquet {
    pub nom: String,
    pub ancienne: String,
    pub nouvelle: String,
    pub famille: Famille,
}

/// Lit la simulation d'apt : « Inst nom [ancienne] (nouvelle Origine [arch]) ».
#[must_use]
pub fn lire_simulation(texte: &str) -> Vec<Paquet> {
    let mut v: Vec<Paquet> = texte.lines().filter_map(ligne).collect();
    v.sort_by(|a, b| (a.famille, &a.nom).cmp(&(b.famille, &b.nom)));
    v.dedup_by(|a, b| a.nom == b.nom);
    v
}

fn ligne(l: &str) -> Option<Paquet> {
    let (nom, reste) = l.strip_prefix("Inst ")?.split_once(' ')?;
    let (ancienne, reste) = match reste.strip_prefix('[') {
        Some(r) => r.split_once("] ")?,
        None => ("", reste),
    };
    let (nouvelle, origine) = reste.strip_prefix('(')?.split_once(' ')?;
    let nom = nom.split(':').next()?;
    let commence = |debuts: &[&str]| debuts.iter().any(|d| nom.starts_with(d));
    let famille = if origine.contains("-security") {
        Famille::Securite
    } else if commence(&["seda-"]) {
        Famille::Seda
    } else if commence(&["linux-", "firmware-", "intel-microcode", "amd64-microcode", "mesa-", "nvidia-"]) {
        Famille::Demarrage
    } else if commence(&["cosmic-", "xdg-desktop-portal"]) {
        Famille::Bureau
    } else {
        Famille::Autre
    };
    Some(Paquet { nom: nom.into(), ancienne: ancienne.into(), nouvelle: nouvelle.into(), famille })
}

/// Mises à jour disponibles d'après la dernière liste téléchargée. Peut durer deux secondes.
///
/// # Errors
/// Si apt ne répond pas.
pub fn disponibles() -> io::Result<Vec<Paquet>> {
    let s = Command::new("/usr/bin/apt-get")
        .args(["-s", "-o", "Debug::NoLocking=1", "--with-new-pkgs", "upgrade"])
        .env("LC_ALL", "C")
        .output()?;
    if s.status.success() {
        Ok(lire_simulation(&String::from_utf8_lossy(&s.stdout)))
    } else {
        let e = String::from_utf8_lossy(&s.stderr);
        Err(io::Error::other(e.lines().next().unwrap_or("apt ne répond pas").to_string()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Avancement {
    /// Aucune installation en cours.
    Repos,
    /// Pourcentage et étape en cours.
    EnCours(f32, String),
    Fini,
    Erreur(String),
}

/// Lit l'état écrit par le service : « encours 42.5 texte », « fini » ou « erreur texte ».
#[must_use]
pub fn lire_avancement(texte: &str) -> Avancement {
    let propre = |t: &str| t.chars().filter(|c| !c.is_control()).take(160).collect::<String>();
    let l = texte.lines().next().unwrap_or_default();
    match l.split_once(' ').unwrap_or((l, "")) {
        ("encours", reste) => {
            let (n, etape) = reste.split_once(' ').unwrap_or((reste, ""));
            let n = n.parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(0.0);
            Avancement::EnCours(n.clamp(0.0, 100.0), propre(etape))
        }
        ("fini", _) => Avancement::Fini,
        ("erreur", reste) => Avancement::Erreur(propre(reste)),
        _ => Avancement::Repos,
    }
}

#[must_use]
pub fn avancement() -> Avancement {
    lire_avancement(&fs::read_to_string(ETAT).unwrap_or_default())
}

#[must_use]
pub fn redemarrage_utile() -> bool {
    Path::new(REDEMARRER).exists()
}

/// Date de la copie de sécurité la plus récente, « 28/12/2026 à 01:32 ».
#[must_use]
pub fn derniere_copie() -> Option<String> {
    derniere_copie_dans(Path::new("/boot/seda"))
}

fn derniere_copie_dans(dossier: &Path) -> Option<String> {
    let plus_recente = fs::read_dir(dossier)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| {
            n.len() == 15 && n.bytes().enumerate().all(|(i, c)| if i == 8 { c == b'-' } else { c.is_ascii_digit() })
        })
        .max()?;
    let t = &plus_recente;
    Some(format!("{}/{}/{} à {}:{}", &t[6..8], &t[4..6], &t[..4], &t[9..11], &t[11..13]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMULATION: &str = "NOTE: This is only a simulation!\nReading package lists...\n\
Inst libssl3t64 [3.5.1-1] (3.5.1-1ubuntu1 Ubuntu:26.04/resolute-security [amd64])\n\
Inst vim [2:9.1] (2:9.2 Ubuntu:26.04/resolute-updates [amd64])\n\
Inst linux-image-7.0.0-60-generic (7.0.0-60.60 Ubuntu:26.04/resolute-updates [amd64])\n\
Inst seda-bureau [0.4] (0.5 Seda OS:stable [amd64])\n\
Inst cosmic-term [1.0] (1.1 pop-os-release:26.04/resolute [amd64])\n\
Inst cosmic-term [1.0] (1.1 pop-os-release:26.04/resolute [amd64])\n\
Conf vim (2:9.2 Ubuntu:26.04/resolute-updates [amd64])\nInst\nInst x\nInst x [y\n";

    #[test]
    fn simulation() {
        let v = lire_simulation(SIMULATION);
        let noms: Vec<&str> = v.iter().map(|p| p.nom.as_str()).collect();
        assert_eq!(noms, ["libssl3t64", "seda-bureau", "linux-image-7.0.0-60-generic", "cosmic-term", "vim"]);
        assert_eq!(v[0].famille, Famille::Securite);
        assert_eq!((v[1].ancienne.as_str(), v[1].nouvelle.as_str()), ("0.4", "0.5"));
        assert_eq!(v[2].ancienne, "");
        assert!(lire_simulation("").is_empty());
    }

    #[test]
    fn avancements() {
        assert_eq!(lire_avancement("encours 42.5 Installation de vim\n"), Avancement::EnCours(42.5, "Installation de vim".into()));
        assert_eq!(lire_avancement("encours 900 x"), Avancement::EnCours(100.0, "x".into()));
        assert_eq!(lire_avancement("encours NaN"), Avancement::EnCours(0.0, String::new()));
        assert_eq!(lire_avancement("fini"), Avancement::Fini);
        assert_eq!(lire_avancement("erreur plus de place\x1b[2J"), Avancement::Erreur("plus de place[2J".into()));
        assert_eq!(lire_avancement(""), Avancement::Repos);
    }

    #[test]
    fn copie_la_plus_recente() {
        let t = tempfile::TempDir::new().unwrap();
        assert_eq!(derniere_copie_dans(t.path()), None);
        for n in ["20261101-080000", "20261228-013245", "99999999", "zzzzzzzz-zzzzzz", "éé"] {
            fs::create_dir(t.path().join(n)).unwrap();
        }
        assert_eq!(derniere_copie_dans(t.path()).unwrap(), "28/12/2026 à 01:32");
    }
}
