//! Fenêtres de Seda OS : Apparence, Mises à jour, Sécurité, Bulle, Sentinelle, Labo et
//! Bienvenue.
//!
//! Un seul programme pour toutes : il est lourd à compiler et à charger, et elles
//! partagent leurs dessins.

mod accueil;
mod apparence;
mod bulle;
mod commun;
mod labo;
mod maj;
mod securite;
mod sentinelle;
mod service;
mod toile;
mod vignettes;

fn main() -> cosmic::iced::Result {
    match std::env::args().nth(1).as_deref() {
        Some("mises-a-jour") => maj::ouvrir(),
        Some("securite") => securite::ouvrir(),
        Some("bulle") => bulle::ouvrir(),
        Some("sentinelle") => sentinelle::ouvrir(),
        Some("labo") => labo::ouvrir(),
        Some("accueil") => accueil::ouvrir(),
        _ => apparence::ouvrir(),
    }
}
