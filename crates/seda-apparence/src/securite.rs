//! Fenêtre « Sécurité » : l'état de l'ordinateur en un coup d'œil, et l'empreinte.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Alignment, Border, Color, Length, Limits, Size, Subscription};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use futures::SinkExt;
use seda::empreinte::{self, Suivi};
use seda::securite::{self, Action, Niveau, Point};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::service::systemctl;

/// Nombre habituel de passages. Un lecteur peut en demander moins ou un peu plus.
const PASSAGES: f32 = 8.0;

enum Doigt {
    Repos,
    /// Passages réussis, et dernier conseil.
    EnCours(u8, &'static str),
    Erreur(String),
}

struct Securite {
    core: Core,
    points: Option<Vec<Point>>,
    empreinte: Option<empreinte::Etat>,
    doigt: Doigt,
    erreur: Option<String>,
    occupe: bool,
    personne: String,
}

#[derive(Clone, Debug)]
enum Message {
    Examine(Vec<Point>, empreinte::Etat),
    Verifier,
    Corriger(Action),
    /// Instance de `seda-securite@` à démarrer.
    Service(&'static str),
    Fait(Result<(), String>),
    Enregistrer,
    Passage(Suivi),
    Annuler,
    Oublier,
}

fn examiner(personne: String) -> Task<Message> {
    cosmic::task::future(async move {
        let tour = tokio::task::spawn_blocking(move || {
            // Les deux attendent surtout des services : autant le faire en même temps.
            let doigts = std::thread::spawn(move || empreinte::etat(&personne));
            (securite::examiner(), doigts.join().unwrap_or_default())
        });
        let (points, doigts) = tour.await.unwrap_or_default();
        Message::Examine(points, doigts)
    })
}

fn demander(instance: &'static str) -> Task<Message> {
    cosmic::task::future(async move {
        Message::Fait(systemctl(&["start", &format!("seda-securite@{instance}.service")]).await)
    })
}

/// Lance l'enregistrement et suit les passages. Fermer la fenêtre l'arrête.
fn enregistrement() -> Subscription<Message> {
    Subscription::run(|| {
        cosmic::iced::stream::channel(8, |mut vers: futures::channel::mpsc::Sender<Message>| async move {
            let enfant = Command::new("/usr/bin/fprintd-enroll")
                .args(["-f", "right-index-finger"])
                .env("LC_ALL", "C.UTF-8")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn();
            let mut fini = false;
            if let Ok(mut enfant) = enfant
                && let Some(sortie) = enfant.stdout.take()
            {
                let mut lignes = BufReader::new(sortie).lines();
                while let Ok(Some(l)) = lignes.next_line().await {
                    if let Some(s) = empreinte::lire_ligne(&l) {
                        fini |= matches!(s, Suivi::Fini | Suivi::Echec(_));
                        let _ = vers.send(Message::Passage(s)).await;
                    }
                }
                let _ = enfant.wait().await;
            }
            if !fini {
                let e = "Le lecteur n'a pas répondu, ou la demande a été annulée.";
                let _ = vers.send(Message::Passage(Suivi::Echec(e))).await;
            }
            std::future::pending::<()>().await;
        })
    })
}

fn pastille(niveau: Niveau, taille: f32) -> Element<'static, Message> {
    let nom = match niveau {
        Niveau::Bon => "object-select-symbolic",
        Niveau::Info => "dialog-information-symbolic",
        Niveau::ARegler => "dialog-warning-symbolic",
    };
    let couleur = move |t: &cosmic::Theme| -> Color {
        let c = t.cosmic();
        match niveau {
            Niveau::Bon => c.success_color().into(),
            Niveau::Info => c.accent_color().into(),
            Niveau::ARegler => c.warning_color().into(),
        }
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let dessin = widget::icon::from_name(nom).size((taille * 0.5) as u16).icon();
    widget::container(dessin)
        .center(Length::Fixed(taille))
        .class(cosmic::theme::Container::custom(move |t| {
            let c = couleur(t);
            widget::container::Style {
                icon_color: Some(c),
                text_color: Some(c),
                background: Some(c.scale_alpha(0.18).into()),
                border: Border { radius: (taille * 0.34).into(), ..Default::default() },
                ..Default::default()
            }
        }))
        .into()
}

impl Securite {
    fn resume(&self, points: &[Point]) -> Element<'_, Message> {
        let n = points.iter().filter(|p| p.niveau == Niveau::ARegler).count();
        let (niveau, titre, detail) = match n {
            0 => (Niveau::Bon, String::from("Tu es bien protégé"), "Rien à régler pour l'instant."),
            1 => (Niveau::ARegler, String::from("Un point à régler"), "Il est en haut de la liste."),
            _ => (Niveau::ARegler, format!("{n} points à régler"), "Ils sont en haut de la liste."),
        };
        widget::row::with_capacity(4)
            .push(pastille(niveau, 64.0))
            .push(
                widget::column::with_capacity(2)
                    .push(widget::text::title3(titre))
                    .push(widget::text::body(detail))
                    .spacing(4),
            )
            .push(widget::space::horizontal())
            .push(widget::button::standard("Vérifier").on_press_maybe((!self.occupe).then_some(Message::Verifier)))
            .spacing(18)
            .align_y(Alignment::Center)
            .into()
    }

    fn liste<'a>(&'a self, points: &'a [Point]) -> Element<'a, Message> {
        let mut section = settings::section();
        let ordre = [Niveau::ARegler, Niveau::Info, Niveau::Bon];
        for p in ordre.iter().flat_map(|n| points.iter().filter(move |p| p.niveau == *n)) {
            let bouton = p.action.map(|a| {
                let texte = match a {
                    Action::Service(_, t) => t,
                    Action::MisesAJour => "Voir",
                    Action::Redemarrer => "Redémarrer",
                };
                let b = if p.niveau == Niveau::ARegler {
                    widget::button::suggested(texte)
                } else {
                    widget::button::standard(texte)
                };
                b.on_press_maybe((!self.occupe).then_some(Message::Corriger(a)))
            });
            section = section.add(
                widget::row::with_capacity(3)
                    .push(pastille(p.niveau, 36.0))
                    .push(
                        widget::column::with_capacity(2)
                            .push(widget::text::heading(p.titre))
                            .push(widget::text::caption(p.detail.as_str()))
                            .spacing(2)
                            .width(Length::Fill),
                    )
                    .push_maybe(bouton)
                    .spacing(14)
                    .align_y(Alignment::Center),
            );
        }
        section.into()
    }

    fn doigts<'a>(&'a self, e: &'a empreinte::Etat) -> Element<'a, Message> {
        let mut section = settings::section().title("Empreinte digitale");
        if e.lecteur.is_none() {
            return section
                .add(widget::text::body("Aucun lecteur reconnu par Linux sur cet ordinateur."))
                .into();
        }
        if let Doigt::EnCours(n, conseil) = self.doigt {
            let avance = (f32::from(n) / PASSAGES).min(0.95);
            return section
                .add(
                    widget::column::with_capacity(4)
                        .push(widget::text::heading("Pose ton index droit sur le lecteur, plusieurs fois"))
                        .push(widget::determinate_linear(avance).width(Length::Fill))
                        .push(widget::text::body(conseil))
                        .push(widget::button::standard("Annuler").on_press(Message::Annuler))
                        .spacing(12),
                )
                .into();
        }
        if let Doigt::Erreur(erreur) = &self.doigt {
            section = section.add(widget::text::body(erreur.as_str()));
        }
        if !e.enregistree {
            return section
                .add(settings::item(
                    "Déverrouille d'un doigt. Ton mot de passe marche toujours.",
                    widget::button::suggested("Enregistrer un doigt").on_press(Message::Enregistrer),
                ))
                .into();
        }
        let libre = !self.occupe;
        section
            .add(
                settings::item::builder("Déverrouiller l'écran")
                    .description("Pose ton doigt au lieu de taper ton mot de passe")
                    .control(widget::toggler(e.ecran).on_toggle_maybe(
                        libre.then_some(|v| Message::Service(if v { "empreinte-ecran" } else { "sans-empreinte-ecran" })),
                    )),
            )
            .add(
                settings::item::builder("Commandes d'administrateur")
                    .description("Dans le terminal, sudo accepte ton doigt")
                    .control(widget::toggler(e.sudo).on_toggle_maybe(
                        libre.then_some(|v| Message::Service(if v { "empreinte-sudo" } else { "sans-empreinte-sudo" })),
                    )),
            )
            .add(settings::item(
                "Doigt enregistré",
                widget::button::standard("Oublier").on_press_maybe(libre.then_some(Message::Oublier)),
            ))
            .into()
    }
}

impl Application for Securite {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Securite";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Sécurité");
        let personne = std::env::var("USER").unwrap_or_default();
        let fenetre = Self {
            core,
            points: None,
            empreinte: None,
            doigt: Doigt::Repos,
            erreur: None,
            occupe: true,
            personne: personne.clone(),
        };
        (fenetre, examiner(personne))
    }

    fn subscription(&self) -> Subscription<Message> {
        if matches!(self.doigt, Doigt::EnCours(..)) { enregistrement() } else { Subscription::none() }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Examine(points, doigts) => {
                self.points = Some(points);
                self.empreinte = Some(doigts);
                self.occupe = false;
            }
            Message::Verifier => {
                self.occupe = true;
                self.erreur = None;
                return examiner(self.personne.clone());
            }
            Message::Corriger(Action::Service(instance, _)) | Message::Service(instance) => {
                self.occupe = true;
                self.erreur = None;
                return demander(instance);
            }
            Message::Corriger(Action::MisesAJour) => {
                let moi = std::env::current_exe().unwrap_or_else(|_| "seda-apparence".into());
                match std::process::Command::new(moi).arg("mises-a-jour").spawn() {
                    Ok(mut enfant) => {
                        std::thread::spawn(move || enfant.wait());
                    }
                    Err(e) => self.erreur = Some(e.to_string()),
                }
            }
            Message::Corriger(Action::Redemarrer) => {
                return cosmic::task::future(async { Message::Fait(systemctl(&["reboot"]).await) });
            }
            Message::Fait(r) => {
                self.erreur = r.err();
                return examiner(self.personne.clone());
            }
            Message::Enregistrer => self.doigt = Doigt::EnCours(0, "Un mot de passe peut être demandé avant."),
            Message::Passage(s) => {
                let Doigt::EnCours(n, _) = self.doigt else { return Task::none() };
                match s {
                    Suivi::Avance => self.doigt = Doigt::EnCours(n.saturating_add(1), "Bien. Encore une fois."),
                    Suivi::Encore(conseil) => self.doigt = Doigt::EnCours(n, conseil),
                    Suivi::Echec(e) => self.doigt = Doigt::Erreur(e.into()),
                    Suivi::Fini => {
                        self.doigt = Doigt::Repos;
                        self.occupe = true;
                        return examiner(self.personne.clone());
                    }
                }
            }
            Message::Annuler => self.doigt = Doigt::Repos,
            Message::Oublier => {
                self.occupe = true;
                let personne = self.personne.clone();
                return cosmic::task::future(async move {
                    let effacer = Command::new("/usr/bin/fprintd-delete").arg(&personne).output();
                    let bon = tokio::time::timeout(Duration::from_secs(60), effacer).await;
                    Message::Fait(match bon {
                        Ok(Ok(s)) if s.status.success() => Ok(()),
                        _ => Err("Le lecteur n'a pas effacé l'empreinte.".into()),
                    })
                });
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let (Some(points), Some(doigts)) = (&self.points, &self.empreinte) else {
            let attente = widget::column::with_capacity(2)
                .push(widget::indeterminate_circular().size(40.0))
                .push(widget::text::body("Vérification de ton ordinateur…"))
                .spacing(16)
                .align_x(Alignment::Center);
            return widget::container(attente).center(Length::Fill).into();
        };
        let page = widget::column::with_capacity(4)
            .push(self.resume(points))
            .push_maybe(self.erreur.as_deref().map(widget::warning))
            .push(self.liste(points))
            .push(self.doigts(doigts))
            .spacing(20)
            .max_width(640);
        widget::scrollable(widget::container(page).padding([8, 24, 24, 24]).center_x(Length::Fill)).into()
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    let reglages = Settings::default()
        .size(Size::new(720.0, 760.0))
        .size_limits(Limits::NONE.min_width(420.0).min_height(360.0));
    cosmic::app::run::<Securite>(reglages, ())
}
