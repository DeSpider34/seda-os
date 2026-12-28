//! Reconnaissance des gestes. Aucune dépendance au matériel : tout est testable.

use serde::Deserialize;

/// Déplacement (unités libinput) à partir duquel un balayage est reconnu.
const SEUIL_BALAYAGE: f64 = 60.0;
const SEUIL_PINCER: f64 = 0.75;
const SEUIL_ECARTER: f64 = 1.35;
/// Durée d'appui immobile, en millisecondes.
const SEUIL_MAINTIEN: u32 = 500;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Geste {
    #[serde(rename = "3-haut")]
    TroisHaut,
    #[serde(rename = "3-bas")]
    TroisBas,
    #[serde(rename = "3-gauche")]
    TroisGauche,
    #[serde(rename = "3-droite")]
    TroisDroite,
    #[serde(rename = "4-haut")]
    QuatreHaut,
    #[serde(rename = "4-bas")]
    QuatreBas,
    /// 4 doigts gauche/droite n'existe pas ici : COSMIC s'en sert déjà
    /// pour changer d'espace de travail, avec une animation qui suit les doigts.
    Pincer,
    Ecarter,
    #[serde(rename = "3-maintien")]
    TroisMaintien,
    #[serde(rename = "4-maintien")]
    QuatreMaintien,
}

fn balayage(doigts: i32, dx: f64, dy: f64) -> Option<Geste> {
    if dx.hypot(dy) < SEUIL_BALAYAGE {
        return None;
    }
    let vertical = dy.abs() > dx.abs();
    match (doigts, vertical) {
        (3, true) if dy < 0.0 => Some(Geste::TroisHaut),
        (3, true) => Some(Geste::TroisBas),
        (3, false) if dx < 0.0 => Some(Geste::TroisGauche),
        (3, false) => Some(Geste::TroisDroite),
        (4, true) if dy < 0.0 => Some(Geste::QuatreHaut),
        (4, true) => Some(Geste::QuatreBas),
        _ => None,
    }
}

#[derive(Debug, Default)]
enum Etat {
    #[default]
    Repos,
    Balayage { doigts: i32, dx: f64, dy: f64 },
    Pincement,
    Maintien { doigts: i32, debut: u32 },
    /// Le geste a déjà déclenché son action : on attend que les doigts se lèvent.
    Fini,
}

/// Transforme une suite d'événements en gestes, un seul par contact.
#[derive(Debug, Default)]
pub struct Reconnaissance(Etat);

impl Reconnaissance {
    pub fn balayage_debut(&mut self, doigts: i32) {
        self.0 = Etat::Balayage { doigts, dx: 0.0, dy: 0.0 };
    }

    pub fn balayage(&mut self, ddx: f64, ddy: f64) -> Option<Geste> {
        let Etat::Balayage { doigts, dx, dy } = &mut self.0 else {
            return None;
        };
        *dx += ddx;
        *dy += ddy;
        let hors_seuil = dx.hypot(*dy) >= SEUIL_BALAYAGE;
        let geste = balayage(*doigts, *dx, *dy);
        if hors_seuil {
            self.0 = Etat::Fini;
        }
        geste
    }

    /// Le pincement à 2 doigts reste aux applis (zoom).
    pub fn pincement_debut(&mut self, doigts: i32) {
        self.0 = if doigts >= 3 { Etat::Pincement } else { Etat::Fini };
    }

    pub fn pincement(&mut self, echelle: f64) -> Option<Geste> {
        if !matches!(self.0, Etat::Pincement) {
            return None;
        }
        let geste = if echelle <= SEUIL_PINCER {
            Geste::Pincer
        } else if echelle >= SEUIL_ECARTER {
            Geste::Ecarter
        } else {
            return None;
        };
        self.0 = Etat::Fini;
        Some(geste)
    }

    pub fn maintien_debut(&mut self, doigts: i32, temps: u32) {
        self.0 = Etat::Maintien { doigts, debut: temps };
    }

    /// `annule` est vrai quand les doigts se sont mis à bouger.
    pub fn maintien_fin(&mut self, temps: u32, annule: bool) -> Option<Geste> {
        let Etat::Maintien { doigts, debut } = std::mem::take(&mut self.0) else {
            return None;
        };
        if annule || temps.wrapping_sub(debut) < SEUIL_MAINTIEN {
            return None;
        }
        match doigts {
            3 => Some(Geste::TroisMaintien),
            4 => Some(Geste::QuatreMaintien),
            _ => None,
        }
    }

    pub fn fin(&mut self) {
        self.0 = Etat::Repos;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glisser(doigts: i32, dx: f64, dy: f64) -> Vec<Geste> {
        let mut r = Reconnaissance::default();
        r.balayage_debut(doigts);
        (0..20).filter_map(|_| r.balayage(dx / 20.0, dy / 20.0)).collect()
    }

    #[test]
    fn directions() {
        for (d, dx, dy, attendu) in [
            (3, 0.0, -200.0, Geste::TroisHaut),
            (3, 10.0, 200.0, Geste::TroisBas),
            (3, -200.0, 30.0, Geste::TroisGauche),
            (3, 200.0, 0.0, Geste::TroisDroite),
            (4, 0.0, -200.0, Geste::QuatreHaut),
            (4, 0.0, 200.0, Geste::QuatreBas),
        ] {
            assert_eq!(glisser(d, dx, dy), [attendu], "une seule action par geste");
        }
    }

    #[test]
    fn laisse_les_espaces_de_travail_a_cosmic() {
        assert!(glisser(4, 300.0, 0.0).is_empty());
        assert!(glisser(4, -300.0, 10.0).is_empty());
        assert!(glisser(5, 0.0, 300.0).is_empty());
    }

    #[test]
    fn petit_mouvement_ignore() {
        assert!(glisser(3, 20.0, -30.0).is_empty());
    }

    #[test]
    fn pincements() {
        let mut r = Reconnaissance::default();
        r.pincement_debut(4);
        assert_eq!(r.pincement(0.9), None);
        assert_eq!(r.pincement(0.7), Some(Geste::Pincer));
        assert_eq!(r.pincement(0.5), None);
        r.pincement_debut(3);
        assert_eq!(r.pincement(1.4), Some(Geste::Ecarter));
        r.pincement_debut(2);
        assert_eq!(r.pincement(0.2), None, "le zoom à 2 doigts reste aux applis");
    }

    #[test]
    fn maintiens() {
        let mut r = Reconnaissance::default();
        r.maintien_debut(3, 1000);
        assert_eq!(r.maintien_fin(1600, false), Some(Geste::TroisMaintien));
        r.maintien_debut(3, 1000);
        assert_eq!(r.maintien_fin(1200, false), None);
        r.maintien_debut(4, 1000);
        assert_eq!(r.maintien_fin(1900, true), None);
        r.maintien_debut(4, u32::MAX - 100);
        assert_eq!(r.maintien_fin(600, false), Some(Geste::QuatreMaintien));
    }
}
