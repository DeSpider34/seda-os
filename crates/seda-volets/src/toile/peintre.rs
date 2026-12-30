//! Peinture de la toile et de la roue, sans carte graphique et sans à-coup.
//!
//! Le fond (ombre, fils, disque) est peint une fois pour toutes. L'écran est ensuite
//! découpé en petits carreaux. À chaque image, seuls les carreaux touchés par ce qui a
//! changé sont refaits : on y recopie le fond, puis on repose halo, fil, touche et icône.
//! Un halo qui s'allume coûte donc la surface du halo, jamais celle de l'écran.

use super::{glisser, 
    ANNEAU, BRANCHES, CENTRE, DEMI, Dessin, ROUE_DEDANS, ROUE_DEHORS, Teintes, alpha, angle, angle_branche, melange,
    polaire,
};
use cosmic::Renderer;
use cosmic::iced::advanced::Renderer as _;
use cosmic::iced::advanced::graphics::geometry::Renderer as _;
use cosmic::iced::advanced::renderer::Headless as _;
use cosmic::iced::widget::canvas::Frame;
use cosmic::iced::{Color, Font, Pixels, Point, Rectangle, Size};
use cosmic::widget::icon;
use seda::toile::FILS;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use tiny_skia::{
    BlendMode, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Shader,
    Stroke, Transform,
};

/// Côté d'un carreau. Plus petit : moins de surface refaite pour rien. Plus grand : moins
/// de carreaux à poser.
pub const COTE: u32 = 64;
/// Une force plus faible ne se voit pas.
pub const SEUIL: f32 = 0.004;

/// Entre deux valeurs, selon la force.
pub fn entre(a: f32, b: f32, f: f32) -> f32 {
    a + (b - a) * f
}

/// Dessine avec les outils habituels, mais dans une image.
fn hors_ecran(l: u32, h: u32, echelle: f32, dessin: impl FnOnce(&mut Renderer)) -> Option<Pixmap> {
    let taille = tiny_skia::IntSize::from_wh(l, h)?;
    let mut r = Renderer::new(cosmic::font::default(), Pixels(16.0));
    #[allow(clippy::cast_precision_loss)]
    r.reset(Rectangle::with_size(Size::new(l as f32 / echelle, h as f32 / echelle)));
    dessin(&mut r);
    Pixmap::from_vec(r.screenshot(Size::new(l, h), echelle, Color::TRANSPARENT), taille)
}

/// Ce dont dépend le fond. Tant que rien n'y change, il n'est pas repeint, même d'une
/// ouverture de la roue à l'autre.
#[derive(Clone, Debug, PartialEq)]
pub struct Cle {
    pub dessin: Dessin,
    pub largeur: u32,
    pub hauteur: u32,
    pub echelle: f32,
    pub teintes: Teintes,
    pub sombre: bool,
    pub transparent: bool,
    pub lettres: [char; FILS],
    /// Petit écart du centre, pour ne pas marquer un écran OLED. En pixels de bureau.
    pub glisse: (i8, i8),
}

struct Fond {
    cle: Cle,
    image: Pixmap,
}

/// Une icône prête à poser : à sa taille au repos, et à sa taille quand la souris est
/// dessus. Entre les deux, la grande est réduite. L'icône reste donc nette à l'arrêt.
pub struct Icone {
    repos: Pixmap,
    grande: Pixmap,
}

/// `None` : ce dessin a échoué, inutile de recommencer à chaque image.
type Garde<K, V> = HashMap<K, Option<Arc<V>>>;

/// Dessin, tailles et couleur.
type CleIcone = (String, [u32; 2], [u8; 4]);

/// Peintures gardées entre deux ouvertures.
#[derive(Default)]
pub struct Reserve {
    fonds: Mutex<Vec<Arc<Fond>>>,
    icones: Mutex<Garde<CleIcone, Icone>>,
    /// Textes en blanc. La couleur est donnée au moment de les poser.
    textes: Mutex<Garde<(String, u32, bool), Pixmap>>,
}

fn ouvrir<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Une peinture interrompue n'abîme rien : au pire, elle sera refaite.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Reserve {
    fn fond(&self, cle: &Cle) -> Option<Arc<Fond>> {
        if let Some(f) = ouvrir(&self.fonds).iter().find(|f| f.cle == *cle) {
            return Some(Arc::clone(f));
        }
        let fond = Arc::new(Fond::peindre(cle)?);
        let mut fonds = ouvrir(&self.fonds);
        // Le bureau et la roue, sur trois écrans. Un vieux thème n'occupe pas la mémoire.
        fonds.retain(|f| {
            let deplace = f.cle.dessin == cle.dessin && f.cle.glisse != cle.glisse;
            f.cle.teintes == cle.teintes && f.cle != *cle && !deplace
        });
        if fonds.len() >= 6 {
            fonds.remove(0);
        }
        fonds.push(Arc::clone(&fond));
        Some(fond)
    }

    /// `nom` désigne le dessin et le thème d'icônes dont il vient.
    pub fn icone(&self, nom: &str, h: &icon::Handle, tailles: [f32; 2], encre: Color) -> Option<Arc<Icone>> {
        let px = tailles.map(entier);
        let cle = (nom.to_string(), px, encre.into_rgba8());
        if let Some(i) = ouvrir(&self.icones).get(&cle) {
            return i.clone();
        }
        let peindre = |cote: u32| {
            hors_ecran(cote, cote, 1.0, |r| {
                #[allow(clippy::cast_precision_loss)]
                let cadre = Rectangle::with_size(Size::new(cote as f32, cote as f32));
                super::vie::dessiner(r, h, cadre, encre, cadre);
            })
        };
        let icone = peindre(px[0]).zip(peindre(px[1])).map(|(repos, grande)| Arc::new(Icone { repos, grande }));
        let mut icones = ouvrir(&self.icones);
        if icones.len() > 256 {
            icones.clear();
        }
        icones.insert(cle, icone.clone());
        icone
    }

    pub fn texte(&self, texte: &str, corps: f32, gras: bool) -> Option<Arc<Pixmap>> {
        let corps = corps.max(1.0);
        let cle = (texte.to_string(), entier(corps * 8.0), gras);
        if let Some(p) = ouvrir(&self.textes).get(&cle) {
            return p.clone();
        }
        let police = police(gras);
        let large = super::vie::largeur(texte, corps, police);
        let (l, h) = (entier(large.ceil() + 4.0), entier((corps * 1.5).ceil()));
        let p = hors_ecran(l, h, 1.0, |r| {
            #[allow(clippy::cast_precision_loss)]
            let taille = Size::new(l as f32, h as f32);
            let mut f = Frame::new(r, taille);
            let milieu = Point::new(taille.width / 2.0, taille.height / 2.0);
            super::vie::ecrire(&mut f, texte.to_string(), milieu, corps, police, Color::WHITE);
            r.draw_geometry(f.into_geometry());
        })
        .map(Arc::new);
        let mut textes = ouvrir(&self.textes);
        // L'heure change chaque minute : les vieilles ne s'entassent pas.
        if textes.len() > 256 {
            textes.clear();
        }
        textes.insert(cle, p.clone());
        p
    }
}

pub fn police(gras: bool) -> Font {
    if gras { cosmic::font::bold() } else { cosmic::font::default() }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn entier(v: f32) -> u32 {
    v.round().clamp(1.0, 8192.0) as u32
}

impl Fond {
    fn peindre(cle: &Cle) -> Option<Self> {
        #[allow(clippy::cast_precision_loss)]
        let taille = Size::new(cle.largeur as f32 / cle.echelle, cle.hauteur as f32 / cle.echelle);
        let image = hors_ecran(cle.largeur, cle.hauteur, cle.echelle, |r| super::peindre_fond(r, taille, cle))?;
        Some(Self { cle: cle.clone(), image })
    }

    fn recopier(&self, (x, y, l, h): (u32, u32, u32, u32), vers: &mut Pixmap) {
        let large = self.image.width() as usize * 4;
        let octets = l as usize * 4;
        for ligne in 0..h as usize {
            let de = (y as usize + ligne) * large + x as usize * 4;
            let a = ligne * COTE as usize * 4;
            vers.data_mut()[a..a + octets].copy_from_slice(&self.image.data()[de..de + octets]);
        }
    }
}

impl Cle {
    fn colonnes(&self) -> u32 {
        self.largeur.div_ceil(COTE)
    }

    pub fn nombre(&self) -> u32 {
        self.colonnes() * self.hauteur.div_ceil(COTE)
    }

    /// Coin et taille d'un carreau. Ceux du bord sont plus petits.
    pub fn carreau(&self, i: u32) -> (u32, u32, u32, u32) {
        let (x, y) = (i % self.colonnes() * COTE, i / self.colonnes() * COTE);
        (x, y, COTE.min(self.largeur - x), COTE.min(self.hauteur - y))
    }

    /// Pixels réels pour un pixel de maquette, et centre de l'écran.
    pub fn repere(&self) -> (f32, Point) {
        #[allow(clippy::cast_precision_loss)]
        let taille = Size::new(self.largeur as f32 / self.echelle, self.hauteur as f32 / self.echelle);
        let (u, c) = super::repere(taille);
        let c = glisser(c, self.glisse);
        (u * self.echelle, Point::new(c.x * self.echelle, c.y * self.echelle))
    }
}

/// Tout ce qui se voit d'un fil à un instant donné.
#[derive(Clone, Default)]
pub struct Aspect {
    pub force: f32,
    /// Prise de place à l'ouverture de la roue, de 0 à 1.
    pub elan: f32,
    /// `None` : fil libre, marqué d'un plus.
    pub icone: Option<Arc<Icone>>,
    pub libre: bool,
    pub ouverte: bool,
    pub choisi: bool,
    /// Raccourcis de l'appli choisie : dessin clair, et dessin quand il est visé.
    pub branches: Vec<[Option<Arc<Icone>>; 2]>,
    pub branche: Option<usize>,
}

/// Un texte posé sur la peinture, par son coin.
#[derive(Clone)]
pub struct Ecrit {
    pub masque: Arc<Pixmap>,
    pub coin: (i64, i64),
    pub couleur: Color,
}

impl PartialEq for Ecrit {
    fn eq(&self, b: &Self) -> bool {
        Arc::ptr_eq(&self.masque, &b.masque) && self.coin == b.coin && self.couleur == b.couleur
    }
}

impl Ecrit {
    pub fn centre(masque: Arc<Pixmap>, c: Point, couleur: Color) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let coin = |v: f32, cote: u32| (v - cote as f32 / 2.0).round() as i64;
        let coin = (coin(c.x, masque.width()), coin(c.y, masque.height()));
        Self { masque, coin, couleur }
    }

    fn zone(&self) -> Zone {
        #[allow(clippy::cast_precision_loss)]
        let (x, y) = (self.coin.0 as f32, self.coin.1 as f32);
        #[allow(clippy::cast_precision_loss)]
        Zone::Boite(x, y, x + self.masque.width() as f32, y + self.masque.height() as f32)
    }
}

impl PartialEq for Aspect {
    fn eq(&self, b: &Self) -> bool {
        let icone = match (&self.icone, &b.icone) {
            (Some(x), Some(y)) => Arc::ptr_eq(x, y),
            (None, None) => true,
            _ => false,
        };
        // Des valeurs posées telles quelles, jamais le résultat d'un calcul à comparer.
        #[allow(clippy::float_cmp)]
        let meme = self.force == b.force && self.elan == b.elan;
        let raccourcis = self.branches.len() == b.branches.len()
            && self.branches.iter().flatten().zip(b.branches.iter().flatten()).all(|(x, y)| match (x, y) {
                (Some(x), Some(y)) => Arc::ptr_eq(x, y),
                (None, None) => true,
                _ => false,
            });
        icone
            && meme
            && raccourcis
            && (self.libre, self.ouverte, self.choisi, self.branche) == (b.libre, b.ouverte, b.choisi, b.branche)
    }
}

/// Endroit de l'écran qu'un dessin peut toucher.
#[derive(Clone, Copy)]
enum Zone {
    Disque(Point, f32),
    Boite(f32, f32, f32, f32),
}

impl Zone {
    fn carree(c: Point, cote: f32) -> Self {
        let d = cote / 2.0 + 2.0;
        Self::Boite(c.x - d, c.y - d, c.x + d, c.y + d)
    }

    fn segment(a: Point, b: Point, large: f32) -> Self {
        let d = large / 2.0 + 2.0;
        Self::Boite(a.x.min(b.x) - d, a.y.min(b.y) - d, a.x.max(b.x) + d, a.y.max(b.y) + d)
    }

    fn touche(self, (x, y, l, h): (u32, u32, u32, u32)) -> bool {
        #[allow(clippy::cast_precision_loss)]
        let (x0, y0, x1, y1) = (x as f32, y as f32, (x + l) as f32, (y + h) as f32);
        match self {
            Self::Disque(c, r) => {
                let (dx, dy) = (c.x - c.x.clamp(x0, x1), c.y - c.y.clamp(y0, y1));
                dx * dx + dy * dy < r * r
            }
            Self::Boite(a, b, c, d) => a < x1 && c > x0 && b < y1 && d > y0,
        }
    }
}

/// Peintre d'une surface. Garde ce qui est affiché pour ne refaire que la différence.
#[derive(Default)]
pub struct Peintre {
    fond: Option<Arc<Fond>>,
    vus: [Aspect; FILS],
    ecrits: Vec<Ecrit>,
    /// Toute la surface, telle qu'elle doit s'afficher.
    pub image: Option<Pixmap>,
    brouillon: Option<Pixmap>,
}

impl Peintre {
    /// Met la peinture à jour, et rend les numéros des carreaux refaits.
    /// `encre` est la couleur du texte posé sur l'accent.
    pub fn peindre(&mut self, reserve: &Reserve, cle: &Cle, fils: &[Aspect; FILS], ecrits: Vec<Ecrit>, encre: Color) -> Vec<u32> {
        let mut tout = false;
        if self.fond.as_ref().is_none_or(|f| f.cle != *cle) {
            self.fond = reserve.fond(cle);
            self.image = self.fond.as_ref().map(|f| f.image.clone());
            tout = true;
        }
        let (Some(fond), Some(image)) = (self.fond.clone(), &mut self.image) else { return Vec::new() };
        let mut sales = Vec::with_capacity(32);
        for (i, (avant, apres)) in self.vus.iter().zip(fils).enumerate() {
            if tout {
                zones(cle, i, apres, &mut sales);
            } else if avant != apres {
                zones(cle, i, avant, &mut sales);
                zones(cle, i, apres, &mut sales);
            }
        }
        if tout {
            self.ecrits.clear();
        }
        let partis = self.ecrits.iter().filter(|e| !ecrits.contains(e));
        sales.extend(partis.chain(ecrits.iter().filter(|e| !self.ecrits.contains(e))).map(Ecrit::zone));
        self.vus.clone_from(fils);
        self.ecrits = ecrits;
        let brouillon = self.brouillon.get_or_insert_with(|| Pixmap::new(COTE, COTE).expect("taille fixe et non nulle"));
        let mut refaits = Vec::new();
        for i in 0..cle.nombre() {
            let place = cle.carreau(i);
            if sales.iter().any(|z| z.touche(place)) {
                fond.recopier(place, brouillon);
                let mut c = Carreau { cle, reserve, place, vers: brouillon.as_mut(), encre };
                c.remplir(fils);
                for e in &self.ecrits {
                    c.masque(&e.masque, e.coin, e.couleur);
                }
                deposer(brouillon, place, image);
                refaits.push(i);
            }
        }
        if tout { (0..cle.nombre()).collect() } else { refaits }
    }

    /// Copie un carreau dans la mémoire partagée avec le bureau, qui veut le bleu d'abord.
    pub fn livrer(&self, cle: &Cle, carreau: u32, vers: &mut [u8]) {
        let Some(image) = &self.image else { return };
        let (x, y, l, h) = cle.carreau(carreau);
        let large = image.width() as usize * 4;
        for ligne in y as usize..(y + h) as usize {
            let de = ligne * large + x as usize * 4;
            let bout = de + l as usize * 4;
            let (Some(source), Some(but)) = (image.data().get(de..bout), vers.get_mut(de..bout)) else { return };
            for (a, b) in but.as_chunks_mut::<4>().0.iter_mut().zip(source.as_chunks::<4>().0) {
                *a = [b[2], b[1], b[0], b[3]];
            }
        }
    }
}

fn deposer(brouillon: &Pixmap, (x, y, l, h): (u32, u32, u32, u32), image: &mut Pixmap) {
    let large = image.width() as usize * 4;
    let octets = l as usize * 4;
    for ligne in 0..h as usize {
        let a = (y as usize + ligne) * large + x as usize * 4;
        let de = ligne * COTE as usize * 4;
        image.data_mut()[a..a + octets].copy_from_slice(&brouillon.data()[de..de + octets]);
    }
}

/// Mesures d'un fil du bureau, en pixels réels.
struct Bureau {
    icone: Point,
    cote: f32,
    halo: f32,
    fil: (Point, Point),
    touche: Point,
    cote_touche: f32,
    point: Point,
}

impl Bureau {
    fn de(cle: &Cle, i: usize, force: f32) -> Self {
        let (u, c) = cle.repere();
        let p = polaire(c, ANNEAU * u, angle(i));
        Self {
            icone: p,
            cote: entre(104.0, 132.0, force) * u,
            halo: entre(120.0, 200.0, force) * u,
            fil: (
                polaire(c, (CENTRE + 2.0) * u, angle(i)),
                polaire(c, (ANNEAU - entre(58.0, 68.0, force)) * u, angle(i)),
            ),
            touche: polaire(c, (ANNEAU + entre(90.0, 108.0, force)) * u, angle(i)),
            cote_touche: entre(34.0, 40.0, force) * u,
            point: Point::new(p.x, p.y + entre(66.0, 82.0, force) * u),
        }
    }
}

fn icone_de_roue(cle: &Cle, i: usize, a: &Aspect) -> (Point, f32) {
    let (u, c) = cle.repere();
    let rayon = entre(206.0, 223.0, a.force) * u * entre(0.82, 1.0, a.elan);
    (polaire(c, rayon, angle(i)), entre(76.0, 86.0, a.force) * u)
}

fn branche(cle: &Cle, i: usize, a: &Aspect, j: usize) -> (Point, Point) {
    let (u, c) = cle.repere();
    let but = angle_branche(i, j, a.branches.len());
    let depart = angle(i) + (but - angle(i)) * 0.42;
    let bout = entre(ROUE_DEHORS + 40.0, BRANCHES - 34.0, a.force);
    (polaire(c, (ROUE_DEHORS + 16.0) * u, depart), polaire(c, bout * u, but))
}

/// Celle des deux couleurs qui se lit le mieux sur ce fond. Passer doucement de l'une
/// à l'autre ferait disparaître la lettre à mi-chemin.
fn lisible(fond: Color, a: Color, b: Color) -> Color {
    if contraste(fond, a) >= contraste(fond, b) { a } else { b }
}

/// Contraste entre deux couleurs, de 1 à 21 (formule du WCAG).
fn contraste(a: Color, b: Color) -> f32 {
    let [a, b] = [a, b].map(|c| c.relative_luminance() + 0.05);
    a.max(b) / a.min(b)
}

/// Bouton d'un raccourci qui n'est pas visé, et son dessin.
pub const PASTILLE_CLAIRE: Color = Color::from_rgb8(236, 228, 255);
pub const PASTILLE_ENCRE: Color = Color::from_rgb8(59, 37, 133);
/// Côté du bouton d'un raccourci, sur la maquette.
pub const PASTILLE: f32 = 72.0;

fn raccourci(cle: &Cle, i: usize, a: &Aspect, j: usize) -> Point {
    let (u, c) = cle.repere();
    polaire(c, BRANCHES * u, angle_branche(i, j, a.branches.len()))
}

fn zones(cle: &Cle, i: usize, a: &Aspect, vers: &mut Vec<Zone>) {
    let (u, c) = cle.repere();
    match cle.dessin {
        Dessin::Bureau => {
            let b = Bureau::de(cle, i, a.force);
            vers.push(Zone::carree(b.icone, b.cote));
            vers.push(Zone::carree(b.touche, b.cote_touche));
            if a.ouverte {
                vers.push(Zone::carree(b.point, 12.0 * u.max(1.0)));
            }
            if a.force > SEUIL {
                vers.push(Zone::Disque(b.icone, b.halo));
                vers.push(Zone::segment(b.fil.0, b.fil.1, 18.0 * u));
            }
        }
        Dessin::Roue => {
            let (p, cote) = icone_de_roue(cle, i, a);
            vers.push(Zone::carree(p, cote));
            if a.ouverte {
                vers.push(Zone::carree(polaire(c, (ROUE_DEDANS + 13.0) * u, angle(i)), 12.0 * u.max(1.0)));
            }
            if a.force > SEUIL {
                // Assez grand pour les quatre coins de la part.
                let r = (ROUE_DEHORS + 14.0 - ROUE_DEDANS) / 2.0 * u;
                vers.push(Zone::Disque(polaire(c, ROUE_DEDANS * u + r, angle(i)), r * 1.6));
                if a.choisi {
                    vers.extend((0..a.branches.len()).flat_map(|j| {
                        let (de, vers) = branche(cle, i, a, j);
                        [Zone::segment(de, vers, 4.5 * u), Zone::carree(raccourci(cle, i, a, j), PASTILLE * u)]
                    }));
                }
            }
        }
    }
}

/// Un carreau en cours de peinture.
struct Carreau<'a> {
    cle: &'a Cle,
    reserve: &'a Reserve,
    place: (u32, u32, u32, u32),
    vers: PixmapMut<'a>,
    encre: Color,
}

fn peinture(c: Color) -> Paint<'static> {
    let k = |v: f32| v.clamp(0.0, 1.0);
    let c = tiny_skia::Color::from_rgba(k(c.r), k(c.g), k(c.b), k(c.a)).unwrap_or(tiny_skia::Color::TRANSPARENT);
    Paint { shader: Shader::SolidColor(c), anti_alias: true, blend_mode: BlendMode::SourceOver, force_hq_pipeline: false }
}

fn carre(c: Point, cote: f32) -> Option<Path> {
    let (r, k) = (cote * 0.3, cote * 0.3 * 0.552_284_8);
    let (x0, y0, x1, y1) = (c.x - cote / 2.0, c.y - cote / 2.0, c.x + cote / 2.0, c.y + cote / 2.0);
    let mut p = PathBuilder::new();
    p.move_to(x0 + r, y0);
    p.line_to(x1 - r, y0);
    p.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    p.line_to(x1, y1 - r);
    p.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    p.line_to(x0 + r, y1);
    p.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    p.line_to(x0, y0 + r);
    p.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    p.close();
    p.finish()
}

fn segment((a, b): (Point, Point)) -> Option<Path> {
    let mut p = PathBuilder::new();
    p.move_to(a.x, a.y);
    p.line_to(b.x, b.y);
    p.finish()
}

/// Même forme que `super::part`, en pixels réels.
fn part(c: Point, dedans: f32, dehors: f32, milieu: f32) -> Option<Path> {
    let arc = |p: &mut PathBuilder, r: f32, de: f32, a: f32| {
        let k = r * 4.0 / 3.0 * ((a - de) / 4.0).tan();
        let appui = |angle: f32, k: f32| {
            let q = polaire(c, r, angle);
            Point::new(q.x - k * angle.sin(), q.y + k * angle.cos())
        };
        let (m, n, q) = (appui(de, k), appui(a, -k), polaire(c, r, a));
        p.cubic_to(m.x, m.y, n.x, n.y, q.x, q.y);
    };
    let (de, a) = (milieu - DEMI, milieu + DEMI);
    let mut p = PathBuilder::new();
    let (m, n, q) = (polaire(c, dedans, de), polaire(c, dehors, de), polaire(c, dedans, a));
    p.move_to(m.x, m.y);
    p.line_to(n.x, n.y);
    arc(&mut p, dehors, de, a);
    p.line_to(q.x, q.y);
    arc(&mut p, dedans, a, de);
    p.close();
    p.finish()
}

impl Carreau<'_> {
    fn transformation(&self) -> Transform {
        #[allow(clippy::cast_precision_loss)]
        Transform::from_translate(-(self.place.0 as f32), -(self.place.1 as f32))
    }

    fn remplir(&mut self, fils: &[Aspect; FILS]) {
        match self.cle.dessin {
            Dessin::Bureau => {
                // Tous les halos d'abord : celui d'un fil ne passe pas sur l'icône du voisin.
                for (i, a) in fils.iter().enumerate().filter(|(_, a)| a.force > SEUIL) {
                    let b = Bureau::de(self.cle, i, a.force);
                    self.halo(b.icone, b.halo, a.force);
                }
                for (i, a) in fils.iter().enumerate() {
                    self.fil_du_bureau(i, a);
                }
            }
            Dessin::Roue => {
                for (i, a) in fils.iter().enumerate() {
                    self.part_de_roue(i, a);
                }
            }
        }
    }

    fn remplit(&mut self, p: Option<Path>, c: Color) {
        if let Some(p) = p {
            self.vers.fill_path(&p, &peinture(c), FillRule::Winding, self.transformation(), None);
        }
    }

    fn trace(&mut self, p: Option<Path>, c: Color, largeur: f32, bout: LineCap) {
        let trait_ = Stroke { width: largeur, line_cap: bout, line_join: LineJoin::Round, ..Stroke::default() };
        if let Some(p) = p {
            self.vers.stroke_path(&p, &peinture(c), &trait_, self.transformation(), None);
        }
    }

    /// Fondu doux jusqu'au bord. Une trame invisible évite les anneaux que laisseraient
    /// les 256 niveaux d'un écran sur un dégradé aussi large.
    fn halo(&mut self, c: Point, r: f32, force: f32) {
        const TRAME: [[u16; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        const PAS: usize = 1024;
        const LARGE: usize = COTE as usize;
        if !Zone::Disque(c, r).touche(self.place) {
            return;
        }
        // L'opacité selon le carré de la distance : pas de racine à calculer par pixel.
        // Une case de plus que le bord, à zéro, pour tout ce qui est au-delà.
        let mut table = [0u16; PAS + 1];
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for (i, t) in table.iter_mut().enumerate().take(PAS) {
            let d = (i as f32 / PAS as f32).sqrt();
            *t = (0.8 * (1.0 - d).powi(2) * (1.0 + 2.0 * d) * force * 65280.0) as u16;
        }
        let [cr, cg, cb, _] = self.cle.teintes.accent.into_rgba8().map(u16::from);
        let mut couleur = [0u16; LARGE * 4];
        for px in couleur.as_chunks_mut::<4>().0 {
            *px = [cr, cg, cb, 255];
        }
        let (x, y, _, h) = self.place;
        #[allow(clippy::cast_precision_loss)]
        let (k, x0, y0) = (PAS as f32 / (r * r), x as f32 + 0.5 - c.x, y as f32 + 0.5 - c.y);
        #[allow(clippy::cast_precision_loss)]
        let dx2: [f32; LARGE] = std::array::from_fn(|i| (x0 + i as f32) * (x0 + i as f32));
        for (j, ligne) in self.vers.data_mut().as_chunks_mut::<{ LARGE * 4 }>().0.iter_mut().take(h as usize).enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let dy2 = (y0 + j as f32) * (y0 + j as f32);
            let trame = &TRAME[j % 4];
            // Une opacité par octet, sur huit bits : le mélange se fait ensuite par blocs.
            let mut voile = [0u16; LARGE * 4];
            for (i, v) in voile.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let rang = (((dx2[i] + dy2) * k) as usize).min(PAS);
                v.fill((table[rang] + trame[i % 4] * 16) >> 8);
            }
            for ((v, c), a) in ligne.iter_mut().zip(&couleur).zip(&voile) {
                let somme = c * a + u16::from(*v) * (255 - a) + 128;
                #[allow(clippy::cast_possible_truncation)]
                let mele = ((somme + (somme >> 8)) >> 8) as u8;
                *v = mele;
            }
        }
    }

    fn icone(&mut self, i: &Icone, c: Point, cote: f32, force: Option<f32>) {
        if !Zone::carree(c, cote).touche(self.place) {
            return;
        }
        let poser = |p: &Pixmap, vers: &mut PixmapMut<'_>, (x, y): (f32, f32), k: f32| {
            let qualite = if k < 1.0 { FilterQuality::Bilinear } else { FilterQuality::Nearest };
            let peinture = PixmapPaint { quality: qualite, ..PixmapPaint::default() };
            vers.draw_pixmap(0, 0, p.as_ref(), &peinture, Transform::from_row(k, 0.0, 0.0, k, x, y), None);
        };
        #[allow(clippy::cast_precision_loss)]
        let (x, y) = (c.x - self.place.0 as f32, c.y - self.place.1 as f32);
        // À l'arrêt, pixel pour pixel. En mouvement, à la position exacte : rien ne saute.
        let arrete = force.and_then(|force| {
            [(0.0, &i.repos), (1.0, &i.grande)].into_iter().find(|(f, _)| (f - force).abs() < 0.001)
        });
        #[allow(clippy::cast_precision_loss)]
        if let Some((_, p)) = arrete {
            let demi = p.width() as f32 / 2.0;
            poser(p, &mut self.vers, ((x - demi).round(), (y - demi).round()), 1.0);
        } else {
            poser(&i.grande, &mut self.vers, (x - cote / 2.0, y - cote / 2.0), cote / i.grande.width() as f32);
        }
    }

    fn lettre(&mut self, l: char, c: Point, corps: f32, couleur: Color) {
        if let Some(p) = self.reserve.texte(l.encode_utf8(&mut [0; 4]), corps, true) {
            let e = Ecrit::centre(p, c, couleur);
            self.masque(&e.masque, e.coin, couleur);
        }
    }

    /// Pose un texte, dans la couleur voulue.
    fn masque(&mut self, p: &Pixmap, (x0, y0): (i64, i64), couleur: Color) {
        let (l, h) = (i64::from(self.place.2), i64::from(self.place.3));
        let (x0, y0) = (x0 - i64::from(self.place.0), y0 - i64::from(self.place.1));
        if x0 >= l || y0 >= h || x0 + i64::from(p.width()) <= 0 || y0 + i64::from(p.height()) <= 0 {
            return;
        }
        let [r, g, b, _] = couleur.into_rgba8().map(u32::from);
        let large = self.vers.width() as usize;
        let voile = couleur.a;
        for (y, ligne) in (y0..).zip(p.pixels().chunks_exact(p.width() as usize)) {
            if !(0..h).contains(&y) {
                continue;
            }
            for (x, px) in (x0..).zip(ligne) {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let a = (f32::from(px.alpha()) * voile) as u32;
                if a == 0 || !(0..l).contains(&x) {
                    continue;
                }
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let ou = (y as usize * large + x as usize) * 4;
                for (v, c) in self.vers.data_mut()[ou..ou + 4].iter_mut().zip([r, g, b, 255]) {
                    #[allow(clippy::cast_possible_truncation)]
                    let mele = ((c * a + u32::from(*v) * (255 - a) + 127) / 255) as u8;
                    *v = mele;
                }
            }
        }
    }

    fn pastille(&mut self, p: Point, dessins: &[Option<Arc<Icone>>; 2], vise: bool, force: f32) {
        let cote = PASTILLE * self.cle.repere().0;
        if !Zone::carree(p, cote).touche(self.place) {
            return;
        }
        let fond = if vise { self.cle.teintes.accent } else { PASTILLE_CLAIRE };
        self.remplit(carre(p, cote), alpha(fond, force));
        if let Some(i) = &dessins[usize::from(vise)] {
            self.icone(i, p, cote * 0.5, Some(0.0));
        }
    }

    fn point(&mut self, p: Point) {
        let (u, _) = self.cle.repere();
        let r = (4.5 * u).max(2.5 * self.cle.echelle);
        if Zone::carree(p, 2.0 * r).touche(self.place) {
            self.remplit(PathBuilder::from_circle(p.x, p.y, r), self.cle.teintes.nuit_inverse());
        }
    }

    fn fil_du_bureau(&mut self, i: usize, a: &Aspect) {
        let (u, _) = self.cle.repere();
        let t = self.cle.teintes;
        let b = Bureau::de(self.cle, i, a.force);
        if a.force > SEUIL && Zone::segment(b.fil.0, b.fil.1, 18.0 * u).touche(self.place) {
            for (largeur, k) in [(18.0, 0.12), (12.0, 0.2), (8.0, 0.35)] {
                self.trace(segment(b.fil), alpha(t.accent, k * a.force), largeur * u, LineCap::Butt);
            }
            let clair = melange(t.soie, t.nuit_inverse(), 0.4);
            self.trace(segment(b.fil), alpha(clair, a.force), entre(2.0, 4.0, a.force) * u, LineCap::Round);
        }
        if a.libre && Zone::carree(b.icone, b.cote).touche(self.place) {
            let vide = carre(b.icone, entre(104.0, 116.0, a.force) * u);
            self.remplit(vide.clone(), alpha(t.fond, 0.6));
            self.trace(vide, alpha(t.soie, entre(0.4, 0.9, a.force)), 1.6 * u, LineCap::Round);
        }
        if let Some(icone) = &a.icone {
            self.icone(icone, b.icone, if a.libre { b.cote * 0.4 } else { b.cote }, Some(a.force));
        }
        if a.ouverte {
            self.point(b.point);
        }
        if Zone::carree(b.touche, b.cote_touche).touche(self.place) {
            let k = ((a.force - 0.7) / 0.3).clamp(0.0, 1.0);
            let forme = carre(b.touche, b.cote_touche);
            let fond = melange(t.fond, t.accent, k);
            self.remplit(forme.clone(), alpha(fond, entre(0.8, 1.0, k)));
            self.trace(forme, alpha(t.soie, 0.4), b.cote_touche / 28.0, LineCap::Round);
            self.lettre(self.cle.lettres[i], b.touche, (b.cote_touche * 0.54).round(), lisible(fond, t.texte, self.encre));
        }
    }

    fn part_de_roue(&mut self, i: usize, a: &Aspect) {
        let (u, c) = self.cle.repere();
        let t = self.cle.teintes;
        if a.force > SEUIL {
            let p = part(c, ROUE_DEDANS * u, (ROUE_DEHORS + 14.0 * a.force) * u, angle(i));
            self.remplit(p.clone(), alpha(t.accent, a.force));
            self.trace(p, alpha(t.soie, 0.8 * a.force), 1.6 * u, LineCap::Round);
            if a.choisi {
                for j in 0..a.branches.len() {
                    let (largeur, k) = if a.branche == Some(j) { (4.5, 1.0) } else { (3.0, 0.75) };
                    let l = branche(self.cle, i, a, j);
                    if Zone::segment(l.0, l.1, largeur * u).touche(self.place) {
                        self.trace(segment(l), alpha(t.soie, k * a.force), largeur * u, LineCap::Round);
                    }
                    self.pastille(raccourci(self.cle, i, a, j), &a.branches[j], a.branche == Some(j), a.force);
                }
            }
        }
        if a.ouverte {
            self.point(polaire(c, (ROUE_DEDANS + 13.0) * u, angle(i)));
        }
        if let Some(icone) = &a.icone {
            let (p, cote) = icone_de_roue(self.cle, i, a);
            // Pendant l'ouverture, l'icône glisse : on la pose à la position exacte.
            let force = (a.elan >= 1.0).then_some(a.force);
            self.icone(icone, p, if a.libre { cote * 0.4 } else { cote }, force);
        }
    }
}

impl Bureau {
    /// Côtés de l'icône au repos et sous la souris.
    fn cotes(cle: &Cle) -> [f32; 2] {
        [0.0, 1.0].map(|f| Self::de(cle, 0, f).cote)
    }
}

/// Côtés d'une icône, au repos puis choisie.
pub fn cotes(cle: &Cle, libre: bool) -> [f32; 2] {
    let c = match cle.dessin {
        Dessin::Bureau => Bureau::cotes(cle),
        Dessin::Roue => [0.0, 1.0].map(|force| icone_de_roue(cle, 0, &Aspect { force, elan: 1.0, ..Aspect::default() }).1),
    };
    if libre { c.map(|v| v * 0.4) } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_lettre_reste_lisible_pendant_tout_le_passage() {
        let (sombre, clair) = (Color::from_rgb8(0x14, 0x11, 0x1C), Color::from_rgb8(0xF3, 0xF0, 0xFA));
        let accent = Color::from_rgb8(0xA7, 0x8B, 0xFA);
        for (fond, texte, encre) in [(sombre, clair, sombre), (clair, sombre, sombre)] {
            for i in 0..=20 {
                let f = melange(fond, accent, i as f32 / 20.0);
                assert!(contraste(f, lisible(f, texte, encre)) > 3.8, "illisible à l'étape {i}");
            }
        }
    }
}
