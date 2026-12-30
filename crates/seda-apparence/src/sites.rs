//! Fenêtre « Sites en applis » : ajouter un site au lanceur, ou le retirer.

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use seda::sites::{self, Decouverte, IDEES, Site};

use crate::commun::{self, a_part, detacher, entete, textes};

struct Sites {
    core: Core,
    liste: Vec<Site>,
    adresse: String,
    nom: String,
    trouve: Option<Decouverte>,
    cherche: bool,
    erreur: Option<String>,
    /// Le retrait se confirme d'un deuxième clic.
    confirmer: Option<String>,
}

#[derive(Clone, Debug)]
enum Message {
    Adresse(String),
    Nom(String),
    Chercher,
    Idee(usize),
    Trouve(Result<Decouverte, String>),
    Ajouter,
    Annuler,
    Ouvrir(String),
    Retirer(String),
}

impl Sites {
    fn chercher(&mut self, adresse: String) -> Task<Message> {
        self.cherche = true;
        self.erreur = None;
        a_part(move || sites::decouvrir(&adresse), Message::Trouve, Message::Trouve(Err("recherche interrompue".into())))
    }

    fn image<'a>(s: &Site) -> Element<'a, Message> {
        let h = if s.icone.extension().is_some_and(|e| e == "svg") {
            widget::icon::from_path(s.icone.clone())
        } else {
            widget::icon::from_raster_bytes(std::fs::read(&s.icone).unwrap_or_default())
        };
        h.icon().size(36).into()
    }

    fn formulaire(&self) -> Element<'_, Message> {
        if let Some(d) = &self.trouve {
            return widget::column::with_capacity(3)
                .push(widget::text::heading("Comment l'appeler ?"))
                .push(widget::text_input("Nom", &self.nom).on_input(Message::Nom).on_submit(|_| Message::Ajouter))
                .push(
                    widget::row::with_capacity(3)
                        .push(widget::text::caption(d.adresse.as_str()).width(Length::Fill))
                        .push(widget::button::standard("Annuler").on_press(Message::Annuler))
                        .push(widget::button::suggested("Ajouter").on_press(Message::Ajouter))
                        .spacing(10)
                        .align_y(Alignment::Center),
                )
                .spacing(12)
                .into();
        }
        let pret = !self.cherche && sites::adresse(&self.adresse).is_some();
        let bouton = widget::button::suggested(if self.cherche { "Je regarde…" } else { "Continuer" });
        widget::row::with_capacity(2)
            .push(
                widget::text_input("Adresse d'un site, par exemple notion.so", &self.adresse)
                    .on_input(Message::Adresse)
                    .on_submit_maybe(pret.then_some(|_| Message::Chercher)),
            )
            .push(bouton.on_press_maybe(pret.then_some(Message::Chercher)))
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    }

    fn idees(&self) -> Element<'_, Message> {
        let boutons = IDEES
            .iter()
            .enumerate()
            .filter(|(_, (_, adresse))| !self.liste.iter().any(|s| s.adresse == *adresse))
            .map(|(i, (nom, _))| widget::button::standard(*nom).on_press_maybe((!self.cherche).then_some(Message::Idee(i))).into())
            .collect();
        let r = widget::flex_row(boutons).column_spacing(8).row_spacing(8);
        widget::column::with_capacity(2).push(widget::text::heading("Ou choisis")).push(r).spacing(10).into()
    }

    fn ajoutes(&self) -> Element<'_, Message> {
        let mut s = settings::section().title("Tes sites");
        for x in &self.liste {
            let retirer = if self.confirmer.as_deref() == Some(&x.id) {
                widget::button::destructive("Oui, et ses comptes")
            } else {
                widget::button::text("Retirer")
            };
            s = s.add(
                widget::row::with_capacity(4)
                    .push(Self::image(x))
                    .push(textes(x.nom.as_str(), x.adresse.as_str()))
                    .push(retirer.on_press(Message::Retirer(x.id.clone())))
                    .push(widget::button::standard("Ouvrir").on_press(Message::Ouvrir(x.id.clone())))
                    .spacing(12)
                    .align_y(Alignment::Center),
            );
        }
        s.into()
    }
}

impl Application for Sites {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Sites";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Sites en applis");
        let s = Self {
            core,
            liste: sites::liste(),
            adresse: String::new(),
            nom: String::new(),
            trouve: None,
            cherche: false,
            erreur: None,
            confirmer: None,
        };
        (s, Task::none())
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if !matches!(message, Message::Retirer(_)) {
            self.confirmer = None;
        }
        match message {
            Message::Adresse(a) => self.adresse = a,
            Message::Nom(n) => self.nom = n.chars().take(48).collect(),
            Message::Chercher => return self.chercher(self.adresse.clone()),
            Message::Idee(i) => {
                if let Some((nom, a)) = IDEES.get(i) {
                    self.nom = (*nom).into();
                    return self.chercher((*a).into());
                }
            }
            Message::Trouve(r) => {
                self.cherche = false;
                match r {
                    Ok(d) => {
                        // Une idée a déjà son nom, et n'a rien à demander de plus.
                        if IDEES.iter().any(|(n, a)| *n == self.nom && *a == d.adresse) {
                            self.trouve = Some(d);
                            return self.update(Message::Ajouter);
                        }
                        self.nom.clone_from(&d.nom);
                        self.trouve = Some(d);
                    }
                    Err(e) => self.erreur = Some(e),
                }
            }
            Message::Ajouter => {
                if let Some(d) = self.trouve.take() {
                    self.erreur = sites::ajouter(&d, &self.nom).err();
                    self.liste = sites::liste();
                    self.adresse.clear();
                    self.nom.clear();
                }
            }
            Message::Annuler => {
                self.trouve = None;
                self.nom.clear();
            }
            Message::Ouvrir(id) => {
                // Essayé ici aussi : l'erreur se lit dans la fenêtre.
                self.erreur = sites::ouvrir(&id).and_then(|_| detacher("/usr/local/bin/seda", ["site", &id])).err();
            }
            Message::Retirer(id) if self.confirmer.as_ref() == Some(&id) => {
                self.confirmer = None;
                self.erreur = sites::retirer(&id).err();
                self.liste = sites::liste();
            }
            Message::Retirer(id) => self.confirmer = Some(id),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let mut page = widget::column::with_capacity(6).push(entete(
            "web-browser-symbolic",
            "Tes sites, comme des applis",
            "Leur icône, leur fenêtre, et une place dans le lanceur et l'Orbe.",
        ));
        page = page.push_maybe(self.erreur.as_deref().map(|e| widget::warning(commun::majuscule(e)))).push(self.formulaire());
        if self.trouve.is_none() {
            page = page.push(self.idees());
        }
        if !self.liste.is_empty() {
            page = page.push(self.ajoutes());
        }
        page = page.push(widget::text::caption(
            "Chaque site a ses propres comptes, séparés de Firefox : connecte-toi une fois dans sa fenêtre. Ctrl+L montre son adresse.",
        ));
        commun::page(page)
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    commun::lancer::<Sites>(620.0)
}
