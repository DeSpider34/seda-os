//! Choix du navigateur à l'accueil. Firefox est livré, les autres viennent de Flathub.

use crate::commande::lire_avant;
use std::time::Duration;

const FLATPAK: &str = "/usr/bin/flatpak";
const XDG_SETTINGS: &str = "/usr/bin/xdg-settings";

#[derive(Debug, Eq, PartialEq)]
pub struct Navigateur {
    pub nom: &'static str,
    pub detail: &'static str,
    /// Nom de l'appli sur Flathub. `None` : déjà installé avec Seda.
    flathub: Option<&'static str>,
}

pub const NAVIGATEURS: [Navigateur; 6] = [
    Navigateur { nom: "Firefox", detail: "Libre et indépendant. Déjà installé", flathub: None },
    Navigateur { nom: "Brave", detail: "Bloque les pubs, extensions de Chrome", flathub: Some("com.brave.Browser") },
    Navigateur { nom: "Chrome", detail: "Avec ton compte Google", flathub: Some("com.google.Chrome") },
    Navigateur { nom: "Vivaldi", detail: "Très réglable, onglets en groupes", flathub: Some("com.vivaldi.Vivaldi") },
    Navigateur { nom: "Zen", detail: "Basé sur Firefox, onglets sur le côté", flathub: Some("app.zen_browser.zen") },
    Navigateur { nom: "Chromium", detail: "Le cœur de Chrome, sans Google", flathub: Some("org.chromium.Chromium") },
];

impl Navigateur {
    fn lanceur(&self) -> String {
        format!("{}.desktop", self.flathub.unwrap_or("firefox"))
    }

    /// Installe le navigateur s'il manque, puis en fait celui par défaut. Peut durer.
    ///
    /// # Errors
    /// Message prêt à afficher.
    pub fn adopter(&self) -> Result<(), String> {
        if let Some(id) = self.flathub
            && lire_avant(FLATPAK, &["info", id], Duration::from_secs(20)).is_none()
        {
            // Au tout premier démarrage, la source n'est peut-être pas encore là.
            let _ = lire_avant("/usr/local/libexec/seda-flathub", &[], Duration::from_secs(120));
            lire_avant(FLATPAK, &["install", "--user", "--noninteractive", "-y", "flathub", id], Duration::from_secs(1800))
                .ok_or_else(|| format!("{} ne s'installe pas. Vérifie la connexion, ou installe-le plus tard depuis le Store", self.nom))?;
        }
        lire_avant(XDG_SETTINGS, &["set", "default-web-browser", &self.lanceur()], Duration::from_secs(10))
            .map(|_| ())
            .ok_or_else(|| format!("{} est installé, mais n'a pas pu devenir le navigateur habituel", self.nom))
    }
}

/// Place du navigateur habituel dans la liste.
#[must_use]
pub fn actuel() -> Option<usize> {
    let t = lire_avant(XDG_SETTINGS, &["get", "default-web-browser"], Duration::from_secs(4))?;
    NAVIGATEURS.iter().position(|n| n.lanceur() == t.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_seul_navigateur_livre_et_des_noms_uniques() {
        assert_eq!(NAVIGATEURS.iter().filter(|n| n.flathub.is_none()).count(), 1);
        let mut l: Vec<_> = NAVIGATEURS.iter().map(Navigateur::lanceur).collect();
        assert_eq!(l[0], "firefox.desktop");
        l.sort();
        l.dedup();
        assert_eq!(l.len(), NAVIGATEURS.len());
    }
}
