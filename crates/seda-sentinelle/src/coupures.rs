//! Coupure du réseau d'une appli : règles nftables visant son groupe systemd.

use crate::applis;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Assez pour n'importe qui, et borne le travail du service.
pub const MAXIMUM: usize = 256;

/// Un chemin de groupe que l'on accepte d'écrire dans une règle.
fn sur(chemin: &str) -> bool {
    chemin.len() < 1024
        && !chemin.split('/').any(|p| p.is_empty() || p == "." || p == "..")
        && chemin
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@' | b':' | b'\\' | b'/'))
}

/// Groupe d'une appli : son chemin, et son numéro. Fermée puis rouverte, une appli garde le
/// même chemin mais change de numéro, et la règle est à refaire.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Groupe {
    pub chemin: String,
    pub numero: u64,
}

/// Groupes ouverts en ce moment par les applis coupées d'une personne.
#[must_use]
pub fn groupes(racine: &Path, uid: u32, coupees: &BTreeSet<String>) -> Vec<Groupe> {
    let dossier = applis::dossier(uid);
    let mut v: Vec<Groupe> = fs::read_dir(racine.join(&dossier))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let nom = e.file_name().into_string().ok()?;
            let chemin = format!("{dossier}/{nom}");
            (coupees.contains(&applis::du_groupe(&nom)?) && sur(&chemin)).then_some(())?;
            Some(Groupe { chemin, numero: e.metadata().ok()?.ino() })
        })
        .collect();
    v.sort();
    v
}

/// Toutes les règles, remplacées d'un seul coup : il n'y a jamais d'instant sans protection.
///
/// La boucle locale reste ouverte, sauf vers le service des noms : une appli coupée ne peut
/// pas faire sortir de données par ses demandes de noms.
#[must_use]
pub fn regles(groupes: &[Groupe]) -> String {
    let liste = if groupes.is_empty() {
        String::new()
    } else {
        let v: Vec<String> = groupes.iter().map(|g| format!("\"{}\"", g.chemin)).collect();
        format!("        elements = {{ {} }}\n", v.join(", "))
    };
    format!(
        "table inet seda_sentinelle\n\
         delete table inet seda_sentinelle\n\
         table inet seda_sentinelle {{\n    \
             set coupees {{\n        type cgroupsv2\n{liste}    }}\n    \
             chain couper {{\n        \
                 oifname \"lo\" meta l4proto {{ tcp, udp }} th dport 53 counter reject\n        \
                 oifname \"lo\" accept\n        \
                 counter reject with icmpx type admin-prohibited\n    \
             }}\n    \
             chain sortie {{\n        \
                 type filter hook output priority filter - 5; policy accept;\n        \
                 socket cgroupv2 level 5 @coupees jump couper\n    \
             }}\n\
         }}\n"
    )
}

/// Applis coupées, gardées d'un démarrage à l'autre. Un fichier par personne.
pub struct Memoire(PathBuf);

impl Memoire {
    #[must_use]
    pub fn nouvelle(dossier: impl Into<PathBuf>) -> Self {
        Self(dossier.into())
    }

    #[must_use]
    pub fn lire(&self, uid: u32) -> BTreeSet<String> {
        fs::read_to_string(self.0.join(uid.to_string()))
            .unwrap_or_default()
            .lines()
            .filter(|l| applis::valable(l))
            .take(MAXIMUM)
            .map(String::from)
            .collect()
    }

    /// Personnes qui ont coupé au moins une appli.
    #[must_use]
    pub fn personnes(&self) -> Vec<u32> {
        let noms = fs::read_dir(&self.0).into_iter().flatten().flatten();
        let mut v: Vec<u32> = noms.filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        v.retain(|u| !self.lire(*u).is_empty());
        v.sort_unstable();
        v
    }

    /// # Errors
    /// Si le disque refuse l'écriture, ou si la liste est pleine.
    pub fn changer(&self, uid: u32, cle: &str, coupee: bool) -> io::Result<()> {
        if !applis::valable(cle) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "appli inconnue"));
        }
        let mut v = self.lire(uid);
        if coupee {
            v.insert(cle.into());
        } else {
            v.remove(cle);
        }
        if v.len() > MAXIMUM {
            return Err(io::Error::other("trop d'applis coupées"));
        }
        let texte: String = v.iter().map(|c| format!("{c}\n")).collect();
        let provisoire = self.0.join(format!(".{uid}"));
        fs::write(&provisoire, texte)?;
        fs::rename(provisoire, self.0.join(uid.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> BTreeSet<String> {
        l.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn seuls_les_groupes_coupes_sont_vises() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join(applis::dossier(1000));
        for g in [r"app-app\x2dfirefox.slice", "app-flatpak-firefox-12.scope", r"app-app\x2dsteam.slice", "dbus.service"] {
            fs::create_dir_all(a.join(g)).unwrap();
        }
        fs::write(a.join("cgroup.procs"), "").unwrap();
        let g = groupes(d.path(), 1000, &v(&["firefox"]));
        assert_eq!(g.len(), 2, "{g:?}");
        assert!(g.iter().all(|x| x.chemin.contains("firefox") && x.chemin.split('/').count() == 5), "le niveau de la règle est 5");
        // Rouverte, l'appli a un nouveau groupe au même endroit.
        let chemin = a.join(r"app-app\x2dfirefox.slice");
        fs::rename(&chemin, d.path().join("ancien")).unwrap();
        fs::create_dir(&chemin).unwrap();
        assert_ne!(groupes(d.path(), 1000, &v(&["firefox"])), g);
        assert!(groupes(d.path(), 1000, &v(&[])).is_empty());
        assert!(groupes(d.path(), 1001, &v(&["firefox"])).is_empty());
    }

    #[test]
    fn chemins_surs() {
        assert!(sur(r"user.slice/user-1.slice/user@1.service/app.slice/app-app\x2dx.slice"));
        for mauvais in ["", "a//b", "a/../b", "a\"b", "a b", "a\nb", "a{b", "/a"] {
            assert!(!sur(mauvais), "{mauvais:?}");
        }
    }

    #[test]
    fn regles_completes() {
        let r = regles(&["a/b", "c/d"].map(|c| Groupe { chemin: c.into(), numero: 1 }));
        assert!(r.contains(r#"elements = { "a/b", "c/d" }"#), "{r}");
        assert_eq!(r.matches('{').count(), r.matches('}').count());
        assert!(!regles(&[]).contains("elements"));
        assert!(r.starts_with("table inet seda_sentinelle\ndelete table"), "remplacement d'un seul coup");
    }

    #[test]
    fn memoire_fidele_et_prudente() {
        let d = tempfile::tempdir().unwrap();
        let m = Memoire::nouvelle(d.path());
        assert!(m.lire(1000).is_empty() && m.personnes().is_empty());
        m.changer(1000, "firefox", true).unwrap();
        m.changer(1000, "steam", true).unwrap();
        m.changer(1000, "firefox", true).unwrap();
        assert_eq!(m.lire(1000), v(&["firefox", "steam"]));
        assert!(m.lire(1001).is_empty(), "chacun sa liste");
        assert_eq!(m.personnes(), [1000]);
        m.changer(1000, "firefox", false).unwrap();
        m.changer(1000, "steam", false).unwrap();
        m.changer(1000, "jamais.vue", false).unwrap();
        assert!(m.personnes().is_empty());
        for mauvais in ["", "../x", "a b", "a\nb"] {
            assert!(m.changer(1000, mauvais, true).is_err());
        }
        fs::write(d.path().join("1000"), "firefox\n../../etc\n\n\"x\n").unwrap();
        assert_eq!(m.lire(1000), v(&["firefox"]), "un fichier abîmé ne casse rien");
        for i in 0..MAXIMUM {
            m.changer(7, &format!("a{i}"), true).unwrap();
        }
        assert!(m.changer(7, "trop", true).is_err());
    }
}
