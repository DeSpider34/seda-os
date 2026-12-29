//! Fenêtre « Bulle » : ouvrir un lien, un fichier ou un terminal dans un espace jetable.

use cosmic::app::{Core, Task};
use cosmic::dialog::file_chooser;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use std::ffi::OsString;
use std::path::PathBuf;

use crate::commun::{self, detacher, entete, pastille, textes};

const BULLE: &str = "/usr/local/bin/seda-bulle";

struct Bulle {
    core: Core,
    lien: String,
    reseau: bool,
    erreur: Option<String>,
}

#[derive(Clone, Debug)]
enum Message {
    Lien(String),
    Coller(Option<String>),
    DemanderCollage,
    OuvrirLien,
    Choisir,
    Fichier(Option<PathBuf>),
    Reseau(bool),
    Terminal,
}

/// Nom affichable d'un lien : assez pour voir où l'on va.
fn ressemble_a_un_lien(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && t.contains('.') && !t.contains(char::is_whitespace)
}

impl Bulle {
    fn ouvrir(&mut self, arguments: Vec<OsString>) {
        self.erreur = detacher(BULLE, arguments).err();
    }

    fn avec_reseau(&self) -> OsString {
        if self.reseau { "--reseau" } else { "--sans-reseau" }.into()
    }
}

impl Application for Bulle {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Bulle";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Bulle");
        (Self { core, lien: String::new(), reseau: false, erreur: None }, Task::none())
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Lien(l) => self.lien = l.chars().filter(|c| !c.is_control()).take(8192).collect(),
            Message::DemanderCollage => {
                return cosmic::iced::clipboard::read().map(|t| cosmic::Action::App(Message::Coller(t)));
            }
            Message::Coller(t) => {
                if let Some(t) = t {
                    return self.update(Message::Lien(t.trim().into()));
                }
            }
            Message::OuvrirLien => {
                if ressemble_a_un_lien(&self.lien) {
                    // Un lien n'a de sens qu'avec Internet.
                    self.ouvrir(vec!["--reseau".into(), self.lien.trim().into()]);
                }
            }
            Message::Choisir => {
                return cosmic::task::future(async {
                    let choix = file_chooser::open::Dialog::new().title("Fichier à ouvrir dans une bulle").open_file().await;
                    Message::Fichier(choix.ok().and_then(|r| r.url().to_file_path().ok()))
                });
            }
            Message::Fichier(f) => {
                if let Some(f) = f {
                    self.ouvrir(vec![self.avec_reseau(), f.into()]);
                }
            }
            Message::Reseau(oui) => self.reseau = oui,
            Message::Terminal => self.ouvrir(vec![self.avec_reseau(), "--terminal".into()]),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let champ = widget::text_input("Colle un lien douteux", &self.lien)
            .on_input(Message::Lien)
            .on_submit(|_| Message::OuvrirLien)
            .width(Length::Fill);
        let bon = ressemble_a_un_lien(&self.lien);
        let bouton: Element<'_, Message> = if self.lien.is_empty() {
            widget::button::standard("Coller").on_press(Message::DemanderCollage).into()
        } else {
            widget::button::suggested("Ouvrir").on_press_maybe(bon.then_some(Message::OuvrirLien)).into()
        };
        let lien = settings::section()
            .title("Un lien")
            .add(widget::row::with_capacity(2).push(champ).push(bouton).spacing(10).align_y(Alignment::Center));
        let fichier = settings::section()
            .title("Un fichier")
            .add(settings::item::builder("Document, image, vidéo ou programme")
                .description("Dans Fichiers, un clic droit fait la même chose")
                .control(widget::button::suggested("Choisir…").on_press(Message::Choisir)))
            .add(settings::item::builder("Terminal jetable")
                .description("Pour essayer une commande ou un script sans risque")
                .control(widget::button::standard("Ouvrir").on_press(Message::Terminal)))
            .add(settings::item::builder("Donner Internet")
                .description("Coupé d'origine : un fichier piégé ne peut alors prévenir personne")
                .toggler(self.reseau, Message::Reseau));
        let ligne = |icone, titre: &'static str, detail: &'static str| {
            widget::row::with_capacity(2).push(pastille(icone, 36.0)).push(textes(titre, detail)).spacing(14).align_y(Alignment::Center)
        };
        let promesses = settings::section()
            .title("Dans une bulle")
            .add(ligne("folder-symbolic", "Tes fichiers n'existent pas", "Ni tes documents, ni tes mots de passe, ni l'historique du navigateur"))
            .add(ligne("network-wired-symbolic", "Ton réseau est invisible", "Box, imprimante, NAS et autres PC sont hors d'atteinte"))
            .add(ligne("user-trash-symbolic", "Tout disparaît à la fermeture", "Ce qui y est téléchargé aussi"));
        commun::page(
            widget::column::with_capacity(5)
                .push(entete("security-high-symbolic", "Un doute ? Ouvre-le ici", "Un espace à part, qui s'efface quand tu le fermes."))
                .push_maybe(self.erreur.as_deref().map(widget::warning))
                .push(lien)
                .push(fichier)
                .push(promesses),
        )
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    commun::lancer::<Bulle>(800.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lien_plausible() {
        assert!(ressemble_a_un_lien(" exemple.fr/x "));
        for x in ["", " ", "bonjour", "deux mots.fr"] {
            assert!(!ressemble_a_un_lien(x), "{x}");
        }
    }
}
