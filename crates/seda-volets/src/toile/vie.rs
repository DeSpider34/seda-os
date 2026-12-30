//! Ce qui bouge : la lumière de chaque fil, et le texte du centre.
//!
//! Chaque fil a une force, de 0 à 1. Sur le bureau, elle suit la distance de la souris :
//! un fil s'éclaire peu à peu quand on s'en approche, et ses voisins un peu aussi. Sur la
//! roue, elle suit la direction choisie. Entre deux images, la force glisse vers sa cible :
//! rien n'apparaît ni ne disparaît d'un coup. Au repos, plus rien n'est redessiné.

use super::peintre::{Aspect, Cle, Ecrit, PASTILLE, PASTILLE_ENCRE, Peintre, Reserve, SEUIL, cotes};
use super::{
    ANNEAU, BRANCHES, CENTRE, Dessin, ROUE_DEDANS, Roue, Scene, Zone, alpha, angle, angle_branche, polaire, repere,
};
use crate::style;
use cosmic::Renderer;
use cosmic::iced::advanced::image::Renderer as _;
use cosmic::iced::advanced::svg::Renderer as _;
use cosmic::iced::advanced::text::{self, Paragraph as _};
use cosmic::iced::advanced::{image, svg};
use cosmic::iced::alignment::Vertical;
use cosmic::iced::widget::canvas::{Frame, Text};
use cosmic::iced::{Color, Font, Point, Rectangle, Size};
use cosmic::widget::icon;
use seda::toile::FILS;
use std::time::{Duration, Instant};

/// Distances à l'icône, sur la maquette : pleine lumière en deçà, rien au-delà.
const PRES: f32 = 36.0;
const LOIN: f32 = 300.0;
/// Durée caractéristique du glissement d'une force vers sa cible.
const ELAN: f32 = 0.075;
/// Durée du passage d'un texte à l'autre, au centre.
const FONDU: f32 = 0.16;

/// Lumière reçue à `d` pixels de maquette de l'icône. La courbe est plate aux deux bouts,
/// donc sans à-coup à l'entrée ni à l'arrivée.
fn proximite(d: f32) -> f32 {
    let k = ((LOIN - d) / (LOIN - PRES)).clamp(0.0, 1.0);
    let s = k * k * (3.0 - 2.0 * k);
    s * s
}

fn cibles_du_bureau(taille: Size, souris: Option<Point>) -> [f32; FILS] {
    let (u, c) = repere(taille);
    std::array::from_fn(|i| souris.map_or(0.0, |p| proximite(polaire(c, ANNEAU * u, angle(i)).distance(p) / u)))
}

/// État d'une surface d'une image à l'autre.
#[derive(Default)]
pub struct Vie {
    forces: [f32; FILS],
    cibles: [f32; FILS],
    derniere: Option<Instant>,
    pub peintre: Peintre,
    /// Lignes déjà mesurées : le nom affiché, et celui qu'il remplace.
    lignes: Vec<Lignes>,
    /// Texte du centre, celui qu'il remplace, et où en est le passage, de 0 à 1.
    titre: Option<[String; 2]>,
    ancien: Option<[String; 2]>,
    fondu: f32,
    /// Ouverture de la roue, de 0 à 1 : les icônes partent du centre et prennent place.
    ouverture: f32,
}

/// Les deux lignes du centre, prêtes à écrire.
struct Lignes {
    texte: [String; 2],
    place: (f32, f32),
    corps: [f32; 2],
    ecrit: [String; 2],
}

/// Ce que montre une surface à un instant donné.
pub struct Moment<'a> {
    pub scene: &'a Scene,
    pub roue: Option<Roue>,
    pub souris: Option<Point>,
    pub survol: Option<Zone>,
}

impl Moment<'_> {
    pub fn cle(&self, largeur: u32, hauteur: u32, echelle: f32) -> Cle {
        let c = &self.scene.couleurs;
        Cle {
            dessin: if self.roue.is_some() { Dessin::Roue } else { Dessin::Bureau },
            largeur,
            hauteur,
            echelle,
            teintes: c.teintes,
            sombre: c.sombre,
            transparent: c.transparent,
            lettres: self.scene.lettres,
            glisse: if self.roue.is_some() { (0, 0) } else { self.scene.glisse },
        }
    }

    fn titre(&self) -> [String; 2] {
        let s = self.scene;
        let Some(roue) = self.roue else {
            return match self.survol {
                Some(Zone::Fil(i)) if s.fils[i].libre => ["Fil libre".into(), "Clic pour choisir".into()],
                Some(Zone::Fil(i)) => [s.fils[i].nom.clone(), format!("Super + {}", s.lettres[i])],
                Some(_) => ["Chercher".into(), "ou tape un nom".into()],
                None => [s.heure.0.clone(), s.heure.1.clone()],
            };
        };
        let Some(f) = roue.choix.map(|i| &s.fils[i]) else {
            return ["Super".into(), if roue.tenue { "et une direction" } else { "Choisis une direction" }.into()];
        };
        if f.libre {
            return ["Fil libre".into(), if roue.tenue { "relâche pour choisir" } else { "Entrée pour choisir" }.into()];
        }
        let nom = roue.branche.and_then(|b| f.branches.get(b)).map_or(&f.nom, |b| &b.0);
        [nom.clone(), if roue.tenue { "relâche pour ouvrir" } else { "Entrée pour ouvrir" }.into()]
    }
}

impl Vie {
    /// Rapproche les forces de leurs cibles. Vrai tant qu'il reste du chemin.
    fn avancer(&mut self, maintenant: Instant) -> bool {
        // Après un repos, on repart d'une image ordinaire et non de tout le temps écoulé.
        let ecoule = self.derniere.map_or(Duration::from_millis(16), |d| maintenant.saturating_duration_since(d));
        let part = 1.0 - (-ecoule.as_secs_f32().min(0.05) / ELAN).exp();
        let mut bouge = self.ouverture < 1.0;
        self.ouverture = (self.ouverture + ecoule.as_secs_f32().min(0.05) / FONDU).min(1.0);
        for (f, but) in self.forces.iter_mut().zip(self.cibles) {
            if (but - *f).abs() <= SEUIL {
                *f = but;
            } else {
                *f += (but - *f) * part;
                bouge = true;
            }
        }
        if self.ancien.is_some() {
            self.fondu += ecoule.as_secs_f32().min(0.05) / FONDU;
            if self.fondu >= 1.0 {
                self.ancien = None;
            }
            bouge = true;
        }
        self.derniere = bouge.then_some(maintenant);
        bouge
    }

    /// Prend le nouveau texte du centre. Vrai s'il a changé.
    fn titrer(&mut self, titre: &[String; 2]) -> bool {
        if self.titre.as_ref() == Some(titre) {
            return false;
        }
        self.ancien = self.titre.replace(titre.clone());
        self.fondu = 0.0;
        self.ancien.is_some()
    }
}

impl Vie {
    /// Peint l'image suivante. Rend les carreaux refaits, et vrai s'il reste du mouvement.
    pub fn image(&mut self, m: &Moment<'_>, reserve: &Reserve, cle: &Cle, quand: Instant) -> (Vec<u32>, bool) {
        self.cibles = match m.roue {
            Some(r) => std::array::from_fn(|i| if r.choix == Some(i) { 1.0 } else { 0.0 }),
            None => {
                #[allow(clippy::cast_precision_loss)]
                let taille = Size::new(cle.largeur as f32 / cle.echelle, cle.hauteur as f32 / cle.echelle);
                cibles_du_bureau(taille, m.souris)
            }
        };
        let titre = m.titre();
        self.titrer(&titre);
        let bouge = self.avancer(quand);
        let aspects = self.aspects(m, reserve, cle);
        let mut ecrits = self.centre(m, &titre, reserve, cle);
        ecrits.extend(noms_des_raccourcis(m, reserve, cle, &aspects));
        (self.peintre.peindre(reserve, cle, &aspects, ecrits, m.scene.couleurs.encre), bouge)
    }

    /// Ce qui se voit de chaque fil à cet instant.
    fn aspects(&self, m: &Moment<'_>, reserve: &Reserve, cle: &Cle) -> [Aspect; FILS] {
        // Départ vif, arrivée douce. L'appui sur une touche n'attend jamais la fin.
        let elan = if m.roue.is_some() { 1.0 - (1.0 - self.ouverture).powi(3) } else { 1.0 };
        let c = &m.scene.couleurs;
        std::array::from_fn(|i| {
            let f = &m.scene.fils[i];
            let choisi = m.roue.is_some_and(|r| r.choix == Some(i));
            let cote = PASTILLE * 0.5 * cle.repere().0;
            let raccourci = |trace: &'static str| {
                [PASTILLE_ENCRE, c.encre].map(|e| reserve.icone(trace, &style::dessin(trace), [cote, cote], e))
            };
            Aspect {
                force: self.forces[i],
                elan,
                icone: reserve.icone(&f.cle, &f.icone, cotes(cle, f.libre), c.teintes.texte),
                libre: f.libre,
                ouverte: f.ouverte,
                choisi,
                branches: if choisi { f.branches.iter().map(|b| raccourci(b.1)).collect() } else { Vec::new() },
                branche: m.roue.filter(|_| choisi).and_then(|r| r.branche),
            }
        })
    }

    /// L'ancien texte s'efface, puis le nouveau arrive : jamais deux noms lisibles l'un sur l'autre.
    fn centre(&mut self, m: &Moment<'_>, titre: &[String; 2], reserve: &Reserve, cle: &Cle) -> Vec<Ecrit> {
        let (u, c) = cle.repere();
        let e = cle.echelle;
        let rayon = if m.roue.is_some() { ROUE_DEDANS - 12.0 } else { CENTRE } * u;
        let (sortie, entree) = if self.ancien.is_some() {
            ((1.0 - self.fondu * 2.5).max(0.0), ((self.fondu - 0.3) / 0.7).clamp(0.0, 1.0))
        } else {
            (0.0, 1.0)
        };
        let couleurs = &m.scene.couleurs;
        // La plus ancienne part : il n'en faut jamais plus de deux à la fois.
        if self.lignes.len() > 8 {
            self.lignes.remove(0);
        }
        let mut ecrits = Vec::with_capacity(4);
        for (textes, a) in [(self.ancien.as_ref(), sortie), (Some(titre), entree)] {
            let Some(texte) = textes.filter(|_| a > SEUIL) else { continue };
            let place = (rayon, u);
            // Mesurer un texte prend plus de temps que de l'écrire : une fois suffit.
            #[allow(clippy::float_cmp)]
            let i = self.lignes.iter().position(|l| l.place == place && l.texte == *texte).unwrap_or_else(|| {
                let (corps, titre) = ajuster(&texte[0], rayon, u, e);
                let petit = (20.0 * u).max(11.0 * e);
                let (_, sous) = couper(&texte[1], rayon, petit, cosmic::font::default());
                self.lignes.push(Lignes { texte: texte.clone(), place, corps: [corps, petit], ecrit: [titre, sous] });
                self.lignes.len() - 1
            });
            let Lignes { corps: [corps, petit], ecrit: [titre, sous], .. } = &self.lignes[i];
            let ecart = 4.0 * u;
            let haut = Point::new(c.x, c.y - (petit * 1.3 + ecart) / 2.0);
            let bas = Point::new(c.x, c.y + (corps * 1.3 + ecart) / 2.0);
            for (texte, ou, corps, gras, couleur) in
                [(titre, haut, *corps, true, couleurs.teintes.texte), (sous, bas, *petit, false, couleurs.doux)]
            {
                if !texte.is_empty() {
                    let masque = reserve.texte(texte, corps, gras);
                    ecrits.extend(masque.map(|p| Ecrit::centre(p, ou, alpha(couleur, couleur.a * a))));
                }
            }
        }
        ecrits
    }
}

/// Nom de chaque raccourci, à droite de son bouton.
fn noms_des_raccourcis(m: &Moment<'_>, reserve: &Reserve, cle: &Cle, aspects: &[Aspect; FILS]) -> Vec<Ecrit> {
    let Some(i) = m.roue.and_then(|r| r.choix) else { return Vec::new() };
    let (u, c) = cle.repere();
    let branches = &m.scene.fils[i].branches;
    let force = aspects[i].force;
    if force <= SEUIL {
        return Vec::new();
    }
    branches
        .iter()
        .enumerate()
        .filter_map(|(j, b)| {
            let p = polaire(c, BRANCHES * u, angle_branche(i, j, branches.len()));
            let masque = reserve.texte(&b.0, (25.0 * u).max(13.0 * cle.echelle), true)?;
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            let coin = ((p.x + 52.0 * u).round() as i64, (p.y - masque.height() as f32 / 2.0).round() as i64);
            let t = cle.teintes.texte;
            Some(Ecrit { masque, coin, couleur: alpha(t, t.a * force) })
        })
        .collect()
}

/// Largeur d'un texte une fois écrit.
pub fn largeur(texte: &str, corps: f32, police: Font) -> f32 {
    <Renderer as text::Renderer>::Paragraph::with_text(text::Text {
        content: texte,
        bounds: Size::INFINITE,
        size: corps.into(),
        line_height: text::LineHeight::default(),
        font: police,
        align_x: text::Alignment::Default,
        align_y: Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
        ellipsize: text::Ellipsize::None,
    })
    .min_width()
}

/// Centre un texte sur un point. Il est placé par son coin : le rendu sans carte graphique
/// ne rafraîchit que la moitié d'un texte qu'on lui demande de centrer.
pub fn ecrire(f: &mut Frame, texte: String, c: Point, corps: f32, police: Font, couleur: Color) {
    let l = largeur(&texte, corps, police);
    let hauteur = text::LineHeight::default().to_absolute(corps.into()).0;
    f.fill_text(Text {
        content: texte,
        position: Point::new((c.x - l / 2.0).round(), (c.y - hauteur / 2.0).round()),
        color: couleur,
        size: corps.into(),
        font: police,
        ..Text::default()
    });
}

/// Corps du titre : un nom long rétrécit avant d'être coupé.
fn ajuster(titre: &str, rayon: f32, u: f32, echelle: f32) -> (f32, String) {
    let petit = 12.0 * echelle;
    let grand = (50.0 * u).max(petit);
    let l = largeur(titre, grand, cosmic::font::bold()).max(1.0);
    let corps = (grand * 1.6 * rayon / l).clamp((18.0 * u).max(petit), grand);
    couper(titre, rayon, corps, cosmic::font::bold())
}

fn couper(texte: &str, rayon: f32, corps: f32, police: Font) -> (f32, String) {
    let place = 1.8 * rayon;
    if largeur(texte, corps, police) <= place {
        return (corps, texte.into());
    }
    let mut debut: String = texte.into();
    while debut.pop().is_some() {
        let essai = format!("{}…", debut.trim_end());
        if largeur(&essai, corps, police) <= place {
            return (corps, essai);
        }
    }
    (corps, String::new())
}

pub fn dessiner(r: &mut Renderer, h: &icon::Handle, ou: Rectangle, encre: Color, cadre: Rectangle) {
    match &h.data {
        icon::Data::Svg(s) => {
            let mut dessin = svg::Svg::new(s.clone());
            dessin.color = h.symbolic.then_some(encre);
            r.draw_svg(dessin, ou, cadre);
        }
        icon::Data::Image(img) => {
            // Une image qui n'est pas carrée garde ses proportions.
            let voulue = r.measure_image(img).map_or(ou.size(), |m| {
                #[allow(clippy::cast_precision_loss)]
                let (l, h) = (m.width.max(1) as f32, m.height.max(1) as f32);
                let k = (ou.width / l).min(ou.height / h);
                Size::new(l * k, h * k)
            });
            let ou = Rectangle::new(
                Point::new(ou.center_x() - voulue.width / 2.0, ou.center_y() - voulue.height / 2.0),
                voulue,
            );
            r.draw_image(image::Image::new(img.clone()), ou, cadre);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ECRAN: Size = Size { width: 1920.0, height: 1200.0 };

    fn icone(i: usize) -> Point {
        polaire(Point::new(960.0, 600.0), ANNEAU, angle(i))
    }

    #[test]
    fn la_lumiere_monte_en_approchant() {
        assert!((proximite(0.0) - 1.0).abs() < f32::EPSILON);
        assert!(proximite(LOIN) == 0.0 && proximite(900.0) == 0.0);
        let mut avant = 0.0;
        for d in (0..=300u16).rev() {
            let f = proximite(f32::from(d));
            assert!(f >= avant, "la lumière baisse à {d}");
            // Jamais de saut : un pixel de souris change la force d'un cinquantième au plus.
            assert!(f - avant < 0.02, "saut de {} à {d}", f - avant);
            avant = f;
        }
    }

    #[test]
    fn les_voisins_s_eclairent_un_peu() {
        let f = cibles_du_bureau(ECRAN, Some(icone(2)));
        assert!((f[2] - 1.0).abs() < f32::EPSILON);
        assert!(f.iter().enumerate().all(|(i, v)| i == 2 || *v < 0.05), "{f:?}");
        // À mi-chemin de deux icônes : les deux, à égalité, à moitié éteintes.
        let (a, b) = (icone(2), icone(3));
        let f = cibles_du_bureau(ECRAN, Some(Point::new(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y))));
        assert!((f[2] - f[3]).abs() < 0.001 && f[2] > 0.15 && f[2] < 0.6, "{f:?}");
        assert!(f[6] == 0.0);
        // Au centre, au loin, ou sans souris : tout est éteint.
        for p in [Some(Point::new(960.0, 600.0)), Some(Point::ORIGIN), None] {
            assert!(cibles_du_bureau(ECRAN, p).iter().all(|v| *v == 0.0), "{p:?}");
        }
    }

    #[test]
    fn glisse_puis_s_arrete() {
        let mut v = Vie { cibles: std::array::from_fn(|i| if i == 1 { 1.0 } else { 0.0 }), ouverture: 1.0, ..Vie::default() };
        let depart = Instant::now();
        let mut avant = 0.0;
        let mut images = 0u32;
        while v.avancer(depart + Duration::from_millis(16) * images) {
            assert!(v.forces[1] > avant && v.forces[1] < 1.0);
            assert!(v.forces[1] - avant < 0.25, "pop de {}", v.forces[1] - avant);
            avant = v.forces[1];
            images += 1;
            assert!(images < 60, "ne s'arrête pas");
        }
        assert!((v.forces[1] - 1.0).abs() < f32::EPSILON && images > 8);
        assert!(!v.avancer(depart + Duration::from_secs(9)), "au repos, plus rien à dessiner");
        // Après un long repos, le départ reste doux.
        v.cibles[1] = 0.0;
        v.avancer(depart + Duration::from_secs(99));
        assert!(v.forces[1] > 0.7);
    }

    #[test]
    fn le_texte_passe_en_fondu() {
        let t = |a: &str| [a.to_string(), String::new()];
        let mut v = Vie::default();
        assert!(!v.titrer(&t("23:58")), "le premier texte est là tout de suite");
        assert!(!v.titrer(&t("23:58")));
        assert!(v.titrer(&t("Fichiers")));
        let mut images = 0;
        while v.avancer(Instant::now()) || images == 0 {
            images += 1;
            std::thread::sleep(Duration::from_millis(5));
            assert!(images < 200);
        }
        assert!(v.ancien.is_none());
    }

    #[test]
    fn noms_longs() {
        let court = ajuster("23:58", 142.0, 1.0, 1.0);
        assert_eq!(court, (50.0, "23:58".into()));
        let (corps, nom) = ajuster("Apparence Seda", 142.0, 1.0, 1.0);
        assert_eq!(nom, "Apparence Seda");
        assert!(corps > 25.0 && largeur(&nom, corps, cosmic::font::bold()) <= 1.7 * 142.0);
        let (corps, nom) = ajuster("Éditeur de très grandes images médicales", 142.0, 1.0, 1.0);
        assert!(nom.ends_with('…') && corps >= 18.0, "{nom}");
        assert!(largeur(&nom, corps, cosmic::font::bold()) <= 1.8 * 142.0);
        assert_eq!(ajuster("", 60.0, 0.4, 1.0).1, "");
    }

    #[test]
    fn meme_allure_a_toutes_les_cadences() {
        let vers = |pas: u64| {
            let mut v = Vie { cibles: [1.0; FILS], ..Vie::default() };
            v.derniere = Some(Instant::now());
            let t = v.derniere.unwrap();
            for k in 1..=(96 / pas) {
                v.avancer(t + Duration::from_millis(k * pas));
            }
            v.forces[0]
        };
        assert!((vers(16) - vers(8)).abs() < 0.01 && (vers(16) - vers(4)).abs() < 0.01);
    }
}
