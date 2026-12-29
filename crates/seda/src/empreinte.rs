//! Lecteur d'empreintes : présence, doigts enregistrés et endroits où il sert.
//!
//! L'empreinte ne remplace jamais le mot de passe : il reste accepté partout, et il
//! est toujours demandé à l'ouverture de session et pour le disque chiffré.

use crate::commande::lire;
use std::path::Path;

const SERVICE: &str = "net.reactivated.Fprint";
const DOSSIER: &str = "/etc/seda";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Etat {
    /// `None` : aucun lecteur reconnu par Linux.
    pub lecteur: Option<String>,
    pub enregistree: bool,
    pub ecran: bool,
    pub sudo: bool,
}

/// Réponse de busctl : « ao 1 "/a/b" » ou « as 2 "x" "y" ».
fn textes(reponse: &str) -> Vec<String> {
    reponse.split('"').skip(1).step_by(2).map(String::from).collect()
}

fn appeler(objet: &str, interface: &str, reste: &[&str]) -> Option<Vec<String>> {
    let interface = format!("{SERVICE}.{interface}");
    let mut a = vec!["--system", "call", SERVICE, objet, &interface];
    a.extend(reste);
    lire("/usr/bin/busctl", &a).map(|t| textes(&t))
}

/// Lit l'état. `personne` est le nom du compte.
#[must_use]
pub fn etat(personne: &str) -> Etat {
    let lecteur = appeler("/net/reactivated/Fprint/Manager", "Manager", &["GetDevices"])
        .and_then(|v| v.into_iter().next());
    let enregistree = lecteur.as_deref().is_some_and(|l| {
        appeler(l, "Device", &["ListEnrolledFingers", "s", personne]).is_some_and(|v| !v.is_empty())
    });
    let temoin = |n: &str| Path::new(DOSSIER).join(n).exists();
    Etat { lecteur, enregistree, ecran: temoin("empreinte-ecran"), sudo: temoin("empreinte-sudo") }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Suivi {
    /// Un passage de plus est enregistré.
    Avance,
    /// Le doigt a été mal lu : à refaire.
    Encore(&'static str),
    Fini,
    Echec(&'static str),
}

/// Lit une ligne de `fprintd-enroll` : « Enroll result: enroll-stage-passed ».
#[must_use]
pub fn lire_ligne(ligne: &str) -> Option<Suivi> {
    Some(match ligne.trim().strip_prefix("Enroll result: ")? {
        "enroll-stage-passed" => Suivi::Avance,
        "enroll-completed" => Suivi::Fini,
        "enroll-retry-scan" => Suivi::Encore("Mal lu. Repose ton doigt."),
        "enroll-swipe-too-short" => Suivi::Encore("Trop rapide. Repasse ton doigt."),
        "enroll-finger-not-centered" => Suivi::Encore("Pose ton doigt bien au centre."),
        "enroll-remove-and-retry" => Suivi::Encore("Enlève ton doigt, puis repose-le."),
        "enroll-data-full" => Suivi::Echec("La mémoire du lecteur est pleine."),
        "enroll-duplicate" => Suivi::Echec("Ce doigt est déjà enregistré."),
        "enroll-disconnected" => Suivi::Echec("Le lecteur ne répond plus."),
        _ => Suivi::Echec("Le lecteur n'a pas réussi à enregistrer ce doigt."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reponses_du_service() {
        assert_eq!(textes("ao 1 \"/net/reactivated/Fprint/Device/0\"\n"), ["/net/reactivated/Fprint/Device/0"]);
        assert_eq!(textes("as 2 \"left-thumb\" \"right-index-finger\""), ["left-thumb", "right-index-finger"]);
        assert!(textes("ao 0\n").is_empty());
        assert!(textes("").is_empty());
    }

    #[test]
    fn suivi_de_l_enregistrement() {
        assert_eq!(lire_ligne("Enroll result: enroll-stage-passed"), Some(Suivi::Avance));
        assert_eq!(lire_ligne("Enroll result: enroll-completed\n"), Some(Suivi::Fini));
        assert!(matches!(lire_ligne("Enroll result: enroll-retry-scan"), Some(Suivi::Encore(_))));
        assert!(matches!(lire_ligne("Enroll result: autre"), Some(Suivi::Echec(_))));
        assert_eq!(lire_ligne("Using device /net/reactivated/Fprint/Device/0"), None);
        assert_eq!(lire_ligne(""), None);
    }

    #[test]
    fn sans_lecteur() {
        let e = etat("personne");
        assert!(!e.enregistree || e.lecteur.is_some());
    }
}
