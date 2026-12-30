//! Protection des écrans OLED : une image qui ne bouge jamais finit par les marquer.
//!
//! Un seul interrupteur pour trois effets : la barre s'assombrit au repos (compositeur),
//! l'Orbe se déplace un peu (`seda-volets`), et l'écran s'éteint après cinq minutes.

use crate::{COMPOSITEUR, Erreur, VERSION, verrou};
use cosmic_config::{Config, ConfigGet, ConfigSet};

const CLE: &str = "seda_oled";
const VEILLE: &str = "com.system76.CosmicIdle";
const EXTINCTION: &str = "screen_off_time";
/// Cinq minutes, en millisecondes. C'est aussi la valeur livrée avec Seda.
const CINQ_MINUTES: u32 = 5 * 60 * 1000;
/// Valeur de COSMIC, remise quand la protection est coupée.
const QUINZE_MINUTES: u32 = 15 * 60 * 1000;

/// Vrai si la protection est active. Elle l'est au départ.
#[must_use]
pub fn protege() -> bool {
    Config::new(COMPOSITEUR, VERSION).ok().and_then(|c| c.get(CLE).ok()).unwrap_or(true)
}

/// Délai d'extinction à écrire, s'il faut le changer. Un choix personnel est gardé, sauf
/// s'il laisse l'écran allumé plus longtemps que la protection ne le permet.
fn extinction(actuel: Option<u32>, proteger: bool) -> Option<Option<u32>> {
    match (proteger, actuel) {
        (true, Some(ms)) if ms <= CINQ_MINUTES => None,
        (true, _) => Some(Some(CINQ_MINUTES)),
        (false, Some(CINQ_MINUTES)) => Some(Some(QUINZE_MINUTES)),
        (false, _) => None,
    }
}

/// Active ou coupe la protection.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn proteger(oui: bool) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    Config::new(COMPOSITEUR, VERSION)?.set(CLE, oui)?;
    let veille = Config::new(VEILLE, VERSION)?;
    let actuel = veille.get::<Option<u32>>(EXTINCTION).unwrap_or(Some(QUINZE_MINUTES));
    if let Some(ms) = extinction(actuel, oui) {
        veille.set(EXTINCTION, ms)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_delai_plus_court_est_garde() {
        assert_eq!(extinction(Some(120_000), true), None);
        assert_eq!(extinction(Some(CINQ_MINUTES), true), None);
        assert_eq!(extinction(Some(120_000), false), None);
    }

    #[test]
    fn jamais_eteint_ou_trop_tard_passe_a_cinq_minutes() {
        assert_eq!(extinction(None, true), Some(Some(CINQ_MINUTES)));
        assert_eq!(extinction(Some(QUINZE_MINUTES), true), Some(Some(CINQ_MINUTES)));
    }

    #[test]
    fn couper_la_protection_rend_le_delai_habituel() {
        assert_eq!(extinction(Some(CINQ_MINUTES), false), Some(Some(QUINZE_MINUTES)));
        assert_eq!(extinction(None, false), None);
    }
}
