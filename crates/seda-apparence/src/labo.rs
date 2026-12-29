//! Fenêtre « Labo » : l'espace pentest, ses outils et ses cibles d'entraînement.

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use futures::SinkExt;
use futures::channel::mpsc::Sender;
use seda::labo::{self, CIBLES, Cible, Etape, Etat, FAMILLES};
use std::collections::VecDeque;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

use crate::commun::{self, a_part, detacher, entete, pastille, textes};

/// Longueur montrée de la dernière ligne d'un travail.
const LIGNE: usize = 110;

struct Labo {
    core: Core,
    etat: Option<Etat>,
    /// Ce qui est en train de se faire, et la dernière ligne reçue.
    travail: Option<(String, String)>,
    erreur: Option<String>,
    /// L'effacement se confirme d'un deuxième clic.
    confirmer: bool,
}

#[derive(Clone, Debug)]
enum Message {
    Etat(Etat),
    Regarder,
    Installer,
    Outils(usize),
    Internet(bool),
    Cible(usize, bool),
    Voir(usize),
    Terminal,
    Dossier,
    Effacer,
    Titre(&'static str),
    Ligne(String),
    Fini(Result<(), String>),
}

/// Ne garde que ce qui se lit : ni couleur, ni retour de curseur.
fn nettoyer(l: &str) -> Option<String> {
    let dernier = l.rsplit('\r').find(|m| !m.trim().is_empty())?;
    let mut propre = String::new();
    let mut lettres = dernier.chars();
    while let Some(c) = lettres.next() {
        if c == '\u{1b}' {
            // Séquence de couleur : jusqu'à la première lettre.
            lettres.by_ref().find(char::is_ascii_alphabetic);
        } else if !c.is_control() {
            propre.push(c);
        }
    }
    let propre: String = propre.trim().chars().take(LIGNE).collect();
    (!propre.is_empty()).then_some(propre)
}

async fn suivre(sortie: Option<impl AsyncRead + Unpin>, mut vers: Sender<Message>) -> VecDeque<String> {
    let mut fin = VecDeque::new();
    let Some(sortie) = sortie else { return fin };
    let mut lignes = BufReader::new(sortie).split(b'\n');
    while let Ok(Some(l)) = lignes.next_segment().await {
        if let Some(l) = nettoyer(&String::from_utf8_lossy(&l)) {
            if fin.len() == 3 {
                fin.pop_front();
            }
            fin.push_back(l.clone());
            let _ = vers.send(Message::Ligne(l)).await;
        }
    }
    fin
}

async fn executer(etapes: Vec<Etape>, mut vers: Sender<Message>) -> Result<(), String> {
    for e in etapes {
        let _ = vers.send(Message::Titre(e.titre)).await;
        let mut enfant = Command::new(labo::PODMAN)
            .args(&e.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|x| format!("podman : {x}"))?;
        let (sortie, erreurs) = (enfant.stdout.take(), enfant.stderr.take());
        let (_, fin) = futures::join!(suivre(sortie, vers.clone()), suivre(erreurs, vers.clone()));
        if !enfant.wait().await.is_ok_and(|s| s.success()) && !e.facultative {
            let detail = fin.back().map(String::as_str).unwrap_or("aucune explication");
            return Err(format!("{} : {detail}", e.titre));
        }
    }
    Ok(())
}

impl Labo {
    fn regarder() -> Task<Message> {
        a_part(labo::etat, Message::Etat, Message::Etat(Etat::default()))
    }

    fn faire(&mut self, titre: &str, etapes: Vec<Etape>) -> Task<Message> {
        self.travail = Some((titre.into(), String::new()));
        self.erreur = None;
        self.confirmer = false;
        cosmic::task::stream(cosmic::iced::stream::channel(16, |mut vers: Sender<Message>| async move {
            let r = executer(etapes, vers.clone()).await;
            let _ = vers.send(Message::Fini(r)).await;
        }))
    }

    fn accueil(&self) -> Element<'_, Message> {
        let ligne = |icone, titre: &'static str, detail: &'static str| {
            widget::row::with_capacity(2).push(pastille(icone, 36.0)).push(textes(titre, detail)).spacing(14).align_y(Alignment::Center)
        };
        widget::column::with_capacity(4)
            .push(
                settings::section()
                    .add(ligne("security-high-symbolic", "Séparé de ton PC", "Il ne voit que le dossier Labo, dans ton dossier personnel"))
                    .add(ligne("utilities-terminal-symbolic", "Les outils de Kali Linux", "Tu choisis lesquels, et rien ne s'installe dans Seda"))
                    .add(ligne("applications-games-symbolic", "Des cibles pour t'entraîner", "Des sites troués exprès, enfermés sans Internet")),
            )
            .push(widget::text::body("N'attaque que ce qui est à toi, ou ce que son propriétaire t'a autorisé par écrit à tester. Le reste est un délit."))
            .push(widget::button::suggested("Installer le Labo").on_press(Message::Installer))
            .push(widget::text::caption("Quelques centaines de mégaoctets à télécharger, puis selon les outils choisis. Prévois 5 Go de libre."))
            .spacing(16)
            .into()
    }

    fn outils<'a>(e: &Etat, libre: bool) -> Element<'a, Message> {
        let mut s = settings::section().title("Outils");
        for (i, f) in FAMILLES.iter().enumerate() {
            let bouton: Element<'_, Message> = if e.familles.contains(f.id) {
                widget::text::caption("Installés").into()
            } else {
                widget::button::standard("Installer").on_press_maybe(libre.then_some(Message::Outils(i))).into()
            };
            s = s.add(settings::item::builder(f.titre).description(f.detail).control(bouton));
        }
        s.into()
    }

    fn cible<'a>(e: &Etat, i: usize, c: &Cible, libre: bool) -> Element<'a, Message> {
        let marche = e.cibles.contains(c.id);
        let detail = if marche { format!("Depuis le Labo : {}", c.adresse_du_labo()) } else { c.detail.into() };
        widget::row::with_capacity(3)
            .push(textes(c.titre, detail))
            .push_maybe(marche.then(|| widget::button::standard("Voir").on_press(Message::Voir(i))))
            .push(widget::toggler(marche).on_toggle_maybe(libre.then_some(move |oui| Message::Cible(i, oui))))
            .spacing(14)
            .align_y(Alignment::Center)
            .into()
    }

    fn installe(&self, e: &Etat) -> Element<'_, Message> {
        let libre = self.travail.is_none();
        let espace = settings::section()
            .add(settings::item::builder("Terminal du Labo")
                .description("Ou « seda labo » depuis n'importe quel terminal")
                .control(widget::button::suggested("Ouvrir").on_press_maybe(libre.then_some(Message::Terminal))))
            .add(settings::item::builder("Dossier partagé")
                .description("Dans le Labo, c'est /labo")
                .control(widget::button::standard("Voir").on_press(Message::Dossier)))
            .add(settings::item::builder("Internet")
                .description("Coupe-le pour étudier un fichier dangereux. Les cibles restent joignables")
                .control(widget::toggler(e.internet).on_toggle_maybe((libre && e.en_marche).then_some(Message::Internet))));
        let mut cibles = settings::section().title("Cibles d'entraînement");
        for (i, c) in CIBLES.iter().enumerate() {
            cibles = cibles.add(Self::cible(e, i, c, libre));
        }
        let effacer = if self.confirmer {
            widget::button::destructive("Oui, tout effacer")
        } else {
            widget::button::standard("Effacer")
        };
        let fin = settings::section().add(
            settings::item::builder("Repartir de zéro")
                .description("Efface le Labo, ses outils et ses cibles. Le dossier partagé reste")
                .control(effacer.on_press_maybe(libre.then_some(Message::Effacer))),
        );
        widget::column::with_capacity(4)
            .push(espace)
            .push(Self::outils(e, libre))
            .push(cibles)
            .push(fin)
            .spacing(20)
            .into()
    }
}

impl Application for Labo {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Labo";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Labo");
        (Self { core, etat: None, travail: None, erreur: None, confirmer: false }, Self::regarder())
    }

    fn subscription(&self) -> Subscription<Message> {
        // Le Labo peut aussi changer depuis un terminal.
        cosmic::iced::time::every(Duration::from_secs(10)).map(|_| Message::Regarder)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Etat(e) => self.etat = Some(e),
            Message::Regarder => return if self.travail.is_none() { Self::regarder() } else { Task::none() },
            Message::Installer => {
                let maison = std::env::home_dir().unwrap_or_default();
                if let Err(e) = labo::creer_dossier(&maison) {
                    self.erreur = Some(e.to_string());
                    return Task::none();
                }
                return self.faire("Installation du Labo", labo::installer(&maison));
            }
            Message::Outils(i) => {
                if let Some(f) = FAMILLES.get(i) {
                    return self.faire(f.titre, f.installer());
                }
            }
            Message::Internet(oui) => return self.faire("Internet", labo::internet(oui)),
            Message::Cible(i, oui) => {
                if let Some(c) = CIBLES.get(i) {
                    return self.faire(c.titre, if oui { c.demarrer() } else { c.arreter() });
                }
            }
            Message::Voir(i) => {
                if let Some(c) = CIBLES.get(i) {
                    self.erreur = detacher("/usr/bin/xdg-open", [c.adresse()]).err();
                }
            }
            Message::Terminal => {
                self.erreur = detacher("cosmic-term", ["-e", "/usr/local/bin/seda", "labo"]).err();
            }
            Message::Dossier => {
                let maison = std::env::home_dir().unwrap_or_default();
                self.erreur = labo::creer_dossier(&maison)
                    .map_err(|e| e.to_string())
                    .and_then(|()| detacher("/usr/bin/xdg-open", [labo::dossier(&maison)]))
                    .err();
            }
            Message::Effacer if self.confirmer => return self.faire("Effacement", labo::effacer()),
            Message::Effacer => self.confirmer = true,
            Message::Titre(t) => {
                if let Some((titre, ligne)) = &mut self.travail {
                    *titre = t.into();
                    ligne.clear();
                }
            }
            Message::Ligne(l) => {
                if let Some((_, ligne)) = &mut self.travail {
                    *ligne = l;
                }
            }
            Message::Fini(r) => {
                self.travail = None;
                self.erreur = r.err();
                return Self::regarder();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(e) = &self.etat else {
            return widget::container(widget::indeterminate_circular().size(40.0)).center(Length::Fill).into();
        };
        let mut page = widget::column::with_capacity(5).push(entete(
            "applications-science-symbolic",
            "Ton terrain d'entraînement",
            "Un espace pentest isolé, avec ses outils et ses cibles.",
        ));
        page = page.push_maybe(self.erreur.as_deref().map(widget::warning));
        if let Some((titre, ligne)) = &self.travail {
            page = page.push(settings::section().add(
                widget::row::with_capacity(2)
                    .push(widget::indeterminate_circular().size(32.0))
                    .push(textes(titre.as_str(), if ligne.is_empty() { "Ça peut prendre quelques minutes…" } else { ligne.as_str() }))
                    .spacing(14)
                    .align_y(Alignment::Center),
            ));
        }
        page = page.push(if e.installe {
            self.installe(e)
        } else if !e.possible {
            widget::warning("podman ne répond pas : le Labo en a besoin.").into()
        } else if self.travail.is_none() {
            self.accueil()
        } else {
            widget::text::caption("Laisse cette fenêtre ouverte jusqu'à la fin.").into()
        });
        commun::page(page)
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    commun::lancer::<Labo>(860.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lignes_de_podman_et_d_apt() {
        assert_eq!(nettoyer("Copying blob 10%\rCopying blob 90%\r").as_deref(), Some("Copying blob 90%"));
        assert_eq!(nettoyer("\u{1b}[1;32mOK\u{1b}[0m fini").as_deref(), Some("OK fini"));
        assert_eq!(nettoyer("  \r \u{7}"), None);
        assert_eq!(nettoyer(""), None);
        assert_eq!(nettoyer("\u{1b}["), None);
        assert_eq!(nettoyer(&"é".repeat(500)).unwrap().chars().count(), LIGNE);
    }
}
