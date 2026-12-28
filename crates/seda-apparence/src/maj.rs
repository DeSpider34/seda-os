//! Fenêtre « Mises à jour » : ce qui est disponible, puis un seul bouton.
//!
//! Le travail est fait par le service système `seda-maj` : fermer la fenêtre n'arrête
//! rien, et la rouvrir retrouve l'avancement.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Alignment, Length, Limits, Size, Subscription};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use seda::maj::{self, Avancement, Paquet};
use std::time::Duration;
use tokio::process::Command;

enum Etape {
    /// Téléchargement de la liste, puis comparaison.
    Recherche,
    Liste(Vec<Paquet>),
    Installation(f32, String),
    Fini,
    Erreur(String),
}

struct Maj {
    core: Core,
    etape: Etape,
    copie: Option<String>,
    details: bool,
}

#[derive(Clone, Debug)]
enum Message {
    Chercher,
    Trouve(Result<Vec<Paquet>, String>),
    Installer,
    /// La demande a été acceptée, ou refusée avec son explication.
    Lance(Result<(), String>),
    Regarder,
    Details,
    Redemarrer,
    Rien,
}

/// `systemctl` demande lui-même le mot de passe, par la fenêtre du bureau.
async fn systemctl(arguments: &'static [&'static str]) -> Result<(), String> {
    let s = Command::new("/usr/bin/systemctl")
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .kill_on_drop(false)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if s.status.success() {
        return Ok(());
    }
    let e = String::from_utf8_lossy(&s.stderr);
    Err(if e.contains("ccess denied") || e.contains("uthentication") {
        "Demande annulée ou mot de passe refusé.".into()
    } else {
        e.lines().next().unwrap_or("Le service ne répond pas.").chars().take(200).collect()
    })
}

fn chercher() -> Task<Message> {
    cosmic::task::future(async {
        // Sans réseau, on montre au moins ce que l'on sait déjà.
        let reseau = systemctl(&["start", "seda-listes.service"]).await;
        let trouve = tokio::task::spawn_blocking(maj::disponibles).await;
        let trouve = match trouve {
            Ok(Ok(v)) if v.is_empty() && reseau.is_err() => {
                Err("Impossible de joindre les serveurs. Vérifie ta connexion.".into())
            }
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        Message::Trouve(trouve)
    })
}

impl Maj {
    fn regarder(&mut self) {
        match maj::avancement() {
            Avancement::EnCours(p, t) => self.etape = Etape::Installation(p, t),
            Avancement::Fini if matches!(self.etape, Etape::Installation(..)) => {
                self.copie = maj::derniere_copie();
                self.etape = Etape::Fini;
            }
            Avancement::Erreur(e) if matches!(self.etape, Etape::Installation(..)) => {
                self.etape = Etape::Erreur(e);
            }
            _ => {}
        }
    }

    fn message<'a>(titre: &'a str, detail: String, bouton: Option<Element<'a, Message>>) -> Element<'a, Message> {
        widget::column::with_capacity(3)
            .push(widget::text::title3(titre))
            .push(widget::text::body(detail).align_x(Alignment::Center))
            .push_maybe(bouton)
            .spacing(14)
            .align_x(Alignment::Center)
            .max_width(460)
            .into()
    }

    fn liste<'a>(&'a self, paquets: &'a [Paquet]) -> Element<'a, Message> {
        let n = paquets.len();
        let mut groupes: Vec<(&str, Vec<&Paquet>)> = Vec::new();
        for p in paquets {
            let titre = p.famille.titre();
            match groupes.last_mut() {
                Some((t, v)) if *t == titre => v.push(p),
                _ => groupes.push((titre, vec![p])),
            }
        }
        let mut resume = settings::section();
        for (titre, v) in &groupes {
            let nombre = if v.len() == 1 { "1 mise à jour".into() } else { format!("{} mises à jour", v.len()) };
            resume = resume.add(settings::item(*titre, widget::text::body(nombre)));
        }
        let copie = if std::path::Path::new("/boot/seda").exists() || self.copie.is_some() {
            "Une copie du système est faite juste avant. En cas de souci : redémarre et choisis « Restaurer une version plus ancienne »."
        } else {
            "Le système continue de marcher pendant l'installation."
        };
        let mut page = widget::column::with_capacity(6)
            .spacing(16)
            .push(widget::text::title3(if n == 1 {
                String::from("1 mise à jour disponible")
            } else {
                format!("{n} mises à jour disponibles")
            }))
            .push(resume)
            .push(widget::text::caption(copie))
            .push(
                widget::row::with_capacity(2)
                    .spacing(10)
                    .push(widget::button::suggested("Tout installer").on_press(Message::Installer))
                    .push(
                        widget::button::standard(if self.details { "Masquer le détail" } else { "Voir le détail" })
                            .on_press(Message::Details),
                    ),
            );
        if self.details {
            let mut details = settings::section();
            for p in paquets.iter().take(400) {
                let versions = if p.ancienne.is_empty() {
                    format!("nouveau, {}", p.nouvelle)
                } else {
                    format!("{} → {}", p.ancienne, p.nouvelle)
                };
                details = details.add(settings::item(p.nom.as_str(), widget::text::caption(versions)));
            }
            page = page.push(details);
        }
        widget::scrollable(page.max_width(620).padding([0, 12, 12, 0])).into()
    }
}

impl Application for Maj {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.MisesAJour";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Mises à jour");
        let mut fenetre =
            Self { core, etape: Etape::Recherche, copie: maj::derniere_copie(), details: false };
        fenetre.regarder();
        let tache = if matches!(fenetre.etape, Etape::Recherche) { chercher() } else { Task::none() };
        (fenetre, tache)
    }

    fn subscription(&self) -> Subscription<Message> {
        if matches!(self.etape, Etape::Installation(..)) {
            cosmic::iced::time::every(Duration::from_millis(700)).map(|_| Message::Regarder)
        } else {
            Subscription::none()
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Chercher => {
                self.etape = Etape::Recherche;
                return chercher();
            }
            Message::Trouve(r) => {
                self.etape = match r {
                    Ok(v) => Etape::Liste(v),
                    Err(e) => Etape::Erreur(e),
                };
            }
            Message::Installer => {
                self.etape = Etape::Installation(0.0, "En attente de ton mot de passe".into());
                return cosmic::task::future(async {
                    Message::Lance(systemctl(&["start", "--no-block", "seda-maj.service"]).await)
                });
            }
            Message::Lance(Err(e)) => self.etape = Etape::Erreur(e),
            Message::Lance(Ok(())) => self.etape = Etape::Installation(0.0, "Préparation".into()),
            Message::Regarder => self.regarder(),
            Message::Details => self.details = !self.details,
            Message::Redemarrer => {
                return cosmic::task::future(async {
                    let _ = systemctl(&["reboot"]).await;
                    Message::Rien
                });
            }
            Message::Rien => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let encore = || widget::button::standard("Vérifier à nouveau").on_press(Message::Chercher).into();
        let contenu: Element<'_, Message> = match &self.etape {
            Etape::Recherche => widget::column::with_capacity(2)
                .push(widget::indeterminate_circular().size(40.0))
                .push(widget::text::body("Recherche des mises à jour…"))
                .spacing(16)
                .align_x(Alignment::Center)
                .into(),
            Etape::Liste(v) if v.is_empty() => {
                Self::message("Tout est à jour", "Rien à installer pour l'instant.".into(), Some(encore()))
            }
            Etape::Liste(v) => self.liste(v),
            Etape::Installation(p, texte) => widget::column::with_capacity(4)
                .push(widget::text::title3("Installation en cours"))
                .push(widget::determinate_linear(p / 100.0).width(Length::Fixed(420.0)))
                .push(widget::text::body(format!("{texte}  ·  {p:.0} %")))
                .push(widget::text::caption(
                    "Tu peux fermer cette fenêtre et continuer à travailler. N'éteins pas l'ordinateur.",
                ))
                .spacing(16)
                .align_x(Alignment::Center)
                .into(),
            Etape::Fini => {
                let copie = self
                    .copie
                    .as_ref()
                    .map_or_else(String::new, |c| format!(" Copie de sécurité : {c}."));
                if maj::redemarrage_utile() {
                    Self::message(
                        "C'est installé",
                        format!("Redémarre quand tu veux pour terminer.{copie}"),
                        Some(widget::button::suggested("Redémarrer").on_press(Message::Redemarrer).into()),
                    )
                } else {
                    Self::message("C'est installé", format!("Rien d'autre à faire.{copie}"), Some(encore()))
                }
            }
            Etape::Erreur(e) => Self::message("Ça n'a pas marché", e.clone(), Some(encore())),
        };
        widget::container(contenu).padding(24).center(Length::Fill).into()
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    let reglages = Settings::default()
        .size(Size::new(700.0, 560.0))
        .size_limits(Limits::NONE.min_width(420.0).min_height(360.0));
    cosmic::app::run::<Maj>(reglages, ())
}
