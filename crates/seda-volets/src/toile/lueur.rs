//! Ce qui bouge sous la souris : halos, icônes et lettres.
//!
//! Chaque fil a une force, de 0 à 1. Sur le bureau, elle suit la distance de la souris :
//! un fil s'éclaire peu à peu quand on s'en approche, et ses voisins un peu aussi. Sur la
//! roue, elle suit la direction choisie. Entre deux images, la force glisse vers sa cible :
//! rien n'apparaît ni ne disparaît d'un coup. Au repos, plus rien n'est redessiné.

use super::{
    ANNEAU, BRANCHES, CENTRE, DEMI, Message, ROUE_DEDANS, ROUE_DEHORS, Roue, Teintes, Toile, alpha, angle,
    angle_branche, carre, disque_flou, lettre, melange, part, point, polaire, repere, teintes, trait_fin,
};
use crate::style::{self, traces};
use cosmic::iced::advanced::graphics::geometry::Renderer as _;
use cosmic::iced::advanced::image::Renderer as _;
use cosmic::iced::advanced::layout::{self, Layout};
use cosmic::iced::advanced::svg::Renderer as _;
use cosmic::iced::advanced::widget::{Tree, Widget, tree};
use cosmic::iced::advanced::text::{self, Paragraph as _};
use cosmic::iced::advanced::{Clipboard, Renderer as _, Shell, image, renderer, svg};
use cosmic::iced::alignment::Vertical;
use cosmic::iced::widget::canvas::{Frame, LineCap, Path, Stroke, Text};
use cosmic::iced::{Color, Event, Font, Length, Point, Rectangle, Size, Vector, mouse, window};
use cosmic::widget::icon;
use cosmic::{Element, Renderer, Theme};
use seda::toile::FILS;
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Distances à l'icône, sur la maquette : pleine lumière en deçà, rien au-delà.
const PRES: f32 = 36.0;
const LOIN: f32 = 300.0;
/// Durée caractéristique du glissement d'une force vers sa cible.
const ELAN: f32 = 0.075;
/// Durée du passage d'un texte à l'autre, au centre.
const FONDU: f32 = 0.16;
/// Une force plus faible ne se voit pas.
const SEUIL: f32 = 0.004;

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

/// État gardé d'une image à l'autre, propre à chaque écran.
#[derive(Default)]
struct Vie {
    forces: [f32; FILS],
    cibles: [f32; FILS],
    derniere: Option<Instant>,
    /// Halo déjà dessiné, refait si la couleur d'accent change.
    halo: RefCell<Option<([u8; 3], image::Handle)>>,
    /// Icônes prêtes à dessiner, refaites si une appli ou le thème d'icônes change.
    icones: RefCell<Option<Icones>>,
    /// Texte du centre, celui qu'il remplace, et où en est le passage, de 0 à 1.
    titre: Option<[String; 2]>,
    ancien: Option<[String; 2]>,
    fondu: f32,
    /// Ouverture de la roue, de 0 à 1 : les icônes partent du centre et prennent place.
    ouverture: f32,
}

struct Icones {
    version: u32,
    theme: String,
    /// `None` : fil libre.
    fils: [Option<icon::Handle>; FILS],
    plus: icon::Handle,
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

    fn halo(&self, accent: Color) -> image::Handle {
        let [r, g, b, _] = accent.into_rgba8();
        let mut garde = self.halo.borrow_mut();
        match &*garde {
            Some((couleur, h)) if *couleur == [r, g, b] => h.clone(),
            _ => {
                // Fondu doux jusqu'au bord : aucun cercle net, même sur un fond clair.
                let h = disque_flou([r, g, b], |d| 0.8 * (1.0 - d).powi(2) * (1.0 + 2.0 * d));
                *garde = Some(([r, g, b], h.clone()));
                h
            }
        }
    }
}

impl Icones {
    fn nouvelles(toile: &Toile, theme: String) -> Self {
        Self {
            version: toile.version,
            theme,
            fils: std::array::from_fn(|i| toile.fil(i).map(|f| f.appli.icone.clone().refreshed())),
            plus: style::dessin(traces::PLUS),
        }
    }
}

/// Entre deux valeurs, selon la force.
fn entre(a: f32, b: f32, f: f32) -> f32 {
    a + (b - a) * f
}

/// Couche posée par-dessus la toile fixe. Elle ne prend jamais la souris : les clics
/// restent à la couche du dessous.
pub struct Lueur<'a> {
    toile: &'a Toile,
    roue: Option<Roue>,
    /// Texte du centre : le titre, puis une ligne plus discrète.
    titre: [String; 2],
}

impl<'a> Lueur<'a> {
    pub fn element(toile: &'a Toile, roue: Option<Roue>, titre: [String; 2]) -> Element<'a, Message> {
        Element::new(Self { toile, roue, titre })
    }

    fn cibles(&self, taille: Size, souris: Option<Point>) -> [f32; FILS] {
        match self.roue {
            Some(roue) => std::array::from_fn(|i| if roue.choix == Some(i) { 1.0 } else { 0.0 }),
            None => cibles_du_bureau(taille, souris),
        }
    }

    fn halos(vie: &Vie, r: &mut Renderer, t: &Teintes, cadre: Rectangle) {
        let (u, c) = repere(cadre.size());
        for (i, force) in vie.forces.into_iter().enumerate().filter(|(_, f)| *f > SEUIL) {
            let rayon = entre(120.0, 200.0, force) * u;
            let p = polaire(c, ANNEAU * u, angle(i));
            let ou = autour(cadre, p, Size::new(2.0 * rayon, 2.0 * rayon));
            r.draw_image(image::Image::new(vie.halo(t.accent)).opacity(force), ou, cadre);
        }
    }

    fn traits_du_bureau(&self, f: &mut Frame, t: &Teintes, theme: &Theme, i: usize, force: f32) {
        let (u, c) = repere(f.size());
        let p = polaire(c, ANNEAU * u, angle(i));
        if force > SEUIL {
            let bout = entre(58.0, 68.0, force);
            let l = Path::line(polaire(c, (CENTRE + 2.0) * u, angle(i)), polaire(c, (ANNEAU - bout) * u, angle(i)));
            for (largeur, a) in [(18.0, 0.12), (12.0, 0.2), (8.0, 0.35)] {
                f.stroke(&l, Stroke { line_cap: LineCap::Butt, ..trait_fin(alpha(t.accent, a * force), largeur * u) });
            }
            let clair = melange(t.soie, t.nuit_inverse(), 0.4);
            f.stroke(&l, trait_fin(alpha(clair, force), entre(2.0, 4.0, force) * u));
        }
        match self.toile.fil(i) {
            None => {
                let vide = carre(p, entre(104.0, 116.0, force) * u);
                f.fill(&vide, alpha(t.fond, 0.6));
                f.stroke(&vide, trait_fin(alpha(t.soie, entre(0.4, 0.9, force)), 1.6 * u));
            }
            Some(x) if x.ouverte => point(f, t, Point::new(p.x, p.y + entre(66.0, 82.0, force) * u), u),
            Some(_) => {}
        }
        let ici = polaire(c, (ANNEAU + entre(90.0, 108.0, force)) * u, angle(i));
        let cote = entre(34.0, 40.0, force) * u;
        let forme = carre(ici, cote);
        // La touche ne prend la couleur que tout près : à mi-chemin, sa lettre se perdrait.
        let force = ((force - 0.7) / 0.3).clamp(0.0, 1.0);
        let fond = melange(t.fond, t.accent, force);
        f.fill(&forme, alpha(fond, entre(0.8, 1.0, force)));
        f.stroke(&forme, trait_fin(alpha(t.soie, 0.4), cote / 28.0));
        lettre(f, self.toile.lettres[i], ici, (cote * 0.54).round(), melange(t.texte, style::encre(theme), force));
    }

    /// L'ancien texte s'efface, puis le nouveau arrive : jamais deux noms lisibles l'un sur l'autre.
    fn centre(&self, f: &mut Frame, vie: &Vie, t: &Teintes, doux: Color) {
        let (u, c) = repere(f.size());
        let rayon = if self.roue.is_some() { ROUE_DEDANS - 12.0 } else { CENTRE } * u;
        let (sortie, entree) = if vie.ancien.is_some() {
            ((1.0 - vie.fondu * 2.5).max(0.0), ((vie.fondu - 0.3) / 0.7).clamp(0.0, 1.0))
        } else {
            (0.0, 1.0)
        };
        for (textes, a) in [(vie.ancien.as_ref(), sortie), (Some(&self.titre), entree)] {
            let Some([titre, sous]) = textes.filter(|_| a > SEUIL) else { continue };
            let (corps, titre) = ajuster(titre, rayon, u);
            let petit = (20.0 * u).max(11.0);
            let (_, sous) = couper(sous, rayon, petit, cosmic::font::default());
            let ecart = 4.0 * u;
            let haut = Point::new(c.x, c.y - (petit * 1.3 + ecart) / 2.0);
            let bas = Point::new(c.x, c.y + (corps * 1.3 + ecart) / 2.0);
            ecrire(f, titre, haut, corps, cosmic::font::bold(), alpha(t.texte, t.texte.a * a));
            ecrire(f, sous, bas, petit, cosmic::font::default(), alpha(doux, doux.a * a));
        }
    }

    fn part_de_roue(&self, f: &mut Frame, t: &Teintes, roue: Roue, i: usize, force: f32) {
        let (u, c) = repere(f.size());
        let p = part(c, ROUE_DEDANS * u, (ROUE_DEHORS + 14.0 * force) * u, angle(i), DEMI);
        f.fill(&p, alpha(t.accent, force));
        f.stroke(&p, trait_fin(alpha(t.soie, 0.8 * force), 1.6 * u));
        if self.toile.fil(i).is_some_and(|x| x.ouverte) {
            point(f, t, polaire(c, (ROUE_DEDANS + 13.0) * u, angle(i)), u);
        }
        if roue.choix != Some(i) {
            return;
        }
        let n = self.toile.nombre_branches(Some(i));
        for j in 0..n {
            let a = angle_branche(i, j, n);
            let depart = angle(i) + (a - angle(i)) * 0.42;
            let bout = entre(ROUE_DEHORS + 40.0, BRANCHES - 34.0, force);
            let l = Path::line(polaire(c, (ROUE_DEHORS + 16.0) * u, depart), polaire(c, bout * u, a));
            let (largeur, a) = if roue.branche == Some(j) { (4.5, 1.0) } else { (3.0, 0.75) };
            f.stroke(&l, trait_fin(alpha(t.soie, a * force), largeur * u));
        }
    }

    fn icone(&self, r: &mut Renderer, icones: &Icones, encre: Color, cadre: Rectangle, i: usize, (force, ouverture): (f32, f32)) {
        let (u, c) = repere(cadre.size());
        let (rayon, cote) = if self.roue.is_some() {
            (entre(206.0, 223.0, force), entre(76.0, 86.0, force))
        } else {
            (ANNEAU, entre(104.0, 132.0, force))
        };
        // Départ vif, arrivée douce. L'appui sur une touche n'attend jamais la fin.
        let elan = if self.roue.is_some() { 1.0 - (1.0 - ouverture).powi(3) } else { 1.0 };
        let p = polaire(c, rayon * u * entre(0.82, 1.0, elan), angle(i));
        // Par pas de deux pixels : le centre ne tremble pas, et une icône vectorielle n'est
        // pas recalculée à chaque image.
        let pair = |v: f32| ((v / 2.0).round() * 2.0).max(8.0);
        let (dessin, cote) = match &icones.fils[i] {
            Some(h) => (h, cote),
            None => (&icones.plus, cote * 0.4),
        };
        dessiner(r, dessin, autour(cadre, p, carre_de(pair(cote * u))), encre, cadre);
    }
}

/// Largeur d'un texte une fois écrit.
fn largeur(texte: &str, corps: f32, police: Font) -> f32 {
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
fn ecrire(f: &mut Frame, texte: String, c: Point, corps: f32, police: Font, couleur: Color) {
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
fn ajuster(titre: &str, rayon: f32, u: f32) -> (f32, String) {
    let grand = (50.0 * u).max(12.0);
    let l = largeur(titre, grand, cosmic::font::bold()).max(1.0);
    let corps = (grand * 1.6 * rayon / l).clamp((18.0 * u).max(12.0), grand);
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

const fn carre_de(cote: f32) -> Size {
    Size::new(cote, cote)
}

/// Place une taille au centre d'un point du cadre, sur des pixels entiers.
fn autour(cadre: Rectangle, p: Point, taille: Size) -> Rectangle {
    let coin = Point::new((p.x - taille.width / 2.0).round(), (p.y - taille.height / 2.0).round());
    Rectangle::new(coin + Vector::new(cadre.x, cadre.y), taille)
}

fn dessiner(r: &mut Renderer, h: &icon::Handle, ou: Rectangle, encre: Color, cadre: Rectangle) {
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

impl Widget<Message, Theme, Renderer> for Lueur<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Vie>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Vie::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limites: &layout::Limits) -> layout::Node {
        layout::atomic(limites, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        arbre: &mut Tree,
        evenement: &Event,
        place: Layout<'_>,
        souris: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        coque: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let vie = arbre.state.downcast_mut::<Vie>();
        let cadre = place.bounds();
        match evenement {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft | mouse::Event::CursorEntered)
            | Event::Window(window::Event::RedrawRequested(_)) => {
                let ici = match evenement {
                    Event::Mouse(mouse::Event::CursorLeft) => None,
                    _ => souris.position_in(cadre),
                };
                vie.cibles = self.cibles(cadre.size(), ici);
            }
            _ => return,
        }
        let retitre = vie.titrer(&self.titre);
        let bouge = match evenement {
            Event::Window(window::Event::RedrawRequested(maintenant)) => vie.avancer(*maintenant),
            _ => vie.forces.iter().zip(vie.cibles).any(|(f, c)| (f - c).abs() > SEUIL),
        };
        if bouge || retitre {
            coque.request_redraw();
        }
    }

    fn draw(
        &self,
        arbre: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        place: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let cadre = place.bounds();
        if cadre.width < 1.0 || cadre.height < 1.0 {
            return;
        }
        let vie = arbre.state.downcast_ref::<Vie>();
        let t = teintes(theme);
        // Une couche par nature de dessin : sinon les images passeraient devant les traits.
        if self.roue.is_none() {
            r.with_layer(cadre, |r| Self::halos(vie, r, &t, cadre));
        }
        r.with_layer(cadre, |r| {
            let mut f = Frame::new(r, cadre.size());
            for (i, force) in vie.forces.into_iter().enumerate() {
                match self.roue {
                    None => self.traits_du_bureau(&mut f, &t, theme, i, force),
                    Some(roue) if force > SEUIL => self.part_de_roue(&mut f, &t, roue, i, force),
                    Some(_) => {}
                }
            }
            self.centre(&mut f, vie, &t, style::doux(theme));
            let dessin = f.into_geometry();
            r.with_translation(Vector::new(cadre.x, cadre.y), |r| r.draw_geometry(dessin));
        });
        let mut garde = vie.icones.borrow_mut();
        let theme_icones = cosmic::icon_theme::default();
        let icones = match garde.take() {
            Some(i) if i.version == self.toile.version && i.theme == theme_icones => i,
            _ => Icones::nouvelles(self.toile, theme_icones),
        };
        r.with_layer(cadre, |r| {
            for (i, force) in vie.forces.into_iter().enumerate() {
                self.icone(r, &icones, t.texte, cadre, i, (force, vie.ouverture));
            }
        });
        *garde = Some(icones);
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
        let court = ajuster("23:58", 142.0, 1.0);
        assert_eq!(court, (50.0, "23:58".into()));
        let (corps, nom) = ajuster("Apparence Seda", 142.0, 1.0);
        assert_eq!(nom, "Apparence Seda");
        assert!(corps > 25.0 && largeur(&nom, corps, cosmic::font::bold()) <= 1.7 * 142.0);
        let (corps, nom) = ajuster("Éditeur de très grandes images médicales", 142.0, 1.0);
        assert!(nom.ends_with('…') && corps >= 18.0, "{nom}");
        assert!(largeur(&nom, corps, cosmic::font::bold()) <= 1.8 * 142.0);
        assert_eq!(ajuster("", 60.0, 0.4).1, "");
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
