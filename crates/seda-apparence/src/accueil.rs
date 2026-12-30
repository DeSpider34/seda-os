//! Fenêtre « Bienvenue », ouverte une seule fois : couleur, disposition et gestes.
//! Sur la clé d'essai, elle propose d'abord d'installer Seda.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Alignment, Length, Limits, Size};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use seda::navigateurs::{self, NAVIGATEURS};
use seda::{Couleur, Disposition, Erreur, Etat, Mode};
use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::apparence::TEXTE;
use crate::commun::{a_part, textes};
use crate::vignettes;

const PAGES: usize = 5;
const INSTALLATEUR: &str = "/usr/local/bin/seda-installer";

/// Témoin : la fenêtre ne s'ouvre plus une fois fermée ou terminée.
fn temoin() -> Option<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|h| h.join(".config")))?;
    Some(config.join("seda/accueil-fait"))
}

fn terminer() {
    if let Some(t) = temoin() {
        let _ = t.parent().map(fs::create_dir_all);
        let _ = fs::write(t, "");
    }
}

struct Accueil {
    core: Core,
    page: usize,
    etat: Etat,
    erreur: Option<String>,
    essai: bool,
    dessins: Dessins,
    /// Navigateur habituel, et celui en cours d'installation.
    navigateur: Option<usize>,
    installe: Option<usize>,
}

struct Dessins {
    toile: widget::svg::Handle,
    modes: [widget::svg::Handle; 2],
    dispositions: [widget::svg::Handle; 3],
    couleurs: Vec<(Couleur, widget::svg::Handle)>,
}

impl Dessins {
    fn nouveaux(etat: &Etat) -> Self {
        let svg = |t: String| widget::svg::Handle::from_memory(t.into_bytes());
        let couleur = etat.couleur.or_else(|| Couleur::toutes().next()).expect("au moins une couleur");
        let p = couleur.palette();
        let d = etat.disposition.unwrap_or(Disposition::Dock);
        let bureau = |m, d| svg(vignettes::bureau(m, d, p));
        Self {
            toile: svg(vignettes::toile(p)),
            modes: [bureau(Mode::Sombre, d), bureau(Mode::Clair, d)],
            dispositions: [bureau(etat.mode, Disposition::Dock), bureau(etat.mode, Disposition::Barre), bureau(etat.mode, Disposition::Toile)],
            couleurs: Couleur::toutes()
                .map(|c| {
                    let choisie = etat.couleur == Some(c);
                    (c, svg(vignettes::pastille(c.palette(), etat.mode == Mode::Sombre, choisie)))
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug)]
enum Message {
    Page(usize),
    Mode(Mode),
    Couleur(Couleur),
    Disposition(Disposition),
    Navigateur(usize),
    Adopte(usize, Result<(), String>),
    Installer,
    Terminer,
}

impl Accueil {
    fn appliquer(&mut self, r: Result<(), Erreur>) {
        self.erreur = r.err().map(|e| e.to_string());
        self.etat = seda::etat();
        self.dessins = Dessins::nouveaux(&self.etat);
    }

    fn carte<'a>(image: &widget::svg::Handle, titre: &'a str, choisie: bool, message: Message) -> Element<'a, Message> {
        let contenu = widget::column::with_capacity(2)
            .push(widget::svg(image.clone()).width(Length::Fill).height(Length::Fixed(150.0)))
            .push(widget::text::heading(titre).class(TEXTE))
            .spacing(6)
            .align_x(Alignment::Center);
        widget::button::custom(contenu)
            .class(cosmic::theme::Button::Image)
            .selected(choisie)
            .padding(10)
            .width(Length::FillPortion(1))
            .on_press(message)
            .into()
    }

    fn bienvenue(&self) -> Element<'_, Message> {
        let texte = if self.essai {
            "Tu essaies Seda depuis la clé : rien n'est modifié sur cet ordinateur, et rien n'est gardé \
             après l'arrêt. Installe-le quand tu veux."
        } else {
            "Une minute pour le mettre à ton goût. Tout se change ensuite dans Apparence Seda."
        };
        let mut page = widget::column::with_capacity(4)
            .push(widget::svg(self.dessins.toile.clone()).width(Length::Fixed(116.0)).height(Length::Fixed(116.0)))
            .push(widget::text::title2("Bienvenue sur Seda"))
            .push(widget::text::body(texte).align_x(Alignment::Center).width(Length::Fixed(460.0)))
            .spacing(18)
            .align_x(Alignment::Center);
        if self.essai {
            page = page.push(widget::button::suggested("Installer Seda").on_press(Message::Installer));
        }
        page.into()
    }

    fn couleurs(&self) -> Element<'_, Message> {
        let mut couleurs = widget::row::with_capacity(8);
        for (c, pastille) in &self.dessins.couleurs {
            let contenu = widget::column::with_capacity(2)
                .push(widget::svg(pastille.clone()).width(Length::Fixed(40.0)).height(Length::Fixed(40.0)))
                .push(widget::text::caption(c.palette().titre).class(TEXTE))
                .spacing(4)
                .align_x(Alignment::Center);
            couleurs = couleurs.push(
                widget::button::custom(widget::container(contenu).center_x(Length::Fill))
                    .class(cosmic::theme::Button::Text)
                    .selected(self.etat.couleur == Some(*c))
                    .padding([8, 0])
                    .width(Length::FillPortion(1))
                    .on_press(Message::Couleur(*c)),
            );
        }
        let m = &self.dessins.modes;
        let modes = widget::row::with_capacity(2)
            .push(Self::carte(&m[0], "Sombre", self.etat.mode == Mode::Sombre, Message::Mode(Mode::Sombre)))
            .push(Self::carte(&m[1], "Clair", self.etat.mode == Mode::Clair, Message::Mode(Mode::Clair)))
            .spacing(16);
        widget::column::with_capacity(3)
            .push(widget::text::title3("Choisis ta couleur"))
            .push(couleurs)
            .push(modes)
            .spacing(18)
            .into()
    }

    fn disposition(&self) -> Element<'_, Message> {
        let d = &self.dessins.dispositions;
        let carte = |i: usize, titre, v| Self::carte(&d[i], titre, self.etat.disposition == Some(v), Message::Disposition(v));
        widget::column::with_capacity(3)
            .push(widget::text::title3("Où ranger tes applis ?"))
            .push(
                widget::row::with_capacity(3)
                    .push(carte(0, "Barre en haut, dock en bas", Disposition::Dock))
                    .push(carte(1, "Une seule barre en bas", Disposition::Barre))
                    .push(carte(2, "L'Orbe, en cercle", Disposition::Toile))
                    .spacing(12),
            )
            .push(widget::text::caption("Animations, Alt+Tab et effet de verre : dans l'appli Apparence Seda."))
            .spacing(18)
            .into()
    }

    fn navigateur(&self) -> Element<'_, Message> {
        let mut liste = settings::section();
        for (i, n) in NAVIGATEURS.iter().enumerate() {
            let bouton: Element<'_, Message> = if self.installe == Some(i) {
                widget::indeterminate_circular().size(28.0).into()
            } else if self.navigateur == Some(i) {
                widget::icon::from_name("object-select-symbolic").size(20).into()
            } else {
                widget::button::standard("Choisir").on_press_maybe(self.installe.is_none().then_some(Message::Navigateur(i))).into()
            };
            liste = liste.add(widget::row::with_capacity(2).push(textes(n.nom, n.detail)).push(bouton).spacing(12).align_y(Alignment::Center));
        }
        let note = if self.installe.is_some() {
            "Installation en cours. Tu peux continuer, elle se finira toute seule."
        } else {
            "Les autres restent disponibles dans le Store, et tu peux changer d'avis."
        };
        widget::column::with_capacity(3)
            .push(widget::text::title3("Ton navigateur"))
            .push(liste)
            .push(widget::text::caption(note))
            .spacing(14)
            .into()
    }

    fn gestes() -> Element<'static, Message> {
        let mut clavier = settings::section().title("Au clavier");
        for (quoi, touches) in [
            ("Toutes les fenêtres", "Super"),
            ("Chercher une appli ou un fichier", "Super + Espace"),
            ("Changer de fenêtre", "Alt + Tab"),
            ("Terminal", "Super + Entrée"),
            ("Capture d'écran", "Super + Maj + S"),
        ] {
            clavier = clavier.add(settings::item(quoi, widget::text::body(touches)));
        }
        let mut doigts = settings::section().title("Au pavé tactile");
        for (quoi, geste) in [
            ("Changer de bureau", "4 doigts, gauche ou droite"),
            ("Voir les bureaux", "3 doigts vers le haut"),
            ("Chercher", "3 doigts vers le bas"),
        ] {
            doigts = doigts.add(settings::item(quoi, widget::text::body(geste)));
        }
        widget::column::with_capacity(3)
            .push(widget::text::title3("L'essentiel"))
            .push(clavier)
            .push(doigts)
            .spacing(14)
            .into()
    }
}

impl Application for Accueil {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Accueil";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Bienvenue");
        let etat = seda::etat();
        let dessins = Dessins::nouveaux(&etat);
        let essai = Path::new(INSTALLATEUR).exists();
        let s = Self { core, page: 0, etat, erreur: None, essai, dessins, navigateur: navigateurs::actuel(), installe: None };
        (s, Task::none())
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        terminer();
        None
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Page(p) => self.page = p.min(PAGES - 1),
            Message::Mode(m) => self.appliquer(seda::choisir_mode(m)),
            Message::Couleur(c) => self.appliquer(seda::choisir_couleur(c)),
            Message::Disposition(d) => self.appliquer(seda::choisir_disposition(d)),
            Message::Navigateur(i) => {
                if let Some(n) = NAVIGATEURS.get(i) {
                    self.installe = Some(i);
                    self.erreur = None;
                    return a_part(move || n.adopter(), move |r| Message::Adopte(i, r), Message::Adopte(i, Err("installation interrompue".into())));
                }
            }
            Message::Adopte(i, r) => {
                self.installe = None;
                match r {
                    Ok(()) => self.navigateur = Some(i),
                    Err(e) => self.erreur = Some(e),
                }
            }
            Message::Installer => match std::process::Command::new(INSTALLATEUR).spawn() {
                Ok(mut enfant) => {
                    // Récupère le programme à sa fin, sans bloquer la fenêtre.
                    std::thread::spawn(move || enfant.wait());
                }
                Err(e) => self.erreur = Some(format!("Installateur introuvable : {e}")),
            },
            Message::Terminer => {
                terminer();
                return cosmic::iced::exit();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.page {
            0 => self.bienvenue(),
            1 => self.couleurs(),
            2 => self.disposition(),
            3 => self.navigateur(),
            _ => Self::gestes(),
        };
        let mut points = widget::row::with_capacity(PAGES).spacing(8).align_y(Alignment::Center);
        for i in 0..PAGES {
            let actif = i == self.page;
            points = points.push(
                widget::container(widget::space::horizontal())
                    .width(if actif { 22.0 } else { 8.0 })
                    .height(8.0)
                    .class(cosmic::theme::Container::custom(move |theme| {
                        let c = theme.cosmic();
                        let mut couleur: cosmic::iced::Color =
                            if actif { c.accent_color().into() } else { c.on_bg_color().into() };
                        if !actif {
                            couleur.a = 0.25;
                        }
                        widget::container::Style {
                            background: Some(couleur.into()),
                            border: cosmic::iced::Border { radius: 4.0.into(), ..Default::default() },
                            ..Default::default()
                        }
                    })),
            );
        }
        let retour: Element<'_, Message> = if self.page == 0 {
            widget::button::text("Passer").on_press(Message::Terminer).into()
        } else {
            widget::button::standard("Retour").on_press(Message::Page(self.page - 1)).into()
        };
        let suite: Element<'_, Message> = if self.page + 1 == PAGES {
            widget::button::suggested("C'est parti").on_press(Message::Terminer).into()
        } else if self.page == 0 && self.essai {
            widget::button::standard("Continuer l'essai").on_press(Message::Page(1)).into()
        } else {
            widget::button::suggested("Continuer").on_press(Message::Page(self.page + 1)).into()
        };
        let bas = widget::row::with_capacity(5)
            .push(retour)
            .push(widget::space::horizontal())
            .push(points)
            .push(widget::space::horizontal())
            .push(suite)
            .align_y(Alignment::Center);
        widget::column::with_capacity(3)
            .push_maybe(self.erreur.as_deref().map(widget::warning))
            .push(widget::container(widget::scrollable(widget::container(page).max_width(640))).center(Length::Fill))
            .push(bas)
            .spacing(12)
            .padding(24)
            .into()
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    let reglages = Settings::default()
        .size(Size::new(780.0, 710.0))
        .size_limits(Limits::NONE.min_width(560.0).min_height(480.0));
    cosmic::app::run::<Accueil>(reglages, ())
}
