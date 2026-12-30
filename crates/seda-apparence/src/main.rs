//! Fenêtres de Seda OS : Apparence, Mises à jour, Sécurité, Bulle, Sentinelle, Labo,
//! Bienvenue, Sauvegarde et Sites en applis.
//!
//! Un seul programme pour toutes : il est lourd à compiler et à charger, et elles
//! partagent leurs dessins.

mod accueil;
mod apparence;
mod bulle;
mod commun;
mod labo;
mod maj;
mod sauvegarde;
mod securite;
mod sentinelle;
mod service;
mod sites;
mod toile;
mod vignettes;

fn main() -> cosmic::iced::Result {
    match std::env::args().nth(1).as_deref() {
        Some("mises-a-jour") => maj::ouvrir(),
        Some("securite") => securite::ouvrir(),
        Some("bulle") => bulle::ouvrir(),
        Some("sentinelle") => sentinelle::ouvrir(),
        Some("labo") => labo::ouvrir(),
        Some("sauvegarde") => sauvegarde::ouvrir(),
        Some("sites") => sites::ouvrir(),
        Some("accueil") => accueil::ouvrir(),
        _ => apparence::ouvrir(),
    }
}
