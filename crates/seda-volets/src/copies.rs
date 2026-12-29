//! Historique du presse-papiers (Super + V).
//!
//! Tout reste en mémoire et disparaît à la fermeture de la session : rien n'est écrit
//! sur le disque. Ce qu'un gestionnaire de mots de passe copie n'est jamais retenu.

use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::widget::scrollable;
use cosmic::iced::{Alignment, ContentFit, Length};
use cosmic::widget::{self, image::Handle};
use cosmic::{Element, theme};
use std::fmt;
use std::io::Cursor;
use std::sync::{Arc, LazyLock};

use crate::lanceur::Sens;
use crate::style::{self, traces};

pub const LARGEUR: u32 = 480;
pub const HAUTEUR: u32 = 600;
const HAUT_LIGNE: f32 = 88.0;
const ECART: f32 = 6.0;
const HAUT_TITRE: f32 = 68.0;
const HAUT_PIED: f32 = 44.0;
pub static LISTE: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("copies"));

/// Nombre de copies gardées, sans compter les épinglées.
const NOMBRE: usize = 40;
/// Place totale en mémoire. Les plus vieilles partent d'abord.
const PLACE: usize = 64 << 20;
/// Taille d'une copie. Au-delà, elle se colle normalement mais n'est pas retenue.
pub const TAILLE: usize = 16 << 20;

pub const TEXTE: &str = "text/plain;charset=utf-8";
const FICHIERS: &str = "x-special/gnome-copied-files";
/// Formats retenus, le plus parlant d'abord. Le reste ne sert qu'à l'appli d'origine.
pub const FORMATS: [&str; 6] = [TEXTE, "image/png", "image/jpeg", FICHIERS, "text/uri-list", "text/html"];

/// Gestionnaires de mots de passe. Beaucoup marquent leurs copies comme secrètes, mais
/// pas tous : ce que l'on copie depuis leur fenêtre n'est pas retenu.
const COFFRES: [&str; 10] = [
    "keepass", "bitwarden", "1password", "protonpass", "proton-pass", "proton pass", "proton.pass", "secrets", "seahorse", "enpass",
];
/// Terminaux : Ctrl + V y a un autre sens, il faut ajouter Maj.
const TERMINAUX: [&str; 10] = [
    "cosmicterm", "kitty", "alacritty", "wezterm", "foot", "gnome.terminal", "ptyxis", "konsole", "ghostty", "tilix",
];

fn contient(liste: &[&str], appli: &str) -> bool {
    let appli = appli.to_lowercase();
    liste.iter().any(|x| appli.contains(x))
}

pub fn est_un_coffre(appli: &str) -> bool {
    contient(&COFFRES, appli)
}

pub fn est_un_terminal(appli: &str) -> bool {
    contient(&TERMINAUX, appli)
}

/// Ce qui a été copié, dans un ou plusieurs formats, rangés comme `FORMATS`.
#[derive(Eq, PartialEq)]
pub struct Contenu {
    formats: Vec<(&'static str, Vec<u8>)>,
}

/// Une copie peut être privée : son contenu ne doit jamais finir dans un journal.
impl fmt::Debug for Contenu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Contenu({} octets)", self.taille())
    }
}

impl Contenu {
    pub fn nouveau(recus: Vec<(&'static str, Vec<u8>)>) -> Option<Self> {
        let mut formats: Vec<(&'static str, Vec<u8>)> = Vec::new();
        for f in FORMATS {
            let Some((_, octets)) = recus.iter().find(|(n, o)| *n == f && !o.is_empty()) else { continue };
            let mut octets = octets.clone();
            // Coller deux fois un fichier coupé échouerait : dans l'historique, il est copié.
            if f == FICHIERS && octets.starts_with(b"cut\n") {
                octets.splice(..3, *b"copy");
            }
            formats.push((f, octets));
        }
        let c = Self { formats };
        let vide = c.texte().is_some_and(|t| t.trim().is_empty());
        (!c.formats.is_empty() && !vide && c.taille() <= TAILLE).then_some(c)
    }

    pub fn formats(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.formats.iter().map(|(n, _)| *n)
    }

    pub fn octets(&self, format: &str) -> Option<&[u8]> {
        self.formats.iter().find(|(n, _)| *n == format).map(|(_, o)| o.as_slice())
    }

    fn texte(&self) -> Option<&str> {
        str::from_utf8(self.octets(TEXTE)?).ok()
    }

    fn taille(&self) -> usize {
        self.formats.iter().map(|(_, o)| o.len()).sum()
    }

    /// Deux copies du même texte n'en font qu'une, même si la mise en forme diffère.
    fn meme(&self, autre: &Self) -> bool {
        self.formats.first() == autre.formats.first()
    }
}

/// Ce que l'on montre d'une copie.
#[derive(Clone, Debug)]
pub enum Apercu {
    Texte(String),
    Fichiers(String),
    Image { vignette: Handle, taille: String },
}

/// Les premières lignes qui ont du contenu, sans les caractères invisibles qui
/// pourraient faire lire autre chose que ce qui sera collé.
fn resumer(texte: &str) -> String {
    let mut lignes = Vec::new();
    for l in texte.lines().take(200) {
        let l: String = l
            .trim()
            .chars()
            .map(|c| if c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
            .take(240)
            .collect();
        if !l.is_empty() {
            lignes.push(l);
        }
        if lignes.len() == 3 {
            break;
        }
    }
    lignes.join("\n")
}

fn decoder(nom: &str) -> String {
    let mut octets = Vec::with_capacity(nom.len());
    let b = nom.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hexa = |j: usize| b.get(j).and_then(|c| char::from(*c).to_digit(16));
        if let (b'%', Some(h), Some(l)) = (b[i], hexa(i + 1), hexa(i + 2)) {
            octets.push(u8::try_from(h * 16 + l).unwrap_or(b'?'));
            i += 3;
        } else {
            octets.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&octets).into_owned()
}

/// Noms des fichiers copiés depuis l'explorateur.
fn fichiers(liste: &[u8]) -> Option<String> {
    let noms: Vec<String> = str::from_utf8(liste)
        .ok()?
        .lines()
        .filter_map(|l| l.trim().strip_prefix("file://"))
        .filter_map(|l| l.trim_end_matches('/').rsplit('/').next().map(decoder))
        .collect();
    let premier = resumer(noms.first()?);
    Some(match noms.len() {
        1 => premier,
        2 => format!("{premier}\net un autre"),
        n => format!("{premier}\net {} autres", n - 1),
    })
}

impl Apercu {
    /// Travail lent pour une grande image : à faire hors de l'affichage.
    pub fn nouveau(c: &Contenu) -> Option<Self> {
        if let Some(f) = c.octets(FICHIERS).or_else(|| c.octets("text/uri-list")).and_then(fichiers) {
            return Some(Self::Fichiers(f));
        }
        if let Some(t) = c.texte() {
            return Some(Self::Texte(resumer(t))).filter(|a| !matches!(a, Self::Texte(t) if t.is_empty()));
        }
        let octets = c.octets("image/png").or_else(|| c.octets("image/jpeg"))?;
        let mut lecteur = image::ImageReader::new(Cursor::new(octets)).with_guessed_format().ok()?;
        // Une image piégée peut annoncer une taille énorme pour remplir la mémoire.
        let mut limites = image::Limits::default();
        limites.max_image_width = Some(16_384);
        limites.max_image_height = Some(16_384);
        limites.max_alloc = Some(256 << 20);
        lecteur.limits(limites);
        let grande = lecteur.decode().ok()?;
        let taille = format!("Image, {} × {}", grande.width(), grande.height());
        let petite = grande.thumbnail(360, 144).into_rgba8();
        let (l, h) = petite.dimensions();
        Some(Self::Image { vignette: Handle::from_rgba(l, h, petite.into_raw()), taille })
    }
}

/// Une copie reçue, prête à être montrée.
#[derive(Clone, Debug)]
pub struct Copie {
    pub contenu: Arc<Contenu>,
    pub apercu: Apercu,
}

struct Entree {
    copie: Copie,
    epinglee: bool,
}

#[derive(Default)]
pub struct Copies {
    entrees: Vec<Entree>,
    choix: usize,
}

#[derive(Clone, Copy, Debug)]
pub enum Message {
    Coller(usize),
    Epingler(usize),
    Oublier(usize),
    Vider,
}

/// Ce que le bureau doit faire ensuite.
#[derive(Debug)]
pub enum Suite {
    Rien,
    Coller(Arc<Contenu>),
    /// Le presse-papiers lui-même doit être vidé.
    Vider,
}

impl Copies {
    pub fn ajouter(&mut self, copie: Copie) {
        let avant = self.entrees.iter().position(|e| e.copie.contenu.meme(&copie.contenu));
        let epinglee = avant.is_some_and(|i| self.entrees.remove(i).epinglee);
        self.entrees.insert(0, Entree { copie, epinglee });
        while self.entrees.iter().filter(|e| !e.epinglee).count() > NOMBRE
            || self.entrees.iter().map(|e| e.copie.contenu.taille()).sum::<usize>() > PLACE
        {
            // La copie toute neuve reste toujours.
            let Some(i) = self.entrees.iter().rposition(|e| !e.epinglee).filter(|i| *i > 0) else { break };
            self.entrees.remove(i);
        }
        self.choix = self.choix.min(self.entrees.len() - 1);
    }

    pub fn ouvrir(&mut self) {
        self.choix = 0;
    }

    pub fn choix(&self) -> usize {
        self.choix
    }

    pub fn bouger(&mut self, sens: Sens) {
        match sens {
            Sens::Bas if self.choix + 1 < self.entrees.len() => self.choix += 1,
            Sens::Haut => self.choix = self.choix.saturating_sub(1),
            _ => {}
        }
    }

    pub fn recevoir(&mut self, message: Message) -> Suite {
        match message {
            Message::Coller(i) => match self.entrees.get(i) {
                Some(e) => {
                    let copie = e.copie.clone();
                    let contenu = Arc::clone(&copie.contenu);
                    self.ajouter(copie);
                    Suite::Coller(contenu)
                }
                None => Suite::Rien,
            },
            Message::Epingler(i) => {
                if let Some(e) = self.entrees.get_mut(i) {
                    e.epinglee = !e.epinglee;
                }
                Suite::Rien
            }
            Message::Oublier(i) => {
                if i >= self.entrees.len() {
                    return Suite::Rien;
                }
                self.entrees.remove(i);
                self.choix = self.choix.min(self.entrees.len().saturating_sub(1));
                // La première est ce que Ctrl + V collerait : l'oublier, c'est aussi ça.
                if i == 0 { Suite::Vider } else { Suite::Rien }
            }
            Message::Vider => {
                self.entrees.retain(|e| e.epinglee);
                self.choix = 0;
                Suite::Vider
            }
        }
    }

    /// Position de défilement qui montre la ligne choisie.
    pub fn defilement(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let (y, visible) = (self.choix as f32 * (HAUT_LIGNE + ECART), HAUTEUR as f32 - HAUT_TITRE - HAUT_PIED);
        (y - (visible - HAUT_LIGNE) / 2.0).max(0.0)
    }

    fn bouton<'a>(trace: &str, aide: &'static str, actif: bool, message: Message) -> Element<'a, Message> {
        let mut dessin = widget::icon(style::dessin(trace)).size(18);
        if actif {
            dessin = dessin.class(theme::Svg::Custom(std::rc::Rc::new(|t| cosmic::iced::widget::svg::Style {
                color: Some(style::accent(t)),
            })));
        }
        widget::button::custom(widget::container(dessin).center(Length::Fill))
            .class(style::discret(false))
            .name(aide)
            .padding(0)
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(36.0))
            .on_press(message)
            .into()
    }

    fn ligne<'a>(&self, i: usize, e: &'a Entree) -> Element<'a, Message> {
        let texte = |t: &'a str, lignes| {
            widget::text::body(t)
                .width(Length::Fill)
                .wrapping(Wrapping::WordOrGlyph)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(lignes)))
        };
        let contenu: Element<'a, Message> = match &e.copie.apercu {
            Apercu::Texte(t) => texte(t, 3).into(),
            Apercu::Fichiers(t) => widget::row::with_capacity(2)
                .push(widget::icon(style::dessin(traces::DOCUMENT)).size(28))
                .push(texte(t, 2))
                .spacing(14)
                .align_y(Alignment::Center)
                .into(),
            Apercu::Image { vignette, taille } => widget::row::with_capacity(2)
                .push(
                    widget::image(vignette.clone())
                        .content_fit(ContentFit::Contain)
                        .border_radius([10.0; 4])
                        .height(Length::Fixed(68.0)),
                )
                .push(texte(taille, 2).class(style::DOUX))
                .spacing(14)
                .align_y(Alignment::Center)
                .into(),
        };
        let coller = widget::button::custom(widget::container(contenu).center_y(Length::Fill))
            .class(style::ligne(self.choix == i, 18.0))
            .padding([8, 16])
            .width(Length::Fill)
            .height(Length::Fixed(HAUT_LIGNE))
            .on_press(Message::Coller(i));
        let aide = if e.epinglee { "Ne plus épingler" } else { "Épingler" };
        let boutons = widget::column::with_capacity(2)
            .push(Self::bouton(traces::EPINGLE, aide, e.epinglee, Message::Epingler(i)))
            .push(Self::bouton(traces::CORBEILLE, "Oublier", false, Message::Oublier(i)))
            .spacing(2);
        widget::row::with_capacity(2).push(coller).push(boutons).spacing(6).align_y(Alignment::Center).into()
    }

    pub fn vue(&self) -> Element<'_, Message> {
        let mut haut = widget::row::with_capacity(3)
            .push(widget::icon(style::dessin(traces::PRESSE)).size(24).class(theme::Svg::Custom(std::rc::Rc::new(
                |t| cosmic::iced::widget::svg::Style { color: Some(style::accent(t)) },
            ))))
            .push(widget::text("Presse-papiers").size(20).font(cosmic::font::semibold()).width(Length::Fill))
            .spacing(14)
            .align_y(Alignment::Center)
            .height(Length::Fixed(HAUT_TITRE))
            .padding([0, 18, 0, 26]);
        let corps: Element<'_, Message> = if self.entrees.is_empty() {
            widget::container(
                widget::column::with_capacity(2)
                    .push(widget::text("Rien pour l'instant").size(18).font(cosmic::font::semibold()))
                    .push(widget::text::body("Ce que tu copies apparaîtra ici.").class(style::DOUX))
                    .spacing(6)
                    .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .into()
        } else {
            haut = haut.push(
                widget::button::custom(widget::text::body("Tout effacer"))
                    .class(style::tuile(false, 14.0))
                    .padding([8, 14])
                    .on_press(Message::Vider),
            );
            let mut lignes = widget::column::with_capacity(self.entrees.len()).spacing(ECART);
            for (i, e) in self.entrees.iter().enumerate() {
                lignes = lignes.push(self.ligne(i, e));
            }
            scrollable(widget::container(lignes).padding([0, 20, 0, 14])).id(LISTE.clone()).height(Length::Fill).into()
        };
        let pied = widget::container(
            widget::text::caption("Entrée colle, Suppr oublie. Tout s'efface à la fin de la session.").class(style::DOUX),
        )
        .center_y(Length::Fixed(HAUT_PIED))
        .padding([0, 26]);
        widget::container(widget::column::with_capacity(3).push(haut).push(corps).push(pied))
            .class(style::fond())
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texte(t: &str) -> Copie {
        copie(vec![(TEXTE, t.into())])
    }

    fn copie(f: Vec<(&'static str, Vec<u8>)>) -> Copie {
        let c = Contenu::nouveau(f).unwrap();
        let apercu = Apercu::nouveau(&c).unwrap();
        Copie { contenu: Arc::new(c), apercu }
    }

    fn montre(c: &Copies) -> Vec<String> {
        c.entrees
            .iter()
            .map(|e| match &e.copie.apercu {
                Apercu::Texte(t) | Apercu::Fichiers(t) | Apercu::Image { taille: t, .. } => t.clone(),
            })
            .collect()
    }

    #[test]
    fn la_derniere_copie_en_tete_et_sans_double() {
        let mut c = Copies::default();
        for t in ["un", "deux", "un"] {
            c.ajouter(texte(t));
        }
        assert_eq!(montre(&c), ["un", "deux"]);
        // Même texte, avec une mise en forme en plus.
        c.ajouter(copie(vec![("text/html", b"<b>deux</b>".to_vec()), (TEXTE, b"deux".to_vec())]));
        assert_eq!(montre(&c), ["deux", "un"]);
    }

    #[test]
    fn les_vieilles_partent_mais_pas_les_epinglees() {
        let mut c = Copies::default();
        c.ajouter(texte("gardée"));
        c.recevoir(Message::Epingler(0));
        for i in 0..100 {
            c.ajouter(texte(&format!("n{i}")));
        }
        assert_eq!(c.entrees.len(), NOMBRE + 1);
        assert_eq!(montre(&c).last().unwrap(), "gardée");
        assert_eq!(montre(&c)[0], "n99");
        assert!(matches!(c.recevoir(Message::Vider), Suite::Vider));
        assert_eq!(montre(&c), ["gardée"]);
    }

    #[test]
    fn la_memoire_est_bornee() {
        let mut c = Copies::default();
        for i in 0..8_u8 {
            c.ajouter(texte(&char::from(b'a' + i).to_string().repeat(15 << 20)));
        }
        assert_eq!(c.entrees.len(), 4);
        // Tout épinglé : la nouvelle entre quand même, et rien ne boucle.
        for i in 0..4 {
            c.recevoir(Message::Epingler(i));
        }
        c.ajouter(texte("z"));
        assert_eq!(montre(&c)[0], "z");
        assert!(Contenu::nouveau(vec![(TEXTE, vec![b'a'; TAILLE + 1])]).is_none());
    }

    #[test]
    fn coller_remonte_et_oublier_vide() {
        let mut c = Copies::default();
        for t in ["a", "b", "c"] {
            c.ajouter(texte(t));
        }
        let Suite::Coller(x) = c.recevoir(Message::Coller(2)) else { panic!() };
        assert_eq!(x.texte(), Some("a"));
        assert_eq!(montre(&c), ["a", "c", "b"]);
        assert!(matches!(c.recevoir(Message::Oublier(2)), Suite::Rien));
        assert!(matches!(c.recevoir(Message::Oublier(0)), Suite::Vider));
        assert_eq!(montre(&c), ["c"]);
        for m in [Message::Coller(5), Message::Oublier(5), Message::Epingler(5)] {
            assert!(matches!(c.recevoir(m), Suite::Rien));
        }
    }

    #[test]
    fn le_choix_reste_dans_la_liste() {
        let mut c = Copies::default();
        c.bouger(Sens::Bas);
        c.bouger(Sens::Haut);
        assert_eq!(c.choix(), 0);
        c.ajouter(texte("a"));
        c.ajouter(texte("b"));
        c.bouger(Sens::Bas);
        c.bouger(Sens::Bas);
        assert_eq!(c.choix(), 1);
        c.recevoir(Message::Oublier(1));
        assert_eq!(c.choix(), 0);
        c.recevoir(Message::Oublier(0));
        assert_eq!(c.choix(), 0);
    }

    #[test]
    fn apercu_lisible_et_honnete() {
        assert_eq!(resumer("\n\n  un\n\n\tdeux \ntrois\nquatre"), "un\ndeux\ntrois");
        assert_eq!(resumer("a\u{202e}b\u{200b}c\u{1b}[0m"), "abc[0m");
        assert!(Contenu::nouveau(vec![(TEXTE, b" \n ".to_vec())]).is_none());
        assert!(Contenu::nouveau(vec![(TEXTE, Vec::new())]).is_none());
        let secret = Contenu::nouveau(vec![(TEXTE, b"motdepasse".to_vec())]).unwrap();
        assert!(!format!("{secret:?}").contains("motdepasse"));
    }

    #[test]
    fn fichiers_coupes_deviennent_copies() {
        let c = copie(vec![
            (FICHIERS, b"cut\nfile:///home/a/Mes%20id%C3%A9es.md\nfile:///home/a/b/".to_vec()),
            (TEXTE, b"/home/a/x".to_vec()),
        ]);
        assert!(c.contenu.octets(FICHIERS).unwrap().starts_with(b"copy\nfile:///home/a/Mes"));
        let Apercu::Fichiers(f) = c.apercu else { panic!() };
        assert_eq!(f, "Mes idées.md\net un autre");
        assert_eq!(decoder("100%"), "100%");
        assert_eq!(decoder("%é%2"), "%é%2");
    }

    #[test]
    fn images_reduites_ou_refusees() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(1000, 500).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let c = Contenu::nouveau(vec![("image/png", png.clone())]).unwrap();
        let Some(Apercu::Image { taille, .. }) = Apercu::nouveau(&c) else { panic!() };
        assert_eq!(taille, "Image, 1000 × 500");
        // Largeur annoncée démesurée, puis fichier coupé.
        let mut enorme = png.clone();
        enorme[16..20].copy_from_slice(&[0x7f, 0xff, 0xff, 0xff]);
        for faux in [enorme, png[..40].to_vec(), b"pas une image".to_vec()] {
            let c = Contenu::nouveau(vec![("image/png", faux)]).unwrap();
            assert!(Apercu::nouveau(&c).is_none());
        }
    }

    #[test]
    fn coffres_et_terminaux_reconnus() {
        for a in ["org.keepassxc.KeePassXC", "com.bitwarden.desktop", "1Password", "me.proton.Pass", "Proton Pass"] {
            assert!(est_un_coffre(a), "{a}");
        }
        assert!(!est_un_coffre("firefox"));
        assert!(est_un_terminal("com.system76.CosmicTerm"));
        assert!(!est_un_terminal("com.system76.CosmicEdit"));
    }
}
