//! Sentinelle : voir quelle appli parle à quel serveur, et couper celle que l'on veut.
//!
//! La lecture se fait sans aucun droit, par la fenêtre. Seule la coupure demande un
//! service privilégié, `seda-sentinelle`, à qui l'on parle par une prise locale. Il ne sait
//! faire que quatre choses, et seulement pour les applis de la personne qui demande.

pub mod applis;
pub mod connexions;
pub mod coupures;
pub mod noms;

use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const PRISE: &str = "/run/seda-sentinelle/prise";
/// Aucune demande n'approche cette taille.
pub const DEMANDE: u64 = 8 * 1024;
/// Adresses acceptées dans une seule demande de noms.
pub const ADRESSES: usize = 100;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Demande {
    Liste,
    Changer(String, bool),
    Noms(Vec<IpAddr>),
}

impl Demande {
    /// Lecture stricte : au moindre doute, la demande est refusée.
    #[must_use]
    pub fn lire(ligne: &str) -> Option<Self> {
        let mut mots = ligne.trim_end_matches('\n').split(' ');
        let d = match mots.next()? {
            "liste" => Self::Liste,
            m @ ("couper" | "rendre") => {
                Self::Changer(mots.next().filter(|c| applis::valable(c))?.into(), m == "couper")
            }
            "noms" => {
                let v: Vec<IpAddr> = mots.by_ref().map(|m| m.parse().ok()).collect::<Option<_>>()?;
                return (!v.is_empty() && v.len() <= ADRESSES).then_some(Self::Noms(v));
            }
            _ => return None,
        };
        mots.next().is_none().then_some(d)
    }

    #[must_use]
    pub fn ecrire(&self) -> String {
        match self {
            Self::Liste => "liste\n".into(),
            Self::Changer(c, true) => format!("couper {c}\n"),
            Self::Changer(c, false) => format!("rendre {c}\n"),
            Self::Noms(v) => format!("noms {}\n", v.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")),
        }
    }
}

fn demander(d: &Demande) -> io::Result<String> {
    let mut prise =
        UnixStream::connect(PRISE).map_err(|e| io::Error::new(e.kind(), "le service Sentinelle ne répond pas"))?;
    prise.set_read_timeout(Some(Duration::from_secs(5)))?;
    prise.set_write_timeout(Some(Duration::from_secs(5)))?;
    prise.write_all(d.ecrire().as_bytes())?;
    let mut r = String::new();
    prise.take(256 * 1024).read_to_string(&mut r)?;
    match r.strip_prefix("erreur ") {
        Some(e) => Err(io::Error::other(e.trim().to_string())),
        None => Ok(r),
    }
}

/// Applis coupées.
///
/// # Errors
/// Si le service ne répond pas.
pub fn coupees() -> io::Result<BTreeSet<String>> {
    Ok(demander(&Demande::Liste)?.lines().filter(|l| applis::valable(l)).map(String::from).collect())
}

/// Coupe ou rend le réseau à une appli. L'effet est immédiat, et survit au redémarrage.
///
/// # Errors
/// Si le service ne répond pas, ou refuse.
pub fn changer(cle: &str, coupee: bool) -> io::Result<()> {
    demander(&Demande::Changer(cle.into(), coupee)).map(|_| ())
}

/// Noms connus pour ces adresses. Celles sans nom sont absentes de la réponse.
#[must_use]
pub fn noms(ips: &[IpAddr]) -> HashMap<IpAddr, String> {
    let mut v = HashMap::new();
    for lot in ips.chunks(ADRESSES) {
        let Ok(r) = demander(&Demande::Noms(lot.to_vec())) else { break };
        v.extend(r.lines().filter_map(|l| {
            let (ip, nom) = l.split_once(' ')?;
            Some((ip.parse().ok()?, nom.to_string()))
        }));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour() {
        let ips = vec!["9.9.9.9".parse().unwrap(), "2001:db8::1".parse().unwrap()];
        for d in [Demande::Liste, Demande::Changer("firefox".into(), true), Demande::Changer("a.b_c".into(), false), Demande::Noms(ips)] {
            assert_eq!(Demande::lire(&d.ecrire()), Some(d));
        }
    }

    #[test]
    fn demandes_refusees() {
        for x in ["", "\n", "liste tout", "couper", "couper ", "couper a b", "couper ../x", "couper a\"b", "rendre a;b",
            "noms", "noms x", "noms 1.2.3.4 ", "LISTE", "arreter"] {
            assert_eq!(Demande::lire(x), None, "{x:?}");
        }
        let trop = format!("noms{}", " 1.2.3.4".repeat(ADRESSES + 1));
        assert_eq!(Demande::lire(&trop), None);
        assert!(trop.len() < usize::try_from(DEMANDE).unwrap());
        // La plus longue demande permise tient dans la limite de lecture.
        assert!(5 + ADRESSES * 40 < usize::try_from(DEMANDE).unwrap());
    }
}
