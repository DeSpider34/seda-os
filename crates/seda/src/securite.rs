//! Centre de sécurité : ce qui protège l'ordinateur, et ce qui reste à régler.
//!
//! Cette partie ne fait que lire, sans aucun droit. Les corrections passent par le
//! service `seda-securite@`, qui n'accepte qu'une courte liste d'actions.

use crate::commande::lire;
use crate::maj;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Niveau {
    Bon,
    /// Bon à savoir, sans danger.
    Info,
    ARegler,
}

/// Correction proposée à côté d'un point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// Nom d'instance du service `seda-securite@`.
    Service(&'static str, &'static str),
    MisesAJour,
    Redemarrer,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Point {
    pub titre: &'static str,
    pub detail: String,
    pub niveau: Niveau,
    pub action: Option<Action>,
}

impl Point {
    fn nouveau(titre: &'static str, niveau: Niveau, detail: impl Into<String>) -> Self {
        Self { titre, detail: detail.into(), niveau, action: None }
    }

    fn avec(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }
}

/// Le système est-il sur un disque chiffré ? `None` si on ne peut pas le savoir.
fn chiffre(montages: &str, blocs: &Path) -> Option<bool> {
    let source = montages.lines().find_map(|l| {
        let mut c = l.split(' ');
        let source = c.next()?;
        (c.next()? == "/").then_some(source)
    })?;
    if !source.starts_with("/dev/") {
        return None;
    }
    let Some(nom) = source.strip_prefix("/dev/mapper/") else { return Some(false) };
    Some(fs::read_dir(blocs).ok()?.flatten().any(|b| {
        let lire = |f: &str| fs::read_to_string(b.path().join("dm").join(f)).unwrap_or_default();
        lire("name").trim() == nom && lire("uuid").starts_with("CRYPT-")
    }))
}

/// Variable UEFI : quatre octets d'attributs, puis 1 si Secure Boot est actif.
fn demarrage_securise(variable: &[u8]) -> Option<bool> {
    match variable {
        [_, _, _, _, v] => Some(*v == 1),
        _ => None,
    }
}

fn parefeu_actif(conf: &str) -> bool {
    conf.lines().any(|l| l.trim().eq_ignore_ascii_case("enabled=yes"))
}

/// Ports ouverts au réseau, d'après `/proc/net/tcp` et `tcp6`.
fn ports_ouverts(tcp: &str, tcp6: &str) -> BTreeSet<u16> {
    tcp.lines()
        .chain(tcp6.lines())
        .filter_map(|l| {
            let mut c = l.split_whitespace();
            let (adresse, port) = c.nth(1)?.split_once(':')?;
            // 0A : en attente de connexions.
            if c.nth(1)? != "0A" {
                return None;
            }
            let port = u16::from_str_radix(port, 16).ok()?;
            // Adresses 127.x.x.x, ::1 et ::ffff:127.x.x.x : cet ordinateur seulement.
            let local = match adresse.len() {
                8 => adresse.ends_with("7F"),
                32 => {
                    adresse == "00000000000000000000000001000000"
                        || (adresse.starts_with("0000000000000000FFFF0000") && adresse.ends_with("7F"))
                }
                _ => return None,
            };
            (!local).then_some(port)
        })
        .collect()
}

fn service(nom: &str, question: &str) -> bool {
    // systemctl répond aussi quand la réponse est non, mais avec un code d'échec.
    lire("/usr/bin/systemctl", &[question, "--quiet", nom]).is_some()
}

fn texte(chemin: &str) -> String {
    fs::read_to_string(chemin).unwrap_or_default()
}

/// Fait le tour complet. Peut durer deux à trois secondes.
#[must_use]
pub fn examiner() -> Vec<Point> {
    use Niveau::{ARegler, Bon, Info};
    let mut v = Vec::new();

    v.push(match chiffre(&texte("/proc/self/mounts"), Path::new("/sys/class/block")) {
        Some(true) => Point::nouveau("Disque chiffré", Bon, "Un voleur ne peut pas lire tes fichiers."),
        Some(false) => Point::nouveau(
            "Disque non chiffré",
            Info,
            "Quelqu'un qui a l'ordinateur en main peut lire tes fichiers. Le chiffrement se choisit à l'installation.",
        ),
        None => Point::nouveau("Session d'essai", Info, "Rien n'est gardé sur cet ordinateur après l'arrêt."),
    });

    let parefeu = parefeu_actif(&texte("/etc/ufw/ufw.conf")) && service("ufw.service", "is-active");
    v.push(if parefeu {
        Point::nouveau("Pare-feu actif", Bon, "Les connexions qui viennent du réseau sont refusées.")
    } else {
        Point::nouveau("Pare-feu coupé", ARegler, "Les autres appareils du réseau peuvent atteindre tes programmes.")
            .avec(Action::Service("parefeu", "Activer"))
    });

    let disponibles = maj::disponibles().unwrap_or_default();
    let urgentes = disponibles.iter().filter(|p| p.famille == maj::Famille::Securite).count();
    v.push(match (urgentes, disponibles.len()) {
        (0, 0) => Point::nouveau("Système à jour", Bon, "Aucun correctif en attente."),
        (0, n) => Point::nouveau("Mises à jour disponibles", Info, format!("{n} en attente, aucune n'est urgente."))
            .avec(Action::MisesAJour),
        (n, _) => {
            let s = if n == 1 { "1 correctif de sécurité attend".into() } else { format!("{n} correctifs de sécurité attendent") };
            Point::nouveau("Correctifs à installer", ARegler, format!("{s}.")).avec(Action::MisesAJour)
        }
    });
    v.push(if service("apt-daily-upgrade.timer", "is-enabled") {
        Point::nouveau("Correctifs automatiques", Bon, "Les failles connues sont corrigées chaque jour, toutes seules.")
    } else {
        Point::nouveau("Correctifs automatiques coupés", ARegler, "Les failles connues attendent que tu t'en occupes.")
            .avec(Action::Service("correctifs", "Activer"))
    });
    if maj::redemarrage_utile() {
        v.push(
            Point::nouveau("Redémarrage en attente", ARegler, "Un correctif installé ne protège qu'après un redémarrage.")
                .avec(Action::Redemarrer),
        );
    }

    let uefi = "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
    v.push(match fs::read(uefi).ok().as_deref().and_then(demarrage_securise) {
        Some(true) => Point::nouveau("Secure Boot actif", Bon, "Seul un système signé peut démarrer."),
        Some(false) => Point::nouveau(
            "Secure Boot coupé",
            Info,
            "Seda marche avec. Tu peux l'activer dans le menu de l'ordinateur, au démarrage (UEFI).",
        ),
        None => Point::nouveau("Secure Boot indisponible", Info, "Cet ordinateur démarre à l'ancienne."),
    });

    v.push(if texte("/sys/module/apparmor/parameters/enabled").trim() == "Y" {
        Point::nouveau("Applis surveillées", Bon, "AppArmor limite ce que chaque programme sensible peut toucher.")
    } else {
        Point::nouveau("AppArmor coupé", Info, "Les programmes ne sont pas limités dans ce qu'ils peuvent toucher.")
    });

    if service("ssh.service", "is-active") || service("ssh.socket", "is-active") {
        v.push(
            Point::nouveau("Accès à distance ouvert", ARegler, "SSH est actif. Coupe-le si tu ne t'en sers pas.")
                .avec(Action::Service("sans-ssh", "Couper")),
        );
    }

    let ports = ports_ouverts(&texte("/proc/net/tcp"), &texte("/proc/net/tcp6"));
    if !ports.is_empty() {
        let liste: Vec<String> = ports.iter().take(8).map(ToString::to_string).collect();
        let suite = if ports.len() > 8 { "…" } else { "" };
        let (niveau, fin) = if parefeu {
            (Info, "Le pare-feu les protège.")
        } else {
            (ARegler, "Rien ne les protège : active le pare-feu.")
        };
        v.push(Point::nouveau(
            "Programmes à l'écoute du réseau",
            niveau,
            format!("Ports {}{suite}. {fin}", liste.join(", ")),
        ));
    }

    if let Some(date) = maj::derniere_copie() {
        v.push(Point::nouveau("Copie du système", Bon, format!("La dernière date du {date}.")));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disque_chiffre_ou_non() {
        let d = tempfile::tempdir().unwrap();
        for (dm, nom, uuid) in [("dm-0", "luks-1", "CRYPT-LUKS2-abc-luks-1"), ("dm-1", "vg-root", "LVM-xyz")] {
            let p = d.path().join(dm).join("dm");
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("name"), format!("{nom}\n")).unwrap();
            fs::write(p.join("uuid"), uuid).unwrap();
        }
        fs::create_dir_all(d.path().join("sda")).unwrap();
        let sur = |s: &str| chiffre(&format!("proc /proc proc rw\n{s} / btrfs rw 0 0\n"), d.path());
        assert_eq!(sur("/dev/mapper/luks-1"), Some(true));
        assert_eq!(sur("/dev/mapper/vg-root"), Some(false));
        assert_eq!(sur("/dev/sda2"), Some(false));
        assert_eq!(sur("overlay"), None);
        assert_eq!(chiffre("", d.path()), None);
    }

    #[test]
    fn variable_de_secure_boot() {
        assert_eq!(demarrage_securise(&[6, 0, 0, 0, 1]), Some(true));
        assert_eq!(demarrage_securise(&[6, 0, 0, 0, 0]), Some(false));
        assert_eq!(demarrage_securise(&[]), None);
        assert_eq!(demarrage_securise(&[1]), None);
    }

    #[test]
    fn configuration_du_parefeu() {
        assert!(parefeu_actif("# note\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!parefeu_actif("ENABLED=no\n"));
        assert!(!parefeu_actif("# ENABLED=yes\n"));
        assert!(!parefeu_actif(""));
    }

    #[test]
    fn seuls_les_ports_visibles_du_reseau_comptent() {
        let tcp = "  sl  local_address rem_address   st tx_queue\n\
                     0: 0100007F:0277 00000000:0000 0A 0 0\n\
                     1: 00000000:0016 00000000:0000 0A 0 0\n\
                     2: 3500007F:0035 00000000:0000 0A 0 0\n\
                     3: 0A01A8C0:C000 08080808:01BB 01 0 0\n\
                     ligne abîmée\n";
        let tcp6 = "  sl  local_address remote_address st\n\
                      0: 00000000000000000000000001000000:0277 0:0 0A\n\
                      1: 00000000000000000000000000000000:0050 0:0 0A\n\
                      2: 0000000000000000FFFF00000100007F:1F90 0:0 0A\n";
        assert_eq!(ports_ouverts(tcp, tcp6).into_iter().collect::<Vec<_>>(), [22, 80]);
        assert!(ports_ouverts("", "").is_empty());
    }

    #[test]
    fn l_examen_aboutit_partout() {
        let v = examiner();
        assert!(v.len() >= 5);
        assert!(v.iter().all(|p| !p.titre.is_empty() && !p.detail.is_empty()));
        assert!(v.iter().all(|p| p.niveau != Niveau::Bon || p.action.is_none()));
    }
}
