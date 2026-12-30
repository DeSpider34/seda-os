//! Bureau « Toile » et roue : huit applis en cercle, une par direction.
//!
//! La même disposition sert deux fois. Sur le bureau vide, elle est posée sur le fond
//! d'écran. Par-dessus les fenêtres, c'est la roue que montre la touche Super maintenue.
//! Tout est dessiné à partir de la hauteur de l'écran : `u` vaut un pixel sur 1200.

use cosmic::iced::advanced::Renderer as _;
use cosmic::iced::advanced::graphics::geometry::Renderer as _;
use cosmic::iced::advanced::image::{self, Renderer as _};
use cosmic::iced::alignment::Vertical;
use cosmic::iced::core::text::Alignment as Aligne;
use cosmic::iced::widget::canvas::gradient::Linear;
use cosmic::iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke, Style, Text, path};
use cosmic::iced::{Color, Point, Rectangle, Size};
use cosmic::widget::icon;
use cosmic::{Renderer, Theme};
use seda::toile::{FILS, Places};
use std::f32::consts::{FRAC_PI_4, FRAC_PI_8, PI};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use crate::lanceur::{Action, Appli, Cible, Sens};
use crate::style::{self, traces};

#[cfg(test)]
mod mesure;
mod peintre;
pub mod surface;
mod vie;
use peintre::Cle;

/// Rayons sur la maquette de 1200 de haut.
const CENTRE: f32 = 142.0;
const ANNEAU: f32 = 330.0;
const ROUE_DEDANS: f32 = 138.0;
const ROUE_DEHORS: f32 = 292.0;
const BRANCHES: f32 = 418.0;
const ECART_BRANCHES: f32 = 21.5 * PI / 180.0;

/// Ce que l'on montre ou touche.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Zone {
    Centre,
    Fil(usize),
    Branche(usize),
}

#[derive(Clone, Copy, Debug)]
pub enum Message {
    Survol(Option<Zone>),
    /// `None` : à côté de tout.
    Clic(Option<Zone>),
    ClicDroit(usize),
}

/// Raccourci à l'intérieur d'une appli : un dossier, une page de réglages…
pub struct Branche {
    nom: String,
    trace: &'static str,
    pub cible: Cible,
}

/// Ordre dans lequel les fils souples sont pris. Au départ : images, musique, éditeur,
/// magasin.
const ORDRE: [usize; FILS] = [6, 4, 7, 0, 5, 3, 1, 2];

/// Une appli posée sur un fil.
pub struct Fil {
    pub appli: Arc<Appli>,
    pub branches: Vec<Branche>,
    /// Elle a au moins une fenêtre.
    pub ouverte: bool,
}

#[derive(Default)]
pub struct Toile {
    fils: [Option<Fil>; FILS],
    lettres: [char; FILS],
    /// Heure et date affichées au centre du bureau.
    pub heure: (String, String),
    /// Appli ouverte qui occupe un fil souple. Elle le garde jusqu'à sa fermeture.
    invitees: [Option<String>; FILS],
    /// Change quand une appli posée change.
    version: u32,
    glisse: (i8, i8),
}

/// Roue ouverte. `choix` est la direction prise, `branche` le deuxième cran.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Roue {
    pub choix: Option<usize>,
    pub branche: Option<usize>,
    /// Super est encore appuyée : la relâcher valide.
    pub tenue: bool,
}

impl Roue {
    /// Va vers un fil. Insister sur le même passe d'une branche à l'autre.
    pub fn viser(&mut self, fil: usize, branches: usize) {
        if self.choix == Some(fil) {
            self.branche = match self.branche {
                None if branches > 0 => Some(0),
                Some(b) if b + 1 < branches => Some(b + 1),
                _ => None,
            };
        } else {
            self.choix = Some(fil);
            self.branche = None;
        }
    }

    /// Gauche et droite tournent. Haut va plus loin sur le fil, bas revient vers le centre.
    pub fn bouger(&mut self, sens: Sens, branches: usize) {
        let Some(c) = self.choix else {
            self.choix = Some(match sens {
                Sens::Haut => 0,
                Sens::Droite => 2,
                Sens::Bas => 4,
                Sens::Gauche => 6,
            });
            return;
        };
        match (sens, self.branche) {
            (Sens::Droite, Some(b)) => self.branche = Some((b + 1).min(branches.saturating_sub(1))),
            (Sens::Gauche, Some(b)) => self.branche = Some(b.saturating_sub(1)),
            (Sens::Droite, None) => self.choix = Some((c + 1) % FILS),
            (Sens::Gauche, None) => self.choix = Some((c + FILS - 1) % FILS),
            // La branche du milieu est dans l'axe du fil.
            (Sens::Haut, None) if branches > 0 => self.branche = Some((branches - 1) / 2),
            (Sens::Haut, _) => {}
            (Sens::Bas, _) => self.branche = None,
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn angle(fil: usize) -> f32 {
    fil as f32 * FRAC_PI_4 - 2.0 * FRAC_PI_4
}

#[allow(clippy::cast_precision_loss)]
fn angle_branche(fil: usize, i: usize, nombre: usize) -> f32 {
    angle(fil) + (i as f32 - (nombre.max(1) - 1) as f32 / 2.0) * ECART_BRANCHES
}

fn polaire(c: Point, r: f32, a: f32) -> Point {
    Point::new(c.x + r * a.cos(), c.y + r * a.sin())
}

/// Taille d'un pixel de maquette, et centre de l'écran.
fn repere(taille: Size) -> (f32, Point) {
    let u = (taille.height / 1200.0).min(taille.width / 1300.0).max(0.4);
    (u, Point::new(taille.width / 2.0, taille.height / 2.0))
}

fn glisser(p: Point, (x, y): (i8, i8)) -> Point {
    Point::new(p.x + f32::from(x), p.y + f32::from(y))
}

/// Durée d'une place, en secondes.
const PAS_OLED: u64 = 240;

/// Écart du centre à ce moment, de -8 à 8 pixels. Il change de deux pixels toutes les quatre
/// minutes : on ne le voit pas, et aucun trait ne reste longtemps au même endroit.
fn glisse(secondes: u64) -> (i8, i8) {
    // Deux allers-retours de 8 et 7 pas, sans diviseur commun : le cercle passe partout.
    let va_et_vient = |pas: u64, n: u64| {
        let p = pas % (2 * n);
        i8::try_from(2 * p.min(2 * n - p)).unwrap_or(0) - i8::try_from(n).unwrap_or(0)
    };
    let pas = secondes / PAS_OLED;
    (va_et_vient(pas, 8), va_et_vient(pas, 7))
}

/// Direction pointée depuis le centre.
fn secteur(c: Point, p: Point) -> usize {
    let a = (p.y - c.y).atan2(p.x - c.x) + 2.0 * FRAC_PI_4 + FRAC_PI_8;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = (a.rem_euclid(2.0 * PI) / FRAC_PI_4) as usize;
    s % FILS
}

fn zone_bureau(taille: Size, p: Point) -> Option<Zone> {
    let (u, c) = repere(taille);
    if c.distance(p) <= CENTRE * u {
        return Some(Zone::Centre);
    }
    let s = secteur(c, p);
    (polaire(c, ANNEAU * u, angle(s)).distance(p) <= 78.0 * u).then_some(Zone::Fil(s))
}

fn zone_roue(taille: Size, p: Point, choix: Option<(usize, usize)>) -> Option<Zone> {
    let (u, c) = repere(taille);
    let d = c.distance(p) / u;
    if d < ROUE_DEDANS {
        return Some(Zone::Centre);
    }
    if let Some((fil, nombre)) = choix {
        let pres = (0..nombre).find(|i| {
            let b = polaire(c, BRANCHES * u, angle_branche(fil, *i, nombre));
            // Le nom est à droite de l'icône, il se clique aussi.
            (p.y - b.y).abs() <= 44.0 * u && (-44.0 * u..=240.0 * u).contains(&(p.x - b.x))
        });
        if let Some(i) = pres {
            return Some(Zone::Branche(i));
        }
    }
    (d <= ROUE_DEHORS + 14.0).then(|| Zone::Fil(secteur(c, p)))
}

/// Raccourcis proposés au deuxième cran, trois au plus.
fn branches(appli: &Arc<Appli>) -> Vec<Branche> {
    let id = appli.entree.id.as_str();
    if id.ends_with("CosmicFiles") || id.ends_with("Nautilus") {
        let dessin = |p: &PathBuf, i: usize| Branche {
            nom: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            trace: [traces::DOCUMENT, traces::IMAGE, traces::TELECHARGER][i.min(2)],
            cible: Cible::Fichier(p.as_path().into()),
        };
        return seda::toile::dossiers().iter().enumerate().map(|(i, (_, p))| dessin(p, i)).collect();
    }
    if id.ends_with("CosmicSettings") {
        let page = |nom: &str, trace, a: &'static [&'static str]| Branche {
            nom: nom.into(),
            trace,
            cible: Cible::Action(Action::Commande("cosmic-settings", a)),
        };
        return vec![
            page("Wi-Fi", traces::WIFI, &["wireless"]),
            page("Son", traces::SON, &["sound"]),
            page("Écrans", traces::REGLAGES, &["displays"]),
        ];
    }
    let actions = &appli.entree.desktop_actions;
    actions
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.exec.is_empty() && !a.name.is_empty())
        .take(3)
        .map(|(i, a)| Branche {
            nom: a.name.clone(),
            trace: traces::SUITE,
            cible: Cible::DansAppli(Arc::clone(appli), i),
        })
        .collect()
}

/// Vrai si cette fenêtre est à cette appli. Discord installé par le magasin s'appelle
/// « com.discordapp.Discord », et sa fenêtre « discord ».
pub fn est_a(fenetre: &str, appli: &Appli) -> bool {
    let id = appli.entree.id.as_str();
    fenetre.eq_ignore_ascii_case(id)
        || appli.entree.wm_class.as_deref().is_some_and(|c| fenetre.eq_ignore_ascii_case(c))
        || id.rsplit('.').next().is_some_and(|fin| fenetre.eq_ignore_ascii_case(fin))
}

/// Donne un fil souple à chaque appli ouverte qui n'est pas déjà sur la toile.
///
/// Une invitée ne change jamais de place tant qu'elle est ouverte : les doigts
/// retiennent une direction. Un fil fixe n'est jamais pris.
fn inviter(places: &Places, invitees: &mut [Option<String>; FILS], ouvertes: &[String]) {
    let est_ouverte = |id: &str| ouvertes.iter().any(|o| o == id);
    let posee = |id: &str| places.iter().any(|p| p.appli.as_deref() == Some(id));
    for (place, invitee) in places.iter().zip(invitees.iter_mut()) {
        if !invitee.as_deref().is_some_and(|id| place.souple && est_ouverte(id) && !posee(id)) {
            *invitee = None;
        }
    }
    for id in ouvertes {
        if posee(id) || invitees.iter().flatten().any(|i| i == id) {
            continue;
        }
        let libre = ORDRE.into_iter().find(|i| {
            let p = &places[*i];
            p.souple && invitees[*i].is_none() && !p.appli.as_deref().is_some_and(est_ouverte)
        });
        let Some(i) = libre else { return };
        invitees[i] = Some(id.clone());
    }
}

impl Toile {
    pub fn nouvelle() -> Self {
        Self { heure: maintenant(), ..Self::default() }
    }

    /// Met l'heure à jour, et déplace un peu le cercle quand c'est le moment.
    pub fn passer(&mut self, secondes: u64, proteger: impl FnOnce() -> bool) {
        self.heure = maintenant();
        let voulue = glisse(secondes);
        if voulue != self.glisse {
            self.glisse = if proteger() { voulue } else { (0, 0) };
        }
    }

    /// Relie les fils choisis aux applis installées.
    /// `fenetres` : noms d'applis des fenêtres ouvertes, la dernière utilisée d'abord.
    pub fn poser(&mut self, places: &Places, applis: &[Arc<Appli>], fenetres: &[String]) {
        self.lettres = seda::toile::lettres();
        let ouverte = |a: &Appli| fenetres.iter().any(|f| est_a(f, a));
        let mut ouvertes: Vec<String> = Vec::new();
        for a in fenetres.iter().filter_map(|f| applis.iter().find(|a| est_a(f, a))) {
            if !ouvertes.contains(&a.entree.id) {
                ouvertes.push(a.entree.id.clone());
            }
        }
        inviter(places, &mut self.invitees, &ouvertes);
        self.version = self.version.wrapping_add(1);
        self.fils = std::array::from_fn(|i| {
            let id = self.invitees[i].as_deref().or(places[i].appli.as_deref())?;
            let appli = applis.iter().find(|a| a.entree.id.eq_ignore_ascii_case(id))?;
            Some(Fil { appli: Arc::clone(appli), branches: branches(appli), ouverte: ouverte(appli) })
        });
    }

    pub fn fil(&self, i: usize) -> Option<&Fil> {
        self.fils.get(i)?.as_ref()
    }

    /// Fil dont la lettre vient d'être tapée.
    pub fn fil_de_lettre(&self, texte: &str) -> Option<usize> {
        let mut c = texte.chars();
        let l = c.next().filter(|_| c.next().is_none())?;
        self.lettres.iter().position(|x| x.eq_ignore_ascii_case(&l))
    }

    pub fn nombre_branches(&self, i: Option<usize>) -> usize {
        i.and_then(|i| self.fil(i)).map_or(0, |f| f.branches.len())
    }

    /// Ce qu'ouvre la roue dans sa position actuelle.
    pub fn cible(&self, roue: Roue) -> Option<Cible> {
        let fil = self.fil(roue.choix?)?;
        Some(match roue.branche {
            Some(b) => fil.branches.get(b)?.cible.clone(),
            None => Cible::Appli(Arc::clone(&fil.appli)),
        })
    }

    /// Ce qu'il faut montrer, prêt à passer au fil d'exécution qui dessine.
    pub fn scene(&self, couleurs: Couleurs) -> Scene {
        let theme = cosmic::icon_theme::default();
        let fils = std::array::from_fn(|i| match self.fil(i) {
            Some(f) => FilPeint {
                cle: format!("{theme}/{}", f.appli.entree.id),
                icone: f.appli.icone.clone().refreshed(),
                libre: false,
                ouverte: f.ouverte,
                nom: f.appli.entree.name.clone(),
                branches: f.branches.iter().map(|b| (b.nom.clone(), b.trace)).collect(),
            },
            None => FilPeint {
                cle: "+".into(),
                icone: style::dessin(traces::PLUS),
                libre: true,
                ouverte: false,
                nom: String::new(),
                branches: Vec::new(),
            },
        });
        Scene { fils, lettres: self.lettres, heure: self.heure.clone(), couleurs, glisse: self.glisse }
    }

    /// Change dès que `scene` donnerait autre chose, sans avoir à la construire.
    pub fn empreinte(&self) -> (u32, (i8, i8), String, String) {
        (self.version, self.glisse, self.heure.0.clone(), cosmic::icon_theme::default())
    }
}

/// Couleurs du thème, relevées une fois pour toute une image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Couleurs {
    pub teintes: Teintes,
    /// Texte posé sur la couleur d'accent.
    pub encre: Color,
    pub doux: Color,
    pub sombre: bool,
    pub transparent: bool,
}

impl Couleurs {
    pub fn de(t: &Theme) -> Self {
        Self {
            teintes: teintes(t),
            encre: style::encre(t),
            doux: style::doux(t),
            sombre: t.cosmic().is_dark,
            transparent: t.transparent,
        }
    }
}

pub struct FilPeint {
    /// Désigne le dessin de l'icône, thème compris.
    cle: String,
    icone: icon::Handle,
    libre: bool,
    ouverte: bool,
    nom: String,
    branches: Vec<(String, &'static str)>,
}

/// Tout ce que montrent le bureau et la roue.
pub struct Scene {
    fils: [FilPeint; FILS],
    lettres: [char; FILS],
    heure: (String, String),
    pub couleurs: Couleurs,
    pub glisse: (i8, i8),
}

/// `profil` donne l'opacité selon la distance au centre, de 0 à 1.
fn disque_flou(couleur: [u8; 3], profil: fn(f32) -> f32) -> image::Handle {
    const COTE: u16 = 160;
    let demi = f32::from(COTE) / 2.0;
    let mut v = Vec::with_capacity(usize::from(COTE) * usize::from(COTE) * 4);
    for y in 0..COTE {
        for x in 0..COTE {
            let d = (f32::from(x) + 0.5 - demi).hypot(f32::from(y) + 0.5 - demi) / demi;
            let a = if d >= 1.0 { 0.0 } else { profil(d).clamp(0.0, 1.0) };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            v.extend([couleur[0], couleur[1], couleur[2], (a * 255.0).round() as u8]);
        }
    }
    image::Handle::from_rgba(u32::from(COTE), u32::from(COTE), v)
}

/// Assombrit un peu le fond d'écran, pour que les fils se lisent partout.
static OMBRE_BUREAU: LazyLock<[image::Handle; 2]> = LazyLock::new(|| {
    let profil = |d: f32| 0.55 * (1.0 - d).min(0.7) / 0.7;
    [disque_flou([7, 6, 12], profil), disque_flou([255, 255, 255], profil)]
});
static OMBRE_ROUE: LazyLock<[image::Handle; 2]> = LazyLock::new(|| {
    // Pleine sous la roue, puis fondue juste autour.
    let sombre = |d: f32| 0.5 * ((1.0 - d) / 0.22).min(1.0);
    let clair = |d: f32| 0.22 * ((1.0 - d) / 0.22).min(1.0);
    [disque_flou([0, 0, 0], sombre), disque_flou([40, 30, 70], clair)]
});

// --- Dessin

fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn melange(a: Color, b: Color, k: f32) -> Color {
    let f = |x: f32, y: f32| x + (y - x) * k;
    Color::from_rgb(f(a.r, b.r), f(a.g, b.g), f(a.b, b.b))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teintes {
    accent: Color,
    /// Soie des fils : l'accent, éclairci sur un fond sombre.
    soie: Color,
    fond: Color,
    nuit: Color,
    texte: Color,
}

fn teintes(t: &Theme) -> Teintes {
    let accent = style::accent(t);
    let sombre = t.cosmic().is_dark;
    let fond: Color = t.cosmic().background(false).base.into();
    Teintes {
        accent,
        soie: if sombre { melange(accent, Color::WHITE, 0.45) } else { accent },
        fond: melange(fond, accent, 0.08),
        nuit: if sombre { Color::from_rgb8(7, 6, 12) } else { Color::WHITE },
        texte: style::texte(t),
    }
}

fn trait_fin(couleur: Color, l: f32) -> Stroke<'static> {
    Stroke {
        style: Style::Solid(couleur),
        width: l,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// Un tour de toile : huit arcs tendus vers le centre, comme sur le logo.
fn tour(c: Point, r: f32) -> Path {
    Path::new(|p| {
        p.move_to(polaire(c, r, angle(0)));
        for i in 0..FILS {
            p.quadratic_curve_to(polaire(c, r * 0.8, angle(i) + FRAC_PI_8), polaire(c, r, angle(i) + FRAC_PI_4));
        }
        p.close();
    })
}

/// Les tours, puis les huit fils entre `depart` et `bout`.
fn toile(f: &mut Frame, t: &Teintes, c: Point, tours: &[f32], (depart, bout): (f32, f32), force: f32) {
    let (u, _) = repere(f.size());
    let mut opacite = 0.62;
    let mut largeur = 2.2;
    for r in tours {
        f.stroke(&tour(c, r * u), trait_fin(alpha(t.soie, opacite * force), largeur * u));
        opacite -= 0.13;
        largeur -= 0.25;
    }
    for i in 0..FILS {
        let (a, b) = (polaire(c, depart * u, angle(i)), polaire(c, bout * u, angle(i)));
        let degrade = Linear::new(a, b)
            .add_stop(0.0, alpha(t.soie, 0.8 * force))
            .add_stop(0.55, alpha(t.soie, 0.42 * force))
            .add_stop(1.0, alpha(t.soie, 0.0));
        let trait_ = Stroke { style: Style::Gradient(degrade.into()), ..trait_fin(t.soie, 1.8 * u) };
        f.stroke(&Path::line(a, b), trait_);
    }
}

fn disque_central(f: &mut Frame, t: &Teintes, c: Point, r: f32, u: f32) {
    let p = Path::circle(c, r);
    f.fill(&p, alpha(t.fond, 0.92));
    f.stroke(&p, trait_fin(alpha(t.soie, 0.4), 1.8 * u));
}

fn lettre(f: &mut Frame, l: char, p: Point, corps: f32, couleur: Color) {
    f.fill_text(Text {
        content: l.to_string(),
        position: p,
        color: couleur,
        size: corps.into(),
        font: cosmic::font::bold(),
        align_x: Aligne::Center,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

/// Les deux surfaces qui partagent la même disposition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dessin {
    Bureau,
    Roue,
}

/// Tout ce qui ne bouge jamais. Peint une seule fois, voir `peintre`.
fn peindre_fond(r: &mut Renderer, taille: Size, cle: &Cle) {
    let (u, c) = repere(taille);
    let c = glisser(c, cle.glisse);
    let t = &cle.teintes;
    let plein = Rectangle::with_size(taille);
    let (ombres, centre, rayon) = match cle.dessin {
        Dessin::Bureau => (&*OMBRE_BUREAU, c, 640.0 * u),
        Dessin::Roue => (&*OMBRE_ROUE, Point::new(c.x, c.y + 14.0 * u), ROUE_DEHORS * 1.25 * u),
    };
    let ombre = ombres[usize::from(!cle.sombre)].clone();
    let ou = Rectangle::new(Point::new(centre.x - rayon, centre.y - rayon), Size::new(2.0 * rayon, 2.0 * rayon));
    r.with_layer(plein, |r| r.draw_image(image::Image::new(ombre), ou, plein));
    r.with_layer(plein, |r| {
        let mut cadre = Frame::new(r, taille);
        let f = &mut cadre;
        match cle.dessin {
            Dessin::Bureau => {
                toile(f, t, c, &[215.0, ANNEAU, 455.0, 585.0], (CENTRE, 720.0), 1.0);
                disque_central(f, t, c, CENTRE * u, u);
            }
            Dessin::Roue => {
                // Sans verre dépoli, le bureau reste net derrière : on le cache davantage.
                let voile = if cle.transparent { 0.45 } else { 0.86 };
                f.fill_rectangle(Point::ORIGIN, taille, alpha(t.nuit, voile));
                toile(f, t, c, &[ROUE_DEHORS + 92.0, ROUE_DEHORS + 190.0], (ROUE_DEHORS, ROUE_DEHORS + 270.0), 0.6);
                for (i, l) in cle.lettres.into_iter().enumerate() {
                    let p = part(c, ROUE_DEDANS * u, ROUE_DEHORS * u, angle(i), DEMI);
                    f.fill(&p, alpha(t.fond, 0.94));
                    f.stroke(&p, trait_fin(alpha(t.soie, 0.28), 1.6 * u));
                    let p = polaire(c, (ROUE_DEHORS - 20.0) * u, angle(i));
                    lettre(f, l, p, (18.0 * u).max(10.0), alpha(t.texte, 0.75));
                }
                disque_central(f, t, c, (ROUE_DEDANS - 12.0) * u, u);
            }
        }
        r.draw_geometry(cadre.into_geometry());
    });
}

impl Teintes {
    /// Le contraire du fond : blanc sur sombre, noir sur clair.
    fn nuit_inverse(&self) -> Color {
        if self.nuit.r < 0.5 { Color::WHITE } else { Color::BLACK }
    }
}

/// Arc de cercle à la suite du tracé. `Builder::arc` en commencerait un nouveau, et la
/// forme ne serait plus fermée.
fn arrondir(p: &mut path::Builder, c: Point, r: f32, de: f32, a: f32) {
    let k = r * 4.0 / 3.0 * ((a - de) / 4.0).tan();
    let vers = |angle: f32, k: f32| {
        let q = polaire(c, r, angle);
        Point::new(q.x - k * angle.sin(), q.y + k * angle.cos())
    };
    p.bezier_curve_to(vers(de, k), vers(a, -k), polaire(c, r, a));
}

/// Demi-ouverture d'une part de la roue.
const DEMI: f32 = 21.4 * PI / 180.0;

/// Une part de la roue, entre deux rayons et deux angles.
fn part(c: Point, dedans: f32, dehors: f32, milieu: f32, demi: f32) -> Path {
    Path::new(|p| {
        let (de, a) = (milieu - demi, milieu + demi);
        p.move_to(polaire(c, dedans, de));
        p.line_to(polaire(c, dehors, de));
        arrondir(p, c, dehors, de, a);
        p.line_to(polaire(c, dedans, a));
        arrondir(p, c, dedans, a, de);
        p.close();
    })
}

/// Heure et date, écrites en français.
pub fn maintenant() -> (String, String) {
    let m = jiff::Zoned::now();
    const JOURS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
    const MOIS: [&str; 12] = [
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre",
        "décembre",
    ];
    let jour = JOURS[usize::try_from(m.weekday().to_monday_zero_offset()).unwrap_or(0).min(6)];
    let mois = MOIS[usize::try_from(m.month() - 1).unwrap_or(0).min(11)];
    (format!("{:02}:{:02}", m.hour(), m.minute()), format!("{jour} {} {mois}", m.day()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cercle_se_promene_sans_s_eloigner_ni_sauter() {
        let places: Vec<_> = (0..200).map(|i| glisse(i * PAS_OLED)).collect();
        assert!(places.iter().all(|(x, y)| x.abs() <= 8 && y.abs() <= 7));
        assert!(places.windows(2).all(|p| (p[0].0 - p[1].0).abs() <= 2 && (p[0].1 - p[1].1).abs() <= 2));
        let mut uniques = places.clone();
        uniques.sort_unstable();
        uniques.dedup();
        // Toutes les places atteignables d'une grille de 9 sur 8, parcourue en diagonale.
        assert_eq!(uniques.len(), 9 * 8 / 2);
        assert_eq!(glisse(0), glisse(PAS_OLED - 1));
        glisse(u64::MAX);
    }

    const ECRAN: Size = Size { width: 1920.0, height: 1200.0 };

    #[test]
    fn chaque_direction_a_son_fil() {
        let c = Point::new(960.0, 600.0);
        for (p, attendu) in [
            ((960.0, 300.0), 0),
            ((1160.0, 400.0), 1),
            ((1300.0, 600.0), 2),
            ((1160.0, 800.0), 3),
            ((960.0, 900.0), 4),
            ((760.0, 800.0), 5),
            ((600.0, 600.0), 6),
            ((760.0, 400.0), 7),
        ] {
            assert_eq!(secteur(c, p.into()), attendu, "{p:?}");
        }
    }

    #[test]
    fn zones_du_bureau_et_de_la_roue() {
        let (u, c) = repere(ECRAN);
        assert!((u - 1.0).abs() < f32::EPSILON);
        assert_eq!(zone_bureau(ECRAN, c), Some(Zone::Centre));
        for i in 0..FILS {
            assert_eq!(zone_bureau(ECRAN, polaire(c, ANNEAU, angle(i))), Some(Zone::Fil(i)));
            assert_eq!(zone_roue(ECRAN, polaire(c, 200.0, angle(i)), None), Some(Zone::Fil(i)));
        }
        // Entre deux icônes du bureau, on ne touche rien.
        assert_eq!(zone_bureau(ECRAN, polaire(c, ANNEAU, FRAC_PI_8)), None);
        assert_eq!(zone_roue(ECRAN, Point::ORIGIN, Some((1, 3))), None);
        let b = polaire(c, BRANCHES, angle_branche(1, 2, 3));
        assert_eq!(zone_roue(ECRAN, b, Some((1, 3))), Some(Zone::Branche(2)));
        assert_eq!(zone_roue(ECRAN, b, None), None);
    }

    #[test]
    fn tout_tient_sur_un_petit_ecran() {
        for (l, h) in [(1366.0, 768.0), (1280.0, 720.0), (1024.0, 768.0), (3840.0, 2160.0), (1080.0, 1920.0)] {
            let (u, c) = repere(Size::new(l, h));
            assert!((ANNEAU + 128.0) * u <= h / 2.0 && (ANNEAU + 128.0) * u <= l / 2.0, "{l}x{h}");
            assert!((c.x - l / 2.0).abs() < 1.0);
        }
    }

    #[test]
    fn insister_parcourt_les_branches() {
        let mut r = Roue::default();
        r.viser(1, 3);
        assert_eq!((r.choix, r.branche), (Some(1), None));
        for attendu in [Some(0), Some(1), Some(2), None] {
            r.viser(1, 3);
            assert_eq!(r.branche, attendu);
        }
        r.viser(1, 3);
        r.viser(4, 0);
        assert_eq!((r.choix, r.branche), (Some(4), None));
        r.viser(4, 0);
        assert_eq!(r.branche, None);
    }

    #[test]
    fn fleches() {
        let mut r = Roue::default();
        r.bouger(Sens::Haut, 0);
        assert_eq!(r.choix, Some(0));
        r.bouger(Sens::Gauche, 0);
        assert_eq!(r.choix, Some(7));
        r.bouger(Sens::Droite, 0);
        r.bouger(Sens::Droite, 3);
        assert_eq!(r.choix, Some(1));
        r.bouger(Sens::Haut, 3);
        assert_eq!(r.branche, Some(1));
        r.bouger(Sens::Droite, 3);
        r.bouger(Sens::Droite, 3);
        assert_eq!(r.branche, Some(2));
        r.bouger(Sens::Bas, 3);
        assert_eq!((r.choix, r.branche), (Some(1), None));
        r.bouger(Sens::Haut, 0);
        assert_eq!(r.branche, None);
    }

    #[test]
    fn lettres_imprimees() {
        let t = Toile { lettres: ['Z', 'E', 'D', 'C', 'X', 'W', 'Q', 'A'], ..Toile::default() };
        assert_eq!(t.fil_de_lettre("z"), Some(0));
        assert_eq!(t.fil_de_lettre("A"), Some(7), "avec Verr. Maj aussi");
        assert_eq!(t.fil_de_lettre("s"), None);
        assert_eq!(t.fil_de_lettre("ze"), None);
        assert_eq!(t.fil_de_lettre(""), None);
    }

    #[test]
    fn invitees_a_leur_place() {
        let places = seda::toile::depart();
        let v = |l: &[&str]| l.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let mut i = <[Option<String>; FILS]>::default();
        // La première prend la place des images, la suivante celle de la musique.
        inviter(&places, &mut i, &v(&["discord", "firefox"]));
        assert_eq!(i[6].as_deref(), Some("discord"));
        inviter(&places, &mut i, &v(&["steam", "firefox", "discord"]));
        assert_eq!((i[6].as_deref(), i[4].as_deref()), (Some("discord"), Some("steam")));
        // Discord fermé : sa place redevient celle des images, Steam ne bouge pas.
        inviter(&places, &mut i, &v(&["steam"]));
        assert_eq!((i[6].as_deref(), i[4].as_deref()), (None, Some("steam")));
        // Une appli posée et ouverte garde son fil, même souple.
        let mut j = <[Option<String>; FILS]>::default();
        inviter(&places, &mut j, &v(&["com.system76.CosmicViewer", "gimp"]));
        assert_eq!((j[6].as_deref(), j[4].as_deref()), (None, Some("gimp")));
        // Plus d'applis que de fils souples : les fixes ne sont pas touchés.
        let mut k = <[Option<String>; FILS]>::default();
        inviter(&places, &mut k, &v(&["a", "b", "c", "d", "e", "f"]));
        assert_eq!(k.iter().flatten().count(), 4);
        assert!([1, 2, 3, 5].iter().all(|x| k[*x].is_none()));
    }

    #[test]
    fn fil_fixe_jamais_pris() {
        let mut places = seda::toile::depart();
        places[6] = seda::toile::Place { appli: Some("discord".into()), souple: false };
        places[4] = seda::toile::Place { appli: None, souple: true };
        let mut i = <[Option<String>; FILS]>::default();
        let v = ["steam".to_string(), "discord".to_string()];
        inviter(&places, &mut i, &v);
        assert_eq!(i[6], None);
        assert_eq!(i[4].as_deref(), Some("steam"), "un fil vide et souple attend les applis ouvertes");
        // Rendu fixe entre-temps, il ne garde pas son invitée.
        places[4].souple = false;
        inviter(&places, &mut i, &v);
        assert_eq!((i[4].as_deref(), i[7].as_deref()), (None, Some("steam")));
    }

    #[test]
    fn heure_lisible() {
        let (h, d) = maintenant();
        assert_eq!(h.len(), 5);
        assert_eq!(d.split(' ').count(), 3);
    }
}
