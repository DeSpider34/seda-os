//! Connexions ouvertes en ce moment, lues dans `/proc`, sans aucun droit particulier.

use crate::applis;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Un programme bavard ne doit pas remplir la mémoire.
const MAXIMUM: usize = 20_000;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Serveur {
    pub ip: IpAddr,
    pub port: u16,
}

/// D'où vient un programme.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Source {
    /// Appli du bureau, que l'on peut couper.
    Appli(String),
    /// Lancé autrement : seul son nom est connu.
    Programme(String),
}

/// Où se trouve le serveur, vu d'ici.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lieu {
    Internet,
    /// Box, imprimante, autre appareil de la maison.
    Local,
}

impl Serveur {
    #[must_use]
    pub fn lieu(&self) -> Lieu {
        let local = match self.ip {
            IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_multicast() || a.is_broadcast(),
            IpAddr::V6(a) => a.is_unique_local() || a.is_unicast_link_local() || a.is_multicast(),
        };
        if local { Lieu::Local } else { Lieu::Internet }
    }

    /// Vrai pour les ports dont le contenu passe en clair, lisible en route.
    #[must_use]
    pub const fn en_clair(&self) -> bool {
        matches!(self.port, 21 | 23 | 25 | 80 | 110 | 143 | 8080)
    }
}

/// Adresse et port, au format de `/proc/net`. Chaque mot de 32 bits y est à l'envers.
fn adresse(texte: &str) -> Option<Serveur> {
    let (ip, port) = texte.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    if !ip.is_ascii() {
        return None;
    }
    let mot = |i: usize| u32::from_str_radix(ip.get(i * 8..i * 8 + 8)?, 16).ok().map(u32::to_le_bytes);
    let ip = match ip.len() {
        8 => IpAddr::V4(Ipv4Addr::from(mot(0)?)),
        32 => {
            let mut o = [0; 16];
            for i in 0..4 {
                o[i * 4..i * 4 + 4].copy_from_slice(&mot(i)?);
            }
            // Une adresse IPv4 vue par un programme IPv6 reste une adresse IPv4.
            let a = Ipv6Addr::from(o);
            a.to_ipv4_mapped().map_or(IpAddr::V6(a), IpAddr::V4)
        }
        _ => return None,
    };
    Some(Serveur { ip, port })
}

/// Lignes utiles d'un fichier de `/proc/net` : numéro du canal, et serveur au bout.
fn lire_table(texte: &str) -> impl Iterator<Item = (u64, Serveur)> + '_ {
    texte.lines().skip(1).take(MAXIMUM).filter_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        let distant = adresse(c.get(2)?)?;
        // 01 : établie, 02 : en train de s'ouvrir.
        let utile = matches!(*c.get(3)?, "01" | "02");
        let exterieur = !distant.ip.is_loopback() && !distant.ip.is_unspecified();
        (utile && exterieur).then_some((c.get(9)?.parse().ok()?, distant))
    })
}

/// Canaux ouverts par un programme.
fn canaux(pid: &Path) -> impl Iterator<Item = u64> {
    fs::read_dir(pid.join("fd")).into_iter().flatten().flatten().filter_map(|f| {
        let lien = fs::read_link(f.path()).ok()?;
        lien.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()
    })
}

/// Fait le tour des programmes de la personne. `proc` : `/proc`, sauf dans les tests.
#[must_use]
pub fn examiner(proc: &Path, uid: u32) -> BTreeMap<Source, BTreeSet<Serveur>> {
    let mut ouverts: HashMap<u64, Serveur> = HashMap::new();
    for table in ["tcp", "tcp6", "udp", "udp6"] {
        let texte = fs::read_to_string(proc.join("self/net").join(table)).unwrap_or_default();
        ouverts.extend(lire_table(&texte));
    }
    let mut v: BTreeMap<Source, BTreeSet<Serveur>> = BTreeMap::new();
    if ouverts.is_empty() {
        return v;
    }
    for p in fs::read_dir(proc).into_iter().flatten().flatten() {
        let numero = p.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
        if !numero || p.metadata().map_or(true, |m| m.uid() != uid) {
            continue;
        }
        let dossier = p.path();
        let siens: BTreeSet<Serveur> = canaux(&dossier).filter_map(|c| ouverts.get(&c).copied()).collect();
        if siens.is_empty() {
            continue;
        }
        let cgroup = fs::read_to_string(dossier.join("cgroup")).unwrap_or_default();
        let source = applis::du_programme(&cgroup, uid).map_or_else(
            || {
                let nom = fs::read_to_string(dossier.join("comm")).unwrap_or_default();
                Source::Programme(nom.trim().chars().filter(|c| !c.is_control()).collect())
            },
            Source::Appli,
        );
        v.entry(source).or_default().extend(siens);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn s(ip: &str, port: u16) -> Serveur {
        Serveur { ip: ip.parse().unwrap(), port }
    }

    #[test]
    fn adresses_de_proc() {
        assert_eq!(adresse("0101A8C0:0050"), Some(s("192.168.1.1", 80)));
        assert_eq!(adresse("00000000000000000000000001000000:01BB"), Some(s("::1", 443)));
        assert_eq!(adresse("0000000000000000FFFF00000101A8C0:01BB"), Some(s("192.168.1.1", 443)));
        assert_eq!(adresse("B80D0120000000000000000001000000:0035"), Some(s("2001:db8::1", 53)));
        for x in ["", ":", "0101A8C0", "0101A8C0:", "0101A8:0050", "ZZZZZZZZ:0050", "éééé:0050", "0101A8C0:99999"] {
            assert_eq!(adresse(x), None, "{x:?}");
        }
    }

    #[test]
    fn lieu_et_clarte() {
        assert_eq!(s("192.168.1.1", 443).lieu(), Lieu::Local);
        assert_eq!(s("fe80::1", 443).lieu(), Lieu::Local);
        assert_eq!(s("9.9.9.9", 443).lieu(), Lieu::Internet);
        assert_eq!(s("2606:4700::1", 443).lieu(), Lieu::Internet);
        assert!(s("9.9.9.9", 80).en_clair() && !s("9.9.9.9", 443).en_clair());
    }

    const TETE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";

    #[test]
    fn seules_les_vraies_connexions_comptent() {
        let t = format!(
            "{TETE}\
             0: 0100007F:0277 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 11 1\n\
             1: 0A01A8C0:C000 08080808:01BB 01 00000000:00000000 00:00000000 00000000 1000 0 12 1\n\
             2: 0100007F:C001 0100007F:1F90 01 00000000:00000000 00:00000000 00000000 1000 0 13 1\n\
             3: 0A01A8C0:C002 01010101:0050 02 00000000:00000000 00:00000000 00000000 1000 0 14 1\n\
             4: 0A01A8C0:C003 01010101:0050 06 00000000:00000000 00:00000000 00000000 0 0 0 1\n\
             abîmée\n"
        );
        let v: Vec<_> = lire_table(&t).collect();
        assert_eq!(v, [(12, s("8.8.8.8", 443)), (14, s("1.1.1.1", 80))]);
    }

    #[test]
    fn chaque_connexion_va_a_son_appli() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let moi = fs::metadata(p).unwrap().uid();
        fs::create_dir_all(p.join("self/net")).unwrap();
        fs::write(
            p.join("self/net/tcp"),
            format!(
                "{TETE}\
                 1: 0A01A8C0:C000 08080808:01BB 01 0:0 0:0 0 1000 0 12 1\n\
                 2: 0A01A8C0:C002 01010101:0050 01 0:0 0:0 0 1000 0 14 1\n"
            ),
        )
        .unwrap();
        for (pid, canal, groupe) in [
            ("10", 12, format!(r"/{}/app-app\x2dfirefox.slice/app-firefox@x.service", applis::dossier(moi))),
            ("11", 12, format!(r"/{}/app-app\x2dfirefox.slice/app-firefox@x.service", applis::dossier(moi))),
            ("20", 14, "/user.slice/session-2.scope".into()),
            ("30", 99, "/".into()),
        ] {
            let q = p.join(pid);
            fs::create_dir_all(q.join("fd")).unwrap();
            symlink(format!("socket:[{canal}]"), q.join("fd/3")).unwrap();
            symlink("/dev/null", q.join("fd/0")).unwrap();
            fs::write(q.join("cgroup"), format!("0::{groupe}\n")).unwrap();
            fs::write(q.join("comm"), "curl\n").unwrap();
        }
        let v = examiner(p, moi);
        assert_eq!(v.len(), 2);
        assert_eq!(v[&Source::Appli("firefox".into())], BTreeSet::from([s("8.8.8.8", 443)]));
        assert_eq!(v[&Source::Programme("curl".into())], BTreeSet::from([s("1.1.1.1", 80)]));
        assert!(examiner(p, moi + 1).is_empty(), "les programmes des autres restent cachés");
    }

    #[test]
    fn marche_sur_ce_pc() {
        let _ = examiner(Path::new("/proc"), rustix::process::getuid().as_raw());
    }
}
