//! Noms et textes : tout ce qui se vérifie sans toucher au disque.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// Nom d'une copie : « 20261228-013245 », en heure locale. Sert de nom de dossier et
/// d'argument au démarrage : tout autre texte est refusé.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Id(String);

impl Id {
    pub fn lire(texte: &str) -> Option<Self> {
        let o = texte.as_bytes();
        let chiffres = |s: &[u8]| s.iter().all(u8::is_ascii_digit);
        let bon = o.len() == 15 && chiffres(&o[..8]) && o[8] == b'-' && chiffres(&o[9..]);
        bon.then(|| Self(texte.to_string()))
    }

    /// Depuis une date en secondes, décalée de l'heure locale.
    pub fn du(secondes: i64) -> Self {
        let jours = secondes.div_euclid(86_400);
        let reste = secondes.rem_euclid(86_400);
        let (a, m, j) = date(jours);
        Self(format!("{a:04}{m:02}{j:02}-{:02}{:02}{:02}", reste / 3600, reste / 60 % 60, reste % 60))
    }

    /// « 28/12/2026 à 01:32 »
    pub fn lisible(&self) -> String {
        let t = &self.0;
        format!("{}/{}/{} à {}:{}", &t[6..8], &t[4..6], &t[..4], &t[9..11], &t[11..13])
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Jours depuis 1970 → (année, mois, jour). Algorithme de Howard Hinnant.
fn date(jours: i64) -> (i64, i64, i64) {
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let je = z.rem_euclid(146_097);
    let ae = (je - je / 1460 + je / 36_524 - je / 146_096) / 365;
    let ja = je - (365 * ae + ae / 4 - ae / 100);
    let mp = (5 * ja + 2) / 153;
    let j = ja - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (ae + ere * 400 + i64::from(m <= 2), m, j)
}

pub fn maintenant() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Système de fichiers de la racine, lu dans /proc/self/mountinfo.
#[derive(Debug, Eq, PartialEq)]
pub struct Racine {
    /// Sous-volume monté, par exemple « /@ ».
    pub volume: String,
    pub appareil: String,
}

pub fn racine_btrfs(mountinfo: &str) -> Option<Racine> {
    // La dernière ligne qui concerne « / » est celle qui est visible.
    mountinfo.lines().rev().find_map(|l| {
        let (gauche, droite) = l.split_once(" - ")?;
        let mut g = gauche.split(' ').skip(3);
        let (volume, point) = (g.next()?, g.next()?);
        if point != "/" {
            return None;
        }
        let mut d = droite.split(' ');
        let (fs, appareil) = (d.next()?, d.next()?);
        Some((fs == "btrfs").then(|| Racine { volume: volume.into(), appareil: appareil.into() }))
    })?
}

/// Valeur d'un argument du noyau.
pub fn argument<'a>(cmdline: &'a str, nom: &str) -> Option<&'a str> {
    cmdline.split_ascii_whitespace().find_map(|a| a.strip_prefix(nom)?.strip_prefix('='))
}

/// Ce qu'apt transmet avant d'installer (« VERSION 3 ») : y a-t-il un paquet remplacé
/// ou retiré ? Une simple installation n'abîme rien et ne mérite pas de copie.
pub fn change_l_existant(entree: &str) -> bool {
    let mut lignes = entree.lines();
    let version = lignes.next().and_then(|l| l.strip_prefix("VERSION "));
    // Les réglages d'apt suivent, jusqu'à une ligne vide.
    let paquets: Vec<&str> = lignes.skip_while(|l| !l.is_empty()).skip(1).collect();
    let ancienne = match version {
        Some("3") => 1,
        Some("2") => 1,
        // Forme inconnue : mieux vaut une copie de trop.
        _ => return true,
    };
    paquets.iter().any(|l| {
        l.split(' ').nth(ancienne).is_some_and(|v| v != "-") && !l.ends_with(" **CONFIGURE**")
    })
}

/// Noyau à démarrer pour une copie.
pub struct Noyau<'a> {
    /// Dossier du noyau, vu depuis GRUB.
    pub dossier: String,
    pub version: &'a str,
}

/// Entrée du menu de démarrage d'une copie.
pub fn entree_grub(id: &Id, motif: &str, noyau: &Noyau, racine: &str, options: &str) -> String {
    let Noyau { dossier, version } = noyau;
    format!(
        "menuentry \"{} - {}\" --class seda {{\n\
         \tlinux {dossier}/vmlinuz-{version} root={racine} ro rootflags=subvol=@copies/{id} seda.retour={id} {options}\n\
         \tinitrd {dossier}/initrd.img-{version}\n}}\n",
        id.lisible().replace(" à ", " "),
        sans_accent(&propre(motif)),
    )
}

/// Texte sans danger dans un fichier GRUB, qui sait exécuter des commandes.
pub fn propre(texte: &str) -> String {
    texte.chars().filter(|c| c.is_alphanumeric() || " .,-'".contains(*c)).take(60).collect()
}

/// Avec Secure Boot, la police du menu de démarrage ne connaît pas les accents.
fn sans_accent(texte: &str) -> String {
    texte
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            _ if c.is_ascii() => c,
            _ => ' ',
        })
        .collect()
}

/// Une version de noyau ne contient que ces caractères.
pub fn version_valide(v: &str) -> bool {
    !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiants() {
        assert_eq!(Id::du(0).to_string(), "19700101-000000");
        assert_eq!(Id::du(1_798_421_565).to_string(), "20261228-013245");
        assert_eq!(Id::du(951_782_400).to_string(), "20000229-000000");
        assert_eq!(Id::du(1_798_421_565).lisible(), "28/12/2026 à 01:32");
        for mauvais in ["", "20261228_013245", "20261228-01324", "../../etc/passwd", "2026122é-13245", "20261228-0132455"] {
            assert!(Id::lire(mauvais).is_none(), "{mauvais}");
        }
        assert!(Id::lire("20261228-013245").is_some());
    }

    #[test]
    fn racine() {
        let m = "22 1 0:20 /@ / rw,noatime shared:1 - btrfs /dev/mapper/luks-ab rw,subvol=/@\n\
                 23 22 0:20 /@home /home rw - btrfs /dev/mapper/luks-ab rw\n";
        assert_eq!(racine_btrfs(m), Some(Racine { volume: "/@".into(), appareil: "/dev/mapper/luks-ab".into() }));
        assert_eq!(racine_btrfs("22 1 8:2 / / rw - ext4 /dev/sda2 rw\n"), None);
        assert_eq!(racine_btrfs(""), None);
        assert_eq!(racine_btrfs("n'importe quoi - - -\n"), None);
    }

    #[test]
    fn arguments_du_noyau() {
        let c = "BOOT_IMAGE=/vmlinuz root=UUID=ab seda.retour=20261228-013245 quiet\n";
        assert_eq!(argument(c, "seda.retour"), Some("20261228-013245"));
        assert_eq!(argument(c, "root"), Some("UUID=ab"));
        assert_eq!(argument("seda.retour.x=1", "seda.retour"), None);
    }

    #[test]
    fn copie_seulement_si_un_paquet_change() {
        let t = |p: &str| format!("VERSION 3\nAPT::Architecture=amd64\n\n{p}\n");
        assert!(!change_l_existant(&t("sl - - none < 5.02 amd64 none /var/cache/apt/sl.deb")));
        assert!(change_l_existant(&t("bash 5.2 amd64 none < 5.3 amd64 none /var/cache/apt/bash.deb")));
        assert!(change_l_existant(&t("sl 5.02 amd64 none > - - none **REMOVE**")));
        assert!(!change_l_existant(&t("sl 5.02 amd64 none < 5.02 amd64 none **CONFIGURE**")));
        assert!(change_l_existant("VERSION 9\n\n"));
        assert!(change_l_existant(""));
    }

    #[test]
    fn grub_ne_peut_rien_executer() {
        let id = Id::lire("20261228-013245").unwrap();
        let n = Noyau { dossier: "/seda/20261228-013245".into(), version: "7.0.0-56-generic" };
        let e = entree_grub(&id, "avant \"}; reboot; é $x `y`\n", &n, "/dev/mapper/luks-ab", "quiet splash");
        assert!(e.starts_with("menuentry \"28/12/2026 01:32 - avant"), "{e}");
        assert!(e.is_ascii(), "{e}");
        assert_eq!(e.matches('"').count(), 2);
        assert!(!e.contains('$') && !e.contains('`') && !e.contains("; "), "{e}");
        assert!(e.contains("rootflags=subvol=@copies/20261228-013245 seda.retour=20261228-013245 quiet splash\n"));
        assert!(e.contains("initrd /seda/20261228-013245/initrd.img-7.0.0-56-generic\n"));
    }

    #[test]
    fn versions_de_noyau() {
        assert!(version_valide("7.0.0-56-generic"));
        assert!(!version_valide("7 ; reboot") && !version_valide("") && !version_valide("a/b"));
    }
}
