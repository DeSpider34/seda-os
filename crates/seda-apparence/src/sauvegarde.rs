//! Fenêtre « Sauvegarde » : choisir un disque, suivre la copie, retrouver un ancien fichier.
//! La copie elle-même tourne dans un service : fermer la fenêtre ne l'arrête pas.

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::widget::{self, settings};
use cosmic::{Application, Element, executor};
use seda::sauvegarde::{self as moteur, Disque, Etat, Version};
use std::path::PathBuf;
use std::time::Duration;

use crate::commun::{self, a_part, detacher, entete, majuscule, pastille, textes};

/// Versions montrées d'emblée.
const RECENTES: usize = 6;

enum Page {
    /// Rien de choisi : la liste des disques.
    Disques(Vec<Disque>),
    /// Ce disque a déjà des sauvegardes : en reprendre une, ou en commencer une autre.
    Existantes(Disque, Vec<String>),
    /// Code demandé pour reprendre une sauvegarde.
    Code(Disque, String),
    /// Code à noter, montré avant la première copie ou à la demande.
    Noter(String, bool),
    Suivi,
}

struct Sauvegarde {
    core: Core,
    etat: Option<Etat>,
    page: Page,
    versions: Option<Vec<Version>>,
    toutes: bool,
    /// Travail en cours dans la fenêtre : les boutons attendent.
    occupe: Option<&'static str>,
    message: Option<String>,
    erreur: Option<String>,
    champ: String,
    confirmer: bool,
    /// Un regard est déjà en route : sur une machine lente, ils s'empileraient.
    regarde: bool,
}

type Rendu<T> = Result<T, String>;

#[derive(Clone, Debug)]
enum Message {
    Regarder,
    Rate,
    Vu(Box<Etat>, Vec<Disque>),
    Versions(Rendu<Vec<Version>>),
    Choisir(Disque),
    Existantes(Disque, Rendu<Vec<String>>),
    Commencer(Disque),
    Commence(Rendu<String>),
    Reprendre(String),
    Champ(String),
    Valider,
    Repris(Rendu<()>),
    Retour,
    Note,
    VoirCode,
    CopierCode,
    Maintenant,
    Automatique(bool),
    Ouvrir(usize),
    Ouverte(Rendu<PathBuf>),
    Recuperer(usize),
    Recupere(Rendu<PathBuf>),
    Toutes,
    Ejecter,
    Ejecte(Rendu<()>),
    Fait(Rendu<()>),
    Oublier,
}

fn go(octets: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let g = octets as f64 / 1e9;
    if g >= 1000.0 { format!("{:.1} To", g / 1000.0).replace('.', ",") } else { format!("{g:.0} Go") }
}

impl Sauvegarde {
    fn regarder() -> Task<Message> {
        a_part(
            || {
                let e = moteur::etat();
                let d = if e.choix.is_none() { moteur::disques() } else { Vec::new() };
                (Box::new(e), d)
            },
            |(e, d)| Message::Vu(e, d),
            Message::Rate,
        )
    }

    fn lire_versions() -> Task<Message> {
        a_part(moteur::versions, Message::Versions, Message::Versions(Err("lecture interrompue".into())))
    }

    fn faire<T: Send + 'static>(
        &mut self,
        quoi: &'static str,
        travail: impl FnOnce() -> Rendu<T> + Send + 'static,
        message: impl Fn(Rendu<T>) -> Message + Send + 'static,
    ) -> Task<Message> {
        self.occupe = Some(quoi);
        (self.erreur, self.message, self.confirmer) = (None, None, false);
        let rate = message(Err("ça n'a pas marché, réessaie".into()));
        a_part(travail, message, rate)
    }

    fn fini<T>(&mut self, r: Rendu<T>) -> Option<T> {
        self.occupe = None;
        r.map_err(|e| self.erreur = Some(majuscule(&e))).ok()
    }

    fn libre(&self) -> bool {
        self.occupe.is_none()
    }

    fn disques<'a>(&self, d: &[Disque]) -> Element<'a, Message> {
        let mut s = settings::section().title("Sur quel disque ?");
        if d.is_empty() {
            s = s.add(ligne("drive-harddisk-usb-symbolic", "Branche un disque dur ou une clé USB", "Il apparaîtra ici. Tes fichiers déjà dessus ne seront pas touchés", None));
        }
        for x in d {
            let place = x.libre.map_or(go(x.taille), |l| format!("{} libres sur {}", go(l), go(x.taille)));
            let bouton = widget::button::suggested("Choisir").on_press_maybe(self.libre().then(|| Message::Choisir(x.clone())));
            s = s.add(ligne("drive-harddisk-usb-symbolic", x.nom.clone(), place, Some(bouton.into())));
        }
        let promesses = settings::section()
            .add(ligne("security-high-symbolic", "Chiffrée", "Perdu ou volé, le disque ne dit rien à personne", None))
            .add(ligne("document-open-recent-symbolic", "Avec les anciennes versions", "Un fichier abîmé hier se retrouve comme avant-hier", None))
            .add(ligne("view-refresh-symbolic", "Toute seule", "Chaque heure si le disque est là, ou dès que tu le branches", None));
        widget::column::with_capacity(2).push(s).push(promesses).spacing(20).into()
    }

    fn existantes<'a>(&self, d: &Disque, noms: &[String]) -> Element<'a, Message> {
        let mut s = settings::section().title("Ce disque a déjà une sauvegarde");
        for n in noms {
            let b = widget::button::suggested("Reprendre").on_press_maybe(self.libre().then(|| Message::Reprendre(n.clone())));
            s = s.add(ligne("drive-harddisk-usb-symbolic", n.clone(), "Il te faudra son code de secours", Some(b.into())));
        }
        let b = widget::button::standard("Commencer").on_press_maybe(self.libre().then(|| Message::Commencer(d.clone())));
        s = s.add(ligne("list-add-symbolic", "Une nouvelle sauvegarde", "À côté des autres, sans y toucher", Some(b.into())));
        widget::column::with_capacity(2).push(s).push(widget::button::standard("Retour").on_press(Message::Retour)).spacing(16).into()
    }

    fn demander_code<'a>(&'a self, nom: &'a str) -> Element<'a, Message> {
        let pret = moteur::lire_code(&self.champ).is_some() && self.libre();
        widget::column::with_capacity(4)
            .push(widget::text::title4(format!("Code de secours de « {nom} »")))
            .push(widget::text::body("Six groupes de cinq signes. Majuscules, espaces et tirets n'ont pas d'importance."))
            .push(
                widget::text_input("ABCDE-FGHJK-…", &self.champ)
                    .on_input(Message::Champ)
                    .on_submit_maybe(pret.then_some(|_| Message::Valider))
                    .font(cosmic::font::mono()),
            )
            .push(
                widget::row::with_capacity(2)
                    .push(widget::button::standard("Retour").on_press(Message::Retour))
                    .push(widget::button::suggested("Ouvrir la sauvegarde").on_press_maybe(pret.then_some(Message::Valider)))
                    .spacing(10),
            )
            .spacing(14)
            .into()
    }

    fn noter<'a>(code: &'a str, premiere: bool) -> Element<'a, Message> {
        let (haut, bas) = code.split_at_checked(18).unwrap_or((code, ""));
        let cadre = widget::container(
            widget::column::with_capacity(2)
                .push(widget::text::title2(haut.trim_end_matches('-')).font(cosmic::font::mono()))
                .push(widget::text::title2(bas.trim_start_matches('-')).font(cosmic::font::mono()))
                .spacing(6)
                .align_x(Alignment::Center),
        )
        .class(cosmic::theme::Container::Card)
        .padding(28)
        .center_x(Length::Fill);
        let suite = if premiere { "Je l'ai noté, commencer" } else { "Terminé" };
        widget::column::with_capacity(4)
            .push(widget::text::title4("Ton code de secours"))
            .push(widget::text::body(
                "Note-le sur papier, ou dans ton gestionnaire de mots de passe. Si cet ordinateur est perdu, c'est le \
                 seul moyen d'ouvrir ta sauvegarde. Personne ne peut le retrouver pour toi.",
            ))
            .push(cadre)
            .push(
                widget::row::with_capacity(2)
                    .push(widget::button::standard("Copier").on_press(Message::CopierCode))
                    .push(widget::button::suggested(suite).on_press(Message::Note))
                    .spacing(10),
            )
            .spacing(16)
            .into()
    }

    fn suivi<'a>(&'a self, e: &'a Etat) -> Element<'a, Message> {
        let disque = e.choix.as_ref().map_or("", |c| c.nom.as_str());
        let mut haut = settings::section();
        if let Some(a) = &e.en_cours {
            haut = haut.add(
                widget::column::with_capacity(3)
                    .push(widget::text::heading("Copie en cours"))
                    .push(widget::determinate_linear(a.part).width(Length::Fill))
                    .push(widget::text::caption(if a.detail.is_empty() { "Ouverture du disque" } else { a.detail.as_str() }))
                    .spacing(10),
            );
        } else {
            let (icone, titre) = match (&e.erreur, e.derniere) {
                (Some(_), _) => ("dialog-warning-symbolic", String::from("La dernière copie n'a pas marché")),
                (None, Some(q)) => ("object-select-symbolic", format!("À l'abri, {}", moteur::il_y_a(q))),
                (None, None) => ("dialog-information-symbolic", "Pas encore de copie".into()),
            };
            let detail = match &e.erreur {
                Some(x) => majuscule(x),
                None if e.branche => format!("Sur « {disque} »"),
                None => format!("« {disque} » n'est pas branché"),
            };
            let b = widget::button::suggested("Sauvegarder").on_press_maybe((e.branche && self.libre()).then_some(Message::Maintenant));
            haut = haut.add(ligne(icone, titre, detail, Some(b.into())));
        }
        haut = haut.add(
            settings::item::builder("Automatique")
                .description("Chaque heure, et dès que le disque est branché")
                .toggler(e.automatique, Message::Automatique),
        );
        if e.branche {
            haut = haut.add(
                settings::item::builder("Débrancher le disque")
                    .description("Éjecte-le d'abord : rien ne sera perdu")
                    .control(widget::button::standard("Éjecter").on_press_maybe((e.en_cours.is_none() && self.libre()).then_some(Message::Ejecter))),
            );
        }
        let fin = settings::section()
            .add(
                settings::item::builder("Code de secours")
                    .description("Il ouvre ta sauvegarde depuis n'importe quel ordinateur")
                    .control(widget::button::standard("Voir").on_press(Message::VoirCode)),
            )
            .add(
                settings::item::builder("Changer de disque")
                    .description("Ce qui est déjà sauvegardé reste dessus")
                    .control(
                        if self.confirmer { widget::button::destructive("Oui, ne plus utiliser ce disque") } else { widget::button::standard("Changer") }
                            .on_press_maybe((e.en_cours.is_none() && self.libre()).then_some(Message::Oublier)),
                    ),
            );
        widget::column::with_capacity(3).push(haut).push(self.anciennes(e)).push(fin).spacing(20).into()
    }

    fn anciennes<'a>(&'a self, e: &Etat) -> Element<'a, Message> {
        let mut s = settings::section().title("Retrouver un fichier");
        match &self.versions {
            _ if !e.branche => s = s.add(widget::text::body("Branche le disque pour voir les anciennes versions.")),
            None => s = s.add(widget::text::body("Lecture des versions…")),
            Some(v) if v.is_empty() => s = s.add(widget::text::body("La première version apparaîtra ici.")),
            Some(v) => {
                let montrees = if self.toutes { v.len() } else { RECENTES.min(v.len()) };
                let libre = self.libre() && e.en_cours.is_none();
                for (i, x) in v.iter().take(montrees).enumerate() {
                    let boutons = widget::row::with_capacity(2)
                        .push(widget::button::text("Tout récupérer").on_press_maybe(libre.then_some(Message::Recuperer(i))))
                        .push(widget::button::standard("Ouvrir").on_press_maybe(self.libre().then_some(Message::Ouvrir(i))))
                        .spacing(6);
                    s = s.add(settings::item(x.quand.as_str(), boutons));
                }
                if montrees < v.len() {
                    s = s.add(widget::button::text(format!("Voir les {} versions", v.len())).on_press(Message::Toutes));
                }
            }
        }
        widget::column::with_capacity(2)
            .push(s)
            .push(widget::text::caption(
                "« Ouvrir » montre tes fichiers tels qu'ils étaient : copie ce qu'il te faut. « Tout récupérer » les remet dans un nouveau dossier.",
            ))
            .spacing(8)
            .into()
    }
}

fn ligne<'a>(
    icone: &'static str,
    titre: impl Into<std::borrow::Cow<'a, str>>,
    detail: impl Into<std::borrow::Cow<'a, str>>,
    bouton: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    widget::row::with_capacity(3)
        .push(pastille(icone, 36.0))
        .push(textes(titre, detail))
        .push_maybe(bouton)
        .spacing(14)
        .align_y(Alignment::Center)
        .into()
}

impl Application for Sauvegarde {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Sauvegarde";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Sauvegarde");
        let s = Self {
            core,
            etat: None,
            page: Page::Disques(Vec::new()),
            versions: None,
            toutes: false,
            occupe: None,
            message: None,
            erreur: None,
            champ: String::new(),
            confirmer: false,
            regarde: true,
        };
        (s, Self::regarder())
    }

    fn subscription(&self) -> Subscription<Message> {
        // Suivre la copie de près, sinon regarder juste assez souvent pour voir un disque arriver.
        let actif = self.etat.as_ref().is_some_and(|e| e.en_cours.is_some());
        cosmic::iced::time::every(Duration::from_millis(if actif { 1000 } else { 2000 })).map(|_| Message::Regarder)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Regarder => {
                if self.libre() && !self.regarde {
                    self.regarde = true;
                    return Self::regarder();
                }
            }
            Message::Rate => self.regarde = false,
            Message::Vu(e, disques) => {
                self.regarde = false;
                let avant = self.etat.replace(*e);
                let e = self.etat.as_ref();
                let choisi = e.is_some_and(|e| e.choix.is_some());
                match &self.page {
                    Page::Disques(_) if choisi => self.page = Page::Suivi,
                    Page::Disques(d) if *d != disques => self.page = Page::Disques(disques),
                    Page::Suivi if !choisi => self.page = Page::Disques(disques),
                    _ => {}
                }
                // Une copie vient de finir, ou le disque d'arriver : la liste a changé.
                let nouvelle = |e: &Etat| (e.derniere, e.branche, e.en_cours.is_some());
                if let Some(e) = e.filter(|e| e.branche && e.en_cours.is_none() && choisi)
                    && (self.versions.is_none() || avant.is_none_or(|a| nouvelle(&a) != nouvelle(e)))
                {
                    return Self::lire_versions();
                }
            }
            // Un échec garde l'ancienne liste. S'il n'y en a pas, le prochain regard réessaie.
            Message::Versions(r) => {
                if let Ok(v) = r {
                    self.versions = Some(v);
                }
            }
            Message::Choisir(d) => {
                return self.faire("Ouverture du disque", {
                    let d = d.clone();
                    move || moteur::regarder_disque(&d)
                }, move |r| Message::Existantes(d.clone(), r));
            }
            Message::Existantes(d, r) => match self.fini(r) {
                Some(v) if v.is_empty() => return self.update(Message::Commencer(d)),
                Some(v) => self.page = Page::Existantes(d, v),
                None => {}
            },
            Message::Commencer(d) => return self.faire("Préparation du disque", move || moteur::commencer(&d), Message::Commence),
            Message::Commence(r) => {
                if let Some(code) = self.fini(r) {
                    self.page = Page::Noter(code, true);
                }
            }
            Message::Reprendre(nom) => {
                self.champ.clear();
                if let Page::Existantes(d, _) = &self.page {
                    self.page = Page::Code(d.clone(), nom);
                }
            }
            Message::Champ(t) => self.champ = t.chars().take(60).collect(),
            Message::Valider => {
                if let Page::Code(d, nom) = &self.page {
                    let (d, nom, code) = (d.clone(), nom.clone(), self.champ.clone());
                    return self.faire("Ouverture de la sauvegarde", move || moteur::reprendre(&d, &nom, &code), Message::Repris);
                }
            }
            Message::Repris(r) => {
                if self.fini(r).is_some() {
                    self.champ.clear();
                    self.versions = None;
                    self.page = Page::Suivi;
                    // Ce que l'on savait date d'avant : un rond, le temps de regarder.
                    self.etat = None;
                    return self.faire("Réglage", || moteur::choisir_automatique(true), Message::Fait);
                }
            }
            Message::Retour => {
                self.erreur = None;
                self.page = Page::Disques(Vec::new());
                return Self::regarder();
            }
            Message::Note => {
                let premiere = matches!(self.page, Page::Noter(_, true));
                self.page = Page::Suivi;
                if premiere {
                    self.versions = None;
                    self.etat = None;
                    // La première copie part, même si l'automatique ne s'active pas.
                    let travail = || {
                        let auto = moteur::choisir_automatique(true);
                        moteur::lancer().and(auto)
                    };
                    return self.faire("Démarrage", travail, Message::Fait);
                }
                return Self::regarder();
            }
            Message::VoirCode => match moteur::code() {
                Some(c) => self.page = Page::Noter(c, false),
                None => self.erreur = Some("Le code est illisible sur cet ordinateur.".into()),
            },
            Message::CopierCode => {
                if let Page::Noter(c, _) = &self.page {
                    return cosmic::iced::clipboard::write(c.clone());
                }
            }
            Message::Maintenant => return self.faire("Démarrage", moteur::lancer, Message::Fait),
            Message::Fait(r) => {
                self.fini(r);
                return Self::regarder();
            }
            Message::Automatique(oui) => {
                if let Some(e) = &mut self.etat {
                    e.automatique = oui;
                }
                return self.faire("Réglage", move || moteur::choisir_automatique(oui), Message::Fait);
            }
            Message::Ouvrir(i) => {
                if let Some(v) = self.versions.as_ref().and_then(|v| v.get(i)).cloned() {
                    return self.faire("Ouverture de cette version", move || moteur::ouvrir_version(&v), Message::Ouverte);
                }
            }
            Message::Ouverte(r) => {
                if let Some(p) = self.fini(r) {
                    self.erreur = detacher("/usr/bin/xdg-open", [p]).err();
                }
            }
            Message::Recuperer(i) => {
                if let Some(v) = self.versions.as_ref().and_then(|v| v.get(i)).cloned() {
                    return self.faire("Récupération. Ça peut être long", move || moteur::tout_recuperer(&v), Message::Recupere);
                }
            }
            Message::Recupere(r) => {
                if let Some(p) = self.fini(r) {
                    self.message = Some(format!("Tout est dans « {} ».", p.file_name().unwrap_or_default().to_string_lossy()));
                    self.erreur = detacher("/usr/bin/xdg-open", [p]).err();
                }
            }
            Message::Toutes => self.toutes = true,
            Message::Ejecter => return self.faire("Fermeture du disque", moteur::ejecter, Message::Ejecte),
            Message::Ejecte(r) => {
                if self.fini(r).is_some() {
                    self.message = Some("Tu peux débrancher le disque.".into());
                }
                return Self::regarder();
            }
            Message::Oublier if self.confirmer => {
                self.confirmer = false;
                self.versions = None;
                return self.faire("Un instant", moteur::oublier, Message::Fait);
            }
            Message::Oublier => self.confirmer = true,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(e) = &self.etat else {
            return widget::container(widget::indeterminate_circular().size(40.0)).center(Length::Fill).into();
        };
        let mut page = widget::column::with_capacity(5).push(entete(
            "drive-harddisk-usb-symbolic",
            "Tes fichiers, à l'abri",
            "Une copie chiffrée sur un disque, avec les anciennes versions.",
        ));
        page = page.push_maybe(self.erreur.as_deref().map(widget::warning));
        if let Some(m) = &self.message {
            page = page.push(settings::section().add(ligne("object-select-symbolic", m.as_str(), "", None)));
        }
        if let Some(quoi) = self.occupe {
            page = page.push(settings::section().add(
                widget::row::with_capacity(2)
                    .push(widget::indeterminate_circular().size(28.0))
                    .push(widget::text::body(quoi))
                    .spacing(14)
                    .align_y(Alignment::Center),
            ));
        }
        commun::page(page.push(match &self.page {
            Page::Disques(d) => self.disques(d),
            Page::Existantes(d, v) => self.existantes(d, v),
            Page::Code(_, nom) => self.demander_code(nom),
            Page::Noter(c, premiere) => Self::noter(c, *premiere),
            Page::Suivi => self.suivi(e),
        }))
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    commun::lancer::<Sauvegarde>(800.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles_lisibles() {
        assert_eq!(go(1_000_170_586_112), "1,0 To");
        assert_eq!(go(32_000_000_000), "32 Go");
        assert_eq!(majuscule("élan"), "Élan");
        assert_eq!(majuscule(""), "");
    }
}
