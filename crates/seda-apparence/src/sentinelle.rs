//! Fenêtre « Sentinelle » : quelle appli parle à quel serveur, et couper d'un clic.

use cosmic::app::{Core, Task};
use cosmic::desktop::{self, IconSourceExt, fde};
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::widget::{self, icon, settings};
use cosmic::{Application, Element, executor};
use seda_sentinelle::connexions::{self, Lieu, Serveur, Source};
use seda_sentinelle::{applis, changer, coupees, noms};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;

use crate::commun::{self, a_part, entete, textes};

/// Serveurs montrés pour une appli, au plus. Un navigateur en a vite une centaine.
const MONTRES: usize = 40;

/// Un serveur, prêt à afficher. Plusieurs adresses du même nom n'en font qu'un.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Contact {
    // L'ordre des champs est celui de l'affichage : d'abord ce qui a un nom, et loin d'ici.
    local: bool,
    /// Pas de nom connu, seulement une adresse.
    anonyme: bool,
    nom: String,
    /// Le contenu passe en clair.
    clair: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Tour {
    contacts: BTreeMap<Source, BTreeSet<Contact>>,
    /// `Err` si le service ne répond pas : on montre, mais on ne peut pas couper.
    coupees: Result<BTreeSet<String>, ()>,
}

#[derive(Clone, Debug)]
struct Visage {
    nom: String,
    icone: icon::Handle,
}

struct Sentinelle {
    core: Core,
    visages: HashMap<String, Visage>,
    tour: Option<Tour>,
    ouvertes: BTreeSet<Source>,
    erreur: Option<String>,
}

#[derive(Clone, Debug)]
enum Message {
    Visages(HashMap<String, Visage>),
    Tour(Option<Tour>),
    Regarder,
    Deplier(Source),
    Reseau(String, bool),
    Fait(Result<(), String>),
}

fn contact(s: &Serveur, noms: &HashMap<std::net::IpAddr, String>) -> Contact {
    Contact {
        anonyme: !noms.contains_key(&s.ip),
        nom: noms.get(&s.ip).cloned().unwrap_or_else(|| s.ip.to_string()),
        local: s.lieu() == Lieu::Local,
        clair: s.en_clair(),
    }
}

/// Pour dessiner la fenêtre sans réseau, seulement dans les versions d'essai.
#[cfg(debug_assertions)]
fn exemple() -> Tour {
    let c = |l: &[(&str, bool, bool)]| {
        l.iter().map(|(n, local, clair)| Contact { nom: (*n).into(), local: *local, clair: *clair, anonyme: false }).collect()
    };
    Tour {
        contacts: BTreeMap::from([
            (Source::Appli("firefox".into()), c(&[
                ("github.com", false, false), ("fonts.gstatic.com", false, false), ("doc.rust-lang.org", false, false),
                ("vieux-site.example", false, true), ("192.168.1.1", true, true),
            ])),
            (Source::Appli("messagerie".into()), c(&[("gateway.messagerie.example", false, false)])),
            (Source::Appli("com.system76.CosmicStore".into()), c(&[("dl.flathub.org", false, false)])),
            (Source::Programme("ssh".into()), c(&[("serveur.maison", true, false)])),
        ]),
        coupees: Ok(BTreeSet::from(["com.system76.CosmicPlayer".into()])),
    }
}

fn faire_le_tour() -> Tour {
    #[cfg(debug_assertions)]
    if std::env::var_os("SEDA_DEMO").is_some() {
        return exemple();
    }
    let uid = rustix::process::getuid().as_raw();
    let v = connexions::examiner(Path::new("/proc"), uid);
    let ips: BTreeSet<_> = v.values().flatten().map(|s| s.ip).collect();
    let noms = noms(&ips.into_iter().collect::<Vec<_>>());
    Tour {
        contacts: v.into_iter().map(|(s, l)| (s, l.iter().map(|x| contact(x, &noms)).collect())).collect(),
        coupees: coupees().map_err(|_| ()),
    }
}

fn lire_visages() -> HashMap<String, Visage> {
    let langues = fde::get_languages_from_env();
    let mut v = HashMap::new();
    for e in desktop::load_applications(&langues, true, None) {
        let visage = Visage { nom: e.name.clone(), icone: e.icon.as_cosmic_icon() };
        v.entry(applis::cle(&e.id)).or_insert(visage);
    }
    v
}

/// Résumé d'une ligne : les premiers noms, puis combien d'autres.
fn resume(contacts: &BTreeSet<Contact>) -> String {
    let mut noms: Vec<&str> = contacts.iter().map(|c| c.nom.as_str()).collect();
    noms.dedup();
    match noms.as_slice() {
        [] => "Silencieuse en ce moment".into(),
        [a] => (*a).into(),
        [a, b] => format!("{a}, {b}"),
        [a, b, reste @ ..] => format!("{a}, {b} et {} autre{}", reste.len(), if reste.len() > 1 { "s" } else { "" }),
    }
}

impl Sentinelle {
    fn regarder() -> Task<Message> {
        a_part(faire_le_tour, |t| Message::Tour(Some(t)), Message::Tour(None))
    }

    fn visage(&self, s: &Source) -> (String, icon::Handle) {
        let ordinaire = || icon::from_name("utilities-terminal-symbolic").size(32).handle();
        match s {
            Source::Appli(cle) => self
                .visages
                .get(cle)
                .map_or_else(|| (cle.clone(), ordinaire()), |v| (v.nom.clone(), v.icone.clone())),
            Source::Programme(nom) => (nom.clone(), ordinaire()),
        }
    }

    fn ligne<'a>(&'a self, s: &Source, contacts: &'a BTreeSet<Contact>, coupee: Option<bool>) -> Element<'a, Message> {
        let (nom, icone) = self.visage(s);
        let detail = match (s, coupee) {
            (_, Some(true)) => "Coupée d'Internet".into(),
            (Source::Programme(_), _) => format!("Hors du bureau. {}", resume(contacts)),
            _ => resume(contacts),
        };
        let ouverte = self.ouvertes.contains(s) && !contacts.is_empty();
        let fleche = if ouverte { "go-up-symbolic" } else { "go-down-symbolic" };
        let deplier = widget::button::icon(icon::from_name(fleche).size(16))
            .on_press_maybe((!contacts.is_empty()).then(|| Message::Deplier(s.clone())));
        let bouton = match (s, coupee) {
            (Source::Appli(cle), Some(c)) => {
                let cle = cle.clone();
                Some(widget::toggler(!c).on_toggle(move |oui| Message::Reseau(cle.clone(), !oui)))
            }
            _ => None,
        };
        let tete = widget::row::with_capacity(4)
            .push(widget::icon(icone).size(36))
            .push(textes(nom, detail))
            .push(deplier)
            .push_maybe(bouton)
            .spacing(14)
            .align_y(Alignment::Center);
        if !ouverte {
            return tete.into();
        }
        let mut liste = widget::column::with_capacity(MONTRES + 1).spacing(6).padding([8, 0, 4, 50]);
        for c in contacts.iter().take(MONTRES) {
            let mut l = widget::row::with_capacity(3).spacing(10).align_y(Alignment::Center);
            l = l.push(widget::text::body(c.nom.as_str()).width(Length::Fill));
            if c.local {
                l = l.push(widget::text::caption("chez toi"));
            }
            if c.clair {
                l = l.push(widget::text::caption("non chiffré").class(cosmic::theme::Text::Custom(|t| {
                    cosmic::iced::widget::text::Style { color: Some(t.cosmic().warning_color().into()), ..Default::default() }
                })));
            }
            liste = liste.push(l);
        }
        if contacts.len() > MONTRES {
            liste = liste.push(widget::text::caption(format!("et {} autres", contacts.len() - MONTRES)));
        }
        widget::column::with_capacity(2).push(tete).push(liste).into()
    }
}

impl Application for Sentinelle {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Sentinelle";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.window.header_title = String::from("Sentinelle");
        let fenetre = Self { core, visages: HashMap::new(), tour: None, ouvertes: BTreeSet::new(), erreur: None };
        let visages = a_part(lire_visages, Message::Visages, Message::Visages(HashMap::new()));
        (fenetre, Task::batch([visages, Self::regarder()]))
    }

    fn subscription(&self) -> Subscription<Message> {
        cosmic::iced::time::every(Duration::from_secs(2)).map(|_| Message::Regarder)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Visages(v) => self.visages = v,
            Message::Tour(Some(t)) => self.tour = Some(t),
            Message::Tour(None) => {}
            Message::Regarder => return Self::regarder(),
            Message::Deplier(s) => {
                if !self.ouvertes.remove(&s) {
                    self.ouvertes.insert(s);
                }
            }
            Message::Reseau(cle, coupee) => {
                // Le bouton répond tout de suite. Le prochain tour dira la vérité.
                if let Some(Ok(c)) = self.tour.as_mut().map(|t| &mut t.coupees) {
                    if coupee { c.insert(cle.clone()) } else { c.remove(&cle) };
                }
                return a_part(
                    move || changer(&cle, coupee).map_err(|e| e.to_string()),
                    Message::Fait,
                    Message::Fait(Err("La demande n'a pas abouti.".into())),
                );
            }
            Message::Fait(r) => {
                self.erreur = r.err();
                return Self::regarder();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        static VIDE: BTreeSet<Contact> = BTreeSet::new();
        let Some(tour) = &self.tour else {
            return widget::container(widget::indeterminate_circular().size(40.0)).center(Length::Fill).into();
        };
        let coupee = |s: &Source| match (s, &tour.coupees) {
            (Source::Appli(c), Ok(v)) => Some(v.contains(c)),
            _ => None,
        };
        // Une appli coupée reste dans la liste, même fermée : sinon, comment la rendre ?
        let mut tout: Vec<(Source, &BTreeSet<Contact>)> = tour.contacts.iter().map(|(s, c)| (s.clone(), c)).collect();
        for c in tour.coupees.iter().flatten() {
            let s = Source::Appli(c.clone());
            if !tour.contacts.contains_key(&s) {
                tout.push((s, &VIDE));
            }
        }
        tout.sort_by_key(|(s, _)| (matches!(s, Source::Programme(_)), self.visage(s).0.to_lowercase()));
        let actives = tour.contacts.len();
        let titre = match actives {
            0 => "Aucune appli sur le réseau".into(),
            1 => "1 appli parle en ce moment".into(),
            n => format!("{n} applis parlent en ce moment"),
        };
        let mut section = settings::section();
        for (s, contacts) in &tout {
            section = section.add(self.ligne(s, contacts, coupee(s)));
        }
        let mut page = widget::column::with_capacity(6)
            .push(entete("network-workgroup-symbolic", titre, "Coupe une appli : elle n'a plus Internet, même après un redémarrage."))
            .push_maybe(self.erreur.as_deref().map(widget::warning));
        if tour.coupees.is_err() {
            page = page.push(widget::warning("Le service Sentinelle ne répond pas : la liste est juste, mais rien ne peut être coupé."));
        }
        if !tout.is_empty() {
            page = page.push(section);
        }
        page = page.push(widget::text::caption(
            "Les noms viennent de la mémoire de ton PC : regarder ne prévient personne. Les services du système ne sont pas montrés.",
        ));
        commun::page(page)
    }
}

pub fn ouvrir() -> cosmic::iced::Result {
    commun::lancer::<Sentinelle>(760.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(nom: &str) -> Contact {
        Contact { nom: nom.into(), local: false, clair: false, anonyme: false }
    }

    #[test]
    fn resumes_lisibles() {
        let r = |l: &[&str]| resume(&l.iter().map(|n| c(n)).collect());
        assert_eq!(r(&[]), "Silencieuse en ce moment");
        assert_eq!(r(&["a.fr"]), "a.fr");
        assert_eq!(r(&["a.fr", "b.fr"]), "a.fr, b.fr");
        assert_eq!(r(&["a.fr", "b.fr", "c.fr"]), "a.fr, b.fr et 1 autre");
        assert_eq!(r(&["a.fr", "b.fr", "c.fr", "d.fr"]), "a.fr, b.fr et 2 autres");
        // Le même serveur, chiffré et non chiffré, ne compte qu'une fois.
        let deux = BTreeSet::from([c("a.fr"), Contact { clair: true, ..c("a.fr") }]);
        assert_eq!(resume(&deux), "a.fr");
    }

    #[test]
    fn une_adresse_sans_nom_reste_visible() {
        let s = Serveur { ip: "192.168.1.1".parse().unwrap(), port: 80 };
        let x = contact(&s, &HashMap::new());
        assert_eq!(x, Contact { nom: "192.168.1.1".into(), local: true, clair: true, anonyme: true });
        let noms = HashMap::from([(s.ip, "box.maison".to_string())]);
        assert_eq!(contact(&s, &noms).nom, "box.maison");
    }
}
