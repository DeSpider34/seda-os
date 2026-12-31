//! Fenêtre « Apparence Seda » : couleurs, animations, fenêtres et disposition, avec aperçu.
//! Les réglages eux-mêmes sont dans la bibliothèque `seda`, testée à part.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Alignment, Length, Limits, Size, Subscription};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};

use crate::toile::{self, Toile};
use crate::vignettes;
use seda::{Alternance, Couleur, Disposition, Effets, Erreur, Etat, Mode, StyleTerminal, ToucheSuper, Transition};
use std::time::Duration;

const LARGEUR: f32 = 640.0;

/// Texte normal, là où un bouton imposerait la couleur d'accent.
pub const TEXTE: cosmic::theme::Text = cosmic::theme::Text::Custom(|theme| {
    cosmic::iced::widget::text::Style {
        color: Some(theme.cosmic().on_bg_color().into()),
        ..Default::default()
    }
});

/// Rangée d'aperçus, un par choix possible.
fn choix<'a, T: Copy + PartialEq>(
    dessins: &[(T, widget::svg::Handle)],
    titre: fn(T) -> &'static str,
    actuel: T,
    message: fn(T) -> Message,
) -> Element<'a, Message> {
    let mut rangee = widget::row::with_capacity(dessins.len()).spacing(10);
    for (t, dessin) in dessins {
        let contenu = widget::column::with_capacity(2)
            .push(widget::svg(dessin.clone()).width(Length::Fill).height(Length::Fixed(74.0)))
            .push(widget::text::body(titre(*t)).class(TEXTE))
            .spacing(4)
            .align_x(Alignment::Center);
        rangee = rangee.push(
            widget::button::custom(contenu)
                .class(cosmic::theme::Button::Image)
                .selected(actuel == *t)
                .padding(8)
                .width(Length::FillPortion(1))
                .on_press(message(*t)),
        );
    }
    rangee.into()
}

struct Apparence {
    core: Core,
    etat: Etat,
    erreur: Option<String>,
    vignettes: Vignettes,
    toile: Toile,
    oled: bool,
}

/// Les aperçus ne sont redessinés que si un réglage change.
struct Vignettes {
    modes: [widget::svg::Handle; 2],
    dispositions: [widget::svg::Handle; 3],
    couleurs: Vec<(Couleur, widget::svg::Handle)>,
    transitions: Vec<(Transition, widget::svg::Handle)>,
    alternances: Vec<(Alternance, widget::svg::Handle)>,
    terminaux: Vec<(StyleTerminal, widget::svg::Handle)>,
}

impl Vignettes {
    fn nouvelles(etat: &Etat) -> Self {
        let svg = |texte: String| widget::svg::Handle::from_memory(texte.into_bytes());
        let couleur = etat.couleur.or_else(|| Couleur::toutes().next()).expect("au moins une couleur");
        let p = couleur.palette();
        let sombre = etat.mode == Mode::Sombre;
        let bureau = |m, d| svg(vignettes::bureau(m, d, p));
        let d = etat.disposition.unwrap_or(Disposition::Dock);
        Self {
            modes: [bureau(Mode::Sombre, d), bureau(Mode::Clair, d)],
            dispositions: [bureau(etat.mode, Disposition::Dock), bureau(etat.mode, Disposition::Barre), bureau(etat.mode, Disposition::Toile)],
            couleurs: Couleur::toutes()
                .map(|c| (c, svg(vignettes::pastille(c.palette(), sombre, etat.couleur == Some(c)))))
                .collect(),
            terminaux: StyleTerminal::TOUS.iter().map(|&t| (t, svg(vignettes::terminal(t, p)))).collect(),
            alternances: Alternance::TOUS.iter().map(|&a| (a, svg(vignettes::alternance(a, p)))).collect(),
            transitions: Transition::TOUS.iter().map(|&t| (t, svg(vignettes::transition(t, p)))).collect(),
        }
    }
}

#[derive(Clone, Debug)]
enum Message {
    Mode(Mode),
    Disposition(Disposition),
    Effets(bool),
    Couleur(Couleur),
    Transition(Transition),
    Alternance(Alternance),
    Terminal(StyleTerminal),
    Super(bool),
    Oled(bool),
    Retablir,
    /// Un réglage a pu changer ailleurs, par exemple avec la commande `seda`.
    Relire,
    Toile(toile::Message),
}

impl Apparence {
    fn appliquer(&mut self, resultat: Result<(), Erreur>) {
        self.erreur = resultat.err().map(|e| e.to_string());
        self.relire();
    }

    fn relire(&mut self) {
        let etat = seda::etat();
        if etat != self.etat {
            self.etat = etat;
            self.vignettes = Vignettes::nouvelles(&etat);
        }
    }

    fn carte<'a>(
        image: &widget::svg::Handle,
        titre: &'a str,
        detail: &'a str,
        choisie: bool,
        message: Message,
    ) -> Element<'a, Message> {
        let contenu = widget::column::with_capacity(3)
            .push(widget::svg(image.clone()).width(Length::Fill).height(Length::Fixed(166.0)))
            .push(widget::text::heading(titre).class(TEXTE))
            .push(widget::text::caption(detail).class(TEXTE))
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
}

impl Application for Apparence {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Apparence";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Apparence Seda");
        let etat = seda::etat();
        let vignettes = Vignettes::nouvelles(&etat);
        let applis = cosmic::task::future(async {
            let lues = tokio::task::spawn_blocking(toile::lire_applis).await.unwrap_or_default();
            Message::Toile(toile::Message::Applis(lues))
        });
        (Self { core, etat, erreur: None, vignettes, toile: Toile::nouvelle(), oled: seda::oled::protege() }, applis)
    }

    fn subscription(&self) -> Subscription<Message> {
        cosmic::iced::time::every(Duration::from_secs(2)).map(|_| Message::Relire)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Mode(m) => self.appliquer(seda::choisir_mode(m)),
            Message::Disposition(d) => self.appliquer(seda::choisir_disposition(d)),
            Message::Effets(actifs) => self.appliquer(seda::choisir_effets(if actifs {
                Effets::Complets
            } else {
                Effets::Legers
            })),
            Message::Couleur(c) => self.appliquer(seda::choisir_couleur(c)),
            Message::Transition(t) => self.appliquer(seda::choisir_transition(t)),
            Message::Terminal(t) => self.appliquer(seda::choisir_terminal(t)),
            Message::Alternance(a) => self.appliquer(seda::choisir_alternance(a)),
            Message::Super(vue) => self.appliquer(seda::choisir_touche_super(if vue {
                ToucheSuper::Fenetres
            } else {
                ToucheSuper::Recherche
            })),
            Message::Oled(oui) => {
                self.appliquer(seda::oled::proteger(oui));
                self.oled = seda::oled::protege();
            }
            Message::Retablir => self.appliquer(seda::retablir()),
            Message::Relire => {
                self.toile.relire();
                self.relire();
            }
            Message::Toile(m) => {
                if let Err(e) = self.toile.recevoir(m) {
                    self.erreur = Some(e.to_string());
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let e = self.etat;
        let v = &self.vignettes;
        let rangee = |a, b| widget::row::with_capacity(2).push(a).push(b).spacing(16);
        let modes = rangee(
            Self::carte(
                &v.modes[0],
                "Soie noire",
                "Mode sombre",
                e.mode == Mode::Sombre,
                Message::Mode(Mode::Sombre),
            ),
            Self::carte(
                &v.modes[1],
                "Aube",
                "Mode clair",
                e.mode == Mode::Clair,
                Message::Mode(Mode::Clair),
            ),
        );
        let dispositions = widget::row::with_capacity(3).spacing(12).push(
            Self::carte(
                &v.dispositions[0],
                "Barre et dock",
                "Barre fine en haut, applis en bas",
                e.disposition == Some(Disposition::Dock),
                Message::Disposition(Disposition::Dock),
            )).push(Self::carte(
                &v.dispositions[1],
                "Barre unique",
                "Tout sur une longue barre en bas",
                e.disposition == Some(Disposition::Barre),
                Message::Disposition(Disposition::Barre),
            )).push(Self::carte(
                &v.dispositions[2],
                "L'Orbe",
                "Tes applis en cercle, sans souris",
                e.disposition == Some(Disposition::Toile),
                Message::Disposition(Disposition::Toile),
            ),
        );
        let effets = settings::section().add(
            settings::item::builder("Effet de verre")
                .description("Désactive-le pour une fluidité maximale")
                .toggler(e.effets != Some(Effets::Legers), Message::Effets),
        );
        let mut couleurs = widget::row::with_capacity(8);
        for (c, pastille) in &v.couleurs {
            let choisie = e.couleur == Some(*c);
            let nom = widget::text::caption(c.palette().titre).class(TEXTE);
            let contenu = widget::column::with_capacity(2)
                .push(widget::svg(pastille.clone()).width(Length::Fixed(40.0)).height(Length::Fixed(40.0)))
                .push(nom)
                .spacing(4)
                .align_x(Alignment::Center);
            couleurs = couleurs.push(
                widget::button::custom(widget::container(contenu).center_x(Length::Fill))
                    .class(cosmic::theme::Button::Text)
                    .selected(choisie)
                    .padding([8, 0])
                    .width(Length::FillPortion(1))
                    .on_press(Message::Couleur(*c)),
            );
        }
        let transitions = choix(
            &v.transitions,
            |t| match t {
                Transition::Cube => "Cube",
                Transition::Vague => "Vague de soie",
                Transition::Carrousel => "Carrousel",
                Transition::Glissement => "Glissement",
            },
            e.transition,
            Message::Transition,
        );
        let alternances = choix(
            &v.alternances,
            |a| match a {
                Alternance::Cartes => "Cartes",
                Alternance::Carrousel => "Carrousel",
                Alternance::Grille => "Grille",
                Alternance::Liste => "Liste",
            },
            e.alternance,
            Message::Alternance,
        );
        let terminaux = choix(
            &v.terminaux,
            |t| match t {
                StyleTerminal::Voile => "Voile",
                StyleTerminal::Fil => "Fil",
                StyleTerminal::Rideau => "Rideau",
            },
            e.terminal,
            Message::Terminal,
        );
        let touche = settings::section().add(
            settings::item::builder("La touche Super montre toutes les fenêtres")
                .description("Sinon, elle ouvre la recherche")
                .toggler(e.touche_super == ToucheSuper::Fenetres, Message::Super),
        );
        let mut page = widget::column::with_capacity(22).spacing(14).max_width(LARGEUR);
        if let Some(erreur) = &self.erreur {
            page = page.push(widget::warning(erreur.as_str()));
        }
        page = page
            .push(widget::text::title4("Mode"))
            .push(modes)
            .push(widget::text::title4("Couleur"))
            .push(couleurs)
            .push(effets)
            .push(widget::text::title4("Entre deux bureaux"))
            .push(transitions)
            .push(widget::text::title4("Changer de fenêtre (Alt+Tab)"))
            .push(alternances)
            .push(touche)
            .push(widget::text::title4("Terminal"))
            .push(terminaux)
            .push(widget::text::caption("Super + ² fait descendre le Rideau, quel que soit ton choix.").class(TEXTE))
            .push(widget::text::title4("Disposition"))
            .push(dispositions);
        if e.disposition == Some(Disposition::Toile) {
            page = page.push(self.toile.vue().map(Message::Toile));
        }
        page = page.push(widget::text::title4("Écran")).push(
            settings::section().add(
                settings::item::builder("Protéger l'écran OLED")
                    .description("Sans rien toucher : la barre s'assombrit après une minute, l'Orbe se déplace un peu, et l'écran s'éteint après cinq minutes")
                    .toggler(self.oled, Message::Oled),
            ),
        );
        page = page.push(settings::section().add(
            settings::item::builder("Revenir à l'allure d'origine")
                .description("Couleurs, fonds d'écran, icônes et polices de Seda")
                .control(widget::button::standard("Rétablir Seda").on_press(Message::Retablir)),
        ));
        widget::scrollable(
            widget::container(page).padding([8, 24, 24, 24]).center_x(Length::Fill),
        )
        .into()
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    let reglages = Settings::default()
        .size(Size::new(720.0, 860.0))
        .size_limits(Limits::NONE.min_width(420.0).min_height(360.0));
    cosmic::app::run::<Apparence>(reglages, ())
}
