//! Fenêtres de Seda OS : Apparence, Mises à jour et Bienvenue.
//!
//! Un seul programme pour les trois : il est lourd à compiler et à charger, et elles
//! partagent leurs dessins.

mod accueil;
mod apparence;
mod maj;
mod vignettes;

fn main() -> cosmic::iced::Result {
    match std::env::args().nth(1).as_deref() {
        Some("mises-a-jour") => maj::ouvrir(),
        Some("accueil") => accueil::ouvrir(),
        _ => apparence::ouvrir(),
    }
}
