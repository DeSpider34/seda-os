//! Programme qui reste ouvert : il écoute le canal et montre un volet à la fois.

use cosmic::app::{Core, Settings, Task};
use futures::StreamExt;
use cosmic::core::AppType;
use cosmic::iced::core::event::wayland::{self, LayerEvent};
use cosmic::iced::core::event::{Event, PlatformSpecific, Status};
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::iced::platform_specific::shell::commands::activation::request_token;
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    Anchor, KeyboardInteractivity, Layer, destroy_layer_surface,
};
use cosmic::iced::runtime::platform_specific::wayland::CornerRadius;
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::{IcedMargin, SctkLayerSurfaceSettings};
use cosmic::iced::widget::operation;
use cosmic::iced::widget::scrollable::AbsoluteOffset;
use cosmic::iced::{Limits, Subscription, window};
use cosmic::surface::action::{LiveSettings, app_layer_shell};
use cosmic::{Application, Element, executor};
use seda::Disposition;
use seda::toile::{Place, Places};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::controle::{self, Controle, Lien, Suite};
use crate::copies::{self, Contenu, Copies};
use crate::fenetres::{self, Fenetre};
use crate::lanceur::{self, Action, Appli, Cible, Lanceur, Sens};
use crate::presse::{self, Evenement};
use crate::style::ARRONDI;
use crate::toile::surface::{self, Envoi, Ordre};
use crate::toile::{self, Couleurs, Roue, Toile, Zone};
use crate::{Demande, Volet, canal};

#[derive(Clone, Debug)]
pub enum Message {
    Demande(canal::Appel),
    /// Le bureau « Toile » vient d'être choisi ou quitté.
    ToileActive(bool),
    Heure,
    Fenetres(Vec<Fenetre>),
    /// Les fils ont changé dans Apparence.
    Places(Places),
    Touche(Key),
    Super(bool),
    Toile(toile::Message),
    Roue(toile::Message),
    Surface(LayerEvent, window::Id),
    Lanceur(lanceur::Message),
    Controle(controle::Message),
    Copies(copies::Message),
    Presse(Evenement),
    Peintre(surface::Evenement),
    Lancer(Arc<Appli>, Option<String>, Option<String>),
    Relire,
    Rien,
}

struct Ouvert {
    volet: Volet,
    id: window::Id,
}

/// Dernier état donné au peintre : on ne lui envoie que ce qui change.
#[derive(PartialEq)]
struct Montre {
    empreinte: (u32, (i8, i8), String, String),
    couleurs: Couleurs,
    bureau: bool,
    roue: Option<Roue>,
}

pub struct Volets {
    core: Core,
    ouvert: Option<Ouvert>,
    /// Volet fermé à l'instant. Cliquer sur son bouton le ferme en lui prenant le
    /// clavier, puis le redemande : il ne doit pas se rouvrir aussitôt.
    ferme: Option<(Volet, Instant)>,
    lanceur: Lanceur,
    controle: Controle,
    copies: Copies,
    /// Accès au presse-papiers du bureau, s'il le permet.
    presse: Option<presse::Lien>,
    /// Ce que contient le presse-papiers, si l'on a le droit de le retenir.
    copiee: Option<Arc<Contenu>>,
    toile: Toile,
    /// Ce que la personne a posé sur les huit fils.
    places: Places,
    /// Fenêtres ouvertes, la dernière utilisée d'abord.
    fenetres: Vec<Fenetre>,
    toile_active: bool,
    roue: Roue,
    /// Fil d'exécution qui dessine la toile et la roue, et ce qu'il montre déjà.
    peintre: Option<Envoi>,
    montre: Option<Montre>,
}

/// Lance un programme sans l'attendre, et le retire proprement quand il finit.
fn demarrer(programme: &str, arguments: &[&str], jeton: Option<&str>) {
    let mut c = Command::new(programme);
    c.args(arguments).stdin(Stdio::null());
    if let Some(j) = jeton {
        c.env("XDG_ACTIVATION_TOKEN", j).env("DESKTOP_STARTUP_ID", j);
    }
    match c.spawn() {
        Ok(mut enfant) => {
            std::thread::spawn(move || enfant.wait());
        }
        Err(e) => eprintln!("seda-volets : {programme} : {e}"),
    }
}

/// Travail lent fait à part, pour ne jamais retenir l'affichage.
fn a_part<T: Send + 'static>(
    travail: impl FnOnce() -> T + Send + 'static,
    message: impl FnOnce(T) -> Message + Send + 'static,
) -> Task<Message> {
    cosmic::task::future(async move {
        tokio::task::spawn_blocking(travail).await.map_or(Message::Rien, message)
    })
}

impl Volets {
    fn lire_controle() -> Task<Message> {
        a_part(seda::controle::etat, |e| Message::Controle(controle::Message::Lu(e)))
    }

    fn preparer_lanceur(&self) -> Task<Message> {
        let applis = a_part(lanceur::lire_applis, |v| Message::Lanceur(lanceur::Message::Applis(Arc::new(v))));
        if !self.lanceur.inventaire_perime() {
            return applis;
        }
        let fichiers = a_part(
            || std::env::home_dir().map(|h| seda::recherche::inventaire(&h)).unwrap_or_default(),
            |f| Message::Lanceur(lanceur::Message::Fichiers(Arc::new(f))),
        );
        Task::batch([applis, fichiers])
    }

    fn fermer(&mut self) -> Task<Message> {
        let Some(o) = self.ouvert.take() else { return Task::none() };
        self.ferme = Some((o.volet, Instant::now()));
        // La roue appartient au peintre, qui la retire de lui-même.
        if o.volet == Volet::Roue { Task::none() } else { destroy_layer_surface(o.id) }
    }

    /// Met le peintre au courant de ce qui a changé.
    fn montrer_toile(&mut self) {
        let Some(p) = &self.peintre else { return };
        let voulu = Montre {
            empreinte: self.toile.empreinte(),
            couleurs: Couleurs::de(&cosmic::theme::active()),
            bureau: self.toile_active,
            roue: self.est_ouvert(Volet::Roue).then_some(self.roue),
        };
        let avant = self.montre.as_ref();
        if avant.is_none_or(|a| a.empreinte != voulu.empreinte || a.couleurs != voulu.couleurs) {
            p.donner(Ordre::Scene(Arc::new(self.toile.scene(voulu.couleurs))));
        }
        if avant.is_none_or(|a| a.bureau != voulu.bureau) {
            p.donner(Ordre::Bureau(voulu.bureau));
        }
        if avant.is_none_or(|a| a.roue != voulu.roue) {
            p.donner(Ordre::Roue(voulu.roue));
        }
        self.montre = Some(voulu);
    }

    fn surface(reglages: SctkLayerSurfaceSettings) -> Task<Message> {
        cosmic::surface::surface_task(app_layer_shell::<Self>(
            move |_| LiveSettings {
                padding: None,
                corners: Some(CornerRadius {
                    top_left: ARRONDI,
                    top_right: ARRONDI,
                    bottom_left: ARRONDI,
                    bottom_right: ARRONDI,
                }),
                blur: None,
            },
            move |_| reglages.clone(),
            None,
        ))
    }

    fn poser_toile(&mut self) {
        let ouvertes: Vec<String> = self.fenetres.iter().map(|f| f.appli.clone()).collect();
        self.toile.poser(&self.places, self.lanceur.applis(), &ouvertes);
    }

    /// Lance ce que montre la roue. Une direction vide ferme, un fil libre se choisit.
    fn valider_roue(&mut self) -> Task<Message> {
        match (self.toile.cible(self.roue), self.roue.choix) {
            (Some(Cible::Appli(a)), _) => self.aller_a(a),
            (Some(cible), _) => self.ouvrir_cible(cible),
            (None, Some(fil)) if self.toile.fil(fil).is_none() => self.choisir_pour(fil),
            _ => self.fermer(),
        }
    }

    /// Ramène l'appli devant si elle est ouverte, sinon la lance.
    fn aller_a(&mut self, appli: Arc<Appli>) -> Task<Message> {
        if self.montrer(&appli) { self.fermer() } else { self.ouvrir_cible(Cible::Appli(appli)) }
    }

    /// Si l'appli est déjà devant, passe à sa fenêtre suivante.
    fn montrer(&self, appli: &Appli) -> bool {
        let siennes: Vec<&Fenetre> = self.fenetres.iter().filter(|f| toile::est_a(&f.appli, appli)).collect();
        let voulue = match siennes.as_slice() {
            [] => return false,
            [premiere, .., derniere] if premiere.devant => derniere,
            [premiere, ..] => premiere,
        };
        voulue.montrer()
    }

    fn choisir_pour(&mut self, fil: usize) -> Task<Message> {
        let t = self.ouvrir(Volet::Lanceur);
        self.lanceur.pour_fil = Some(fil);
        t
    }

    fn lancer_fil(&mut self, fil: usize, jeton: Option<String>) -> Task<Message> {
        match self.toile.fil(fil) {
            Some(f) if self.montrer(&f.appli) => self.fermer(),
            Some(f) => cosmic::task::message(Message::Lancer(Arc::clone(&f.appli), None, jeton)),
            None => self.choisir_pour(fil),
        }
    }

    fn ouvrir(&mut self, volet: Volet) -> Task<Message> {
        let avant = self.fermer();
        let id = window::Id::unique();
        self.ouvert = Some(Ouvert { volet, id });
        let en_bas = seda::etat().disposition == Some(Disposition::Barre);
        if volet == Volet::Roue {
            self.roue = Roue::default();
            let applis = a_part(lanceur::lire_applis, |v| Message::Lanceur(lanceur::Message::Applis(Arc::new(v))));
            return Task::batch([avant, applis]);
        }
        let (ancre, marge, taille, suite) = match volet {
            Volet::Lanceur => {
                self.lanceur.ouvrir();
                let marge = IcedMargin { top: 72, ..Default::default() };
                let taille = Some((Some(lanceur::LARGEUR), Some(lanceur::HAUTEUR)));
                (Anchor::TOP, marge, taille, self.preparer_lanceur())
            }
            Volet::Controle => {
                self.controle.ouvrir();
                let marge = IcedMargin { top: 8, right: 12, bottom: 8, left: 0 };
                let bord = if en_bas { Anchor::BOTTOM } else { Anchor::TOP };
                (bord | Anchor::RIGHT, marge, None, Self::lire_controle())
            }
            Volet::Copies => {
                self.copies.ouvrir();
                let marge = IcedMargin { top: 72, ..Default::default() };
                let taille = Some((Some(copies::LARGEUR), Some(copies::HAUTEUR)));
                (Anchor::TOP, marge, taille, Task::none())
            }
            Volet::Roue => return avant,
        };
        let reglages = SctkLayerSurfaceSettings {
            id,
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            anchor: ancre,
            namespace: "seda-volet".into(),
            margin: marge,
            size: taille,
            size_limits: Limits::NONE.min_width(1.0).min_height(1.0).max_width(900.0).max_height(1200.0),
            ..Default::default()
        };
        let surface = Self::surface(reglages);
        Task::batch([avant.chain(surface), suite])
    }

    fn ouvrir_cible(&mut self, cible: Cible) -> Task<Message> {
        let id = self.ouvert.as_ref().map(|o| o.id);
        match cible {
            Cible::Appli(a) if self.lanceur.pour_fil.is_some() => {
                let fil = self.lanceur.pour_fil.take().unwrap_or_default();
                // Une appli choisie à la main reste là, ouverte ou non.
                let place = Place { appli: Some(a.entree.id.clone()), souple: false };
                match seda::toile::poser(fil, place) {
                    Ok(p) => self.places = p,
                    Err(e) => eprintln!("seda-volets : toile : {e}"),
                }
                self.poser_toile();
            }
            Cible::Appli(_) | Cible::DansAppli(..) => {
                let (a, action) = match cible {
                    Cible::DansAppli(a, i) => {
                        let nom = a.entree.desktop_actions.get(i).map(|x| x.name.clone());
                        (a, nom)
                    }
                    Cible::Appli(a) => (a, None),
                    _ => return Task::none(),
                };
                // Le jeton dit au bureau de mettre la nouvelle fenêtre devant. Il faut le
                // demander avant de fermer.
                let jeton = request_token(Some(Self::APP_ID.into()), id)
                    .map(move |j| cosmic::Action::App(Message::Lancer(Arc::clone(&a), action.clone(), j)));
                return jeton;
            }
            Cible::Fichier(f) => demarrer("xdg-open", &[&f.to_string_lossy()], None),
            Cible::Web(adresse) => demarrer("xdg-open", &[&adresse], None),
            Cible::Bulle(adresse) => demarrer("seda-bulle", &[&adresse], None),
            Cible::Copier(texte) => {
                let copie = cosmic::iced::clipboard::write::<cosmic::Action<Message>>(texte);
                return copie.chain(self.fermer());
            }
            Cible::Action(Action::Commande(p, a)) => demarrer(p, a, None),
            Cible::Action(Action::Mode(m)) => {
                if let Err(e) = seda::choisir_mode(m) {
                    eprintln!("seda-volets : {e}");
                }
            }
            Cible::Action(Action::Verrouiller) => {
                std::thread::spawn(seda::controle::verrouiller);
            }
        }
        self.fermer()
    }

    fn suivre(&mut self, suite: Suite) -> Task<Message> {
        match suite {
            Suite::Rien => Task::none(),
            Suite::Relire => Self::lire_controle(),
            Suite::Appliquer(r) => a_part(
                move || seda::controle::regler(r).map_err(|e| e.to_string()),
                |r| Message::Controle(controle::Message::Fait(r)),
            ),
            Suite::Ouvrir(lien) => {
                let ferme = self.fermer();
                match lien.commande() {
                    // Le temps que le volet disparaisse, sinon il serait sur la photo.
                    Some((p, a)) if lien == Lien::Capture => {
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(250));
                            demarrer(p, a, None);
                        });
                    }
                    Some((p, a)) => demarrer(p, a, None),
                    None => {
                        std::thread::spawn(seda::controle::verrouiller);
                    }
                }
                ferme
            }
        }
    }
}

/// Les Réglages de COSMIC savent remettre leur propre thème, jamais le nôtre. Dès qu'ils
/// le font, on remet l'allure de Seda. Un thème retouché à la main reste intact.
fn garder_seda() {
    std::thread::spawn(|| {
        let (vers, de) = std::sync::mpsc::channel();
        let garde = seda::surveiller_theme(move || {
            let _ = vers.send(());
        });
        if let Err(e) = &garde {
            eprintln!("seda-volets : {e}");
        }
        loop {
            if let Err(e) = seda::reparer() {
                eprintln!("seda-volets : {e}");
            }
            if de.recv().is_err() {
                return;
            }
            // Un changement touche beaucoup de fichiers : on attend qu'il soit fini.
            while de.recv_timeout(Duration::from_millis(600)).is_ok() {}
        }
    });
}

/// Prévient quand le bureau « Toile » est choisi ou quitté, depuis Apparence par exemple.
fn suivre_toile() -> Subscription<Message> {
    Subscription::run(|| {
        cosmic::iced::stream::channel(4, |mut vers: futures::channel::mpsc::Sender<bool>| async move {
            let _ = vers.try_send(seda::toile_active());
            let garde = seda::surveiller_toile(move |oui| {
                let _ = vers.clone().try_send(oui);
            });
            if let Err(e) = &garde {
                eprintln!("seda-volets : {e}");
            }
            std::future::pending::<()>().await;
            drop(garde);
        })
    })
    .map(Message::ToileActive)
}

fn suivre_places() -> Subscription<Message> {
    Subscription::run(|| {
        let (vers, de) = futures::channel::mpsc::unbounded();
        let garde = seda::toile::surveiller(move |p| {
            let _ = vers.unbounded_send(p);
        });
        if let Err(e) = &garde {
            eprintln!("seda-volets : {e}");
        }
        // La surveillance s'arrête avec le flux.
        de.map(move |p| {
            let _ = &garde;
            Message::Places(p)
        })
    })
}

fn suivre_fenetres() -> Subscription<Message> {
    Subscription::run(|| {
        let (vers, de) = futures::channel::mpsc::unbounded();
        fenetres::suivre(vers);
        de
    })
    .map(Message::Fenetres)
}

fn suivre_peintre() -> Subscription<Message> {
    Subscription::run(|| {
        let (vers, de) = futures::channel::mpsc::unbounded();
        surface::demarrer(vers);
        de
    })
    .map(Message::Peintre)
}

fn suivre_presse() -> Subscription<Message> {
    Subscription::run(|| {
        let (vers, de) = futures::channel::mpsc::unbounded();
        presse::suivre(vers);
        de
    })
    .map(Message::Presse)
}

fn evenement(e: Event, statut: Status, id: window::Id) -> Option<Message> {
    match e {
        Event::PlatformSpecific(PlatformSpecific::Wayland(e)) => match e {
            wayland::Event::Layer(e, _, id) => Some(Message::Surface(e, id)),
            _ => None,
        },
        Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => Some(Message::Touche(key)),
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Super(m.logo())),
        _ => {
            let _ = (statut, id);
            None
        }
    }
}

fn sens(k: Named) -> Option<Sens> {
    match k {
        Named::ArrowUp => Some(Sens::Haut),
        Named::ArrowDown => Some(Sens::Bas),
        Named::ArrowLeft => Some(Sens::Gauche),
        Named::ArrowRight => Some(Sens::Droite),
        _ => None,
    }
}

impl Volets {
    fn est_ouvert(&self, volet: Volet) -> bool {
        self.ouvert.as_ref().is_some_and(|o| o.volet == volet)
    }

    fn touche_copies(&mut self, touche: &Key, sens: Option<Sens>) -> Task<Message> {
        if let Some(s) = sens {
            self.copies.bouger(s);
            let y = self.copies.defilement();
            return operation::scroll_to(copies::LISTE.clone(), AbsoluteOffset { x: None, y: Some(y) });
        }
        let i = self.copies.choix();
        match touche {
            Key::Named(Named::Enter) => self.recevoir(Message::Copies(copies::Message::Coller(i))),
            Key::Named(Named::Delete | Named::Backspace) => {
                self.recevoir(Message::Copies(copies::Message::Oublier(i)))
            }
            _ => Task::none(),
        }
    }

    fn coller(&mut self, contenu: Arc<Contenu>) -> Task<Message> {
        if let Some(p) = self.presse.clone() {
            p.poser(&contenu);
            // La dernière fenêtre utilisée est celle qui va reprendre le clavier.
            let terminal = self.fenetres.first().is_some_and(|f| copies::est_un_terminal(&f.appli));
            std::thread::spawn(move || {
                // Le temps que le volet se ferme et rende le clavier.
                std::thread::sleep(Duration::from_millis(140));
                p.coller(terminal);
            });
        }
        self.copiee = Some(contenu);
        self.fermer()
    }

    fn noter_copie(&mut self, e: Evenement) {
        match e {
            Evenement::Pret(p) => self.presse = Some(p),
            Evenement::Copie(c) => {
                if self.fenetres.first().is_some_and(|f| f.devant && copies::est_un_coffre(&f.appli)) {
                    self.copiee = None;
                    return;
                }
                self.copiee = Some(Arc::clone(&c.contenu));
                self.copies.ajouter(c);
            }
            Evenement::Secret => self.copiee = None,
            Evenement::Vide => {
                // Fermer une appli faisait perdre ce que l'on venait d'y copier.
                if let (Some(p), Some(c)) = (&self.presse, &self.copiee) {
                    p.poser(c);
                }
            }
        }
    }

    fn touche(&mut self, touche: &Key) -> Task<Message> {
        if *touche == Key::Named(Named::Escape) {
            return self.fermer();
        }
        let sens = if let Key::Named(k) = touche { sens(*k) } else { None };
        if self.est_ouvert(Volet::Copies) {
            return self.touche_copies(touche, sens);
        }
        if !self.est_ouvert(Volet::Roue) {
            return match sens {
                Some(s) => self.recevoir(Message::Lanceur(lanceur::Message::Bouger(s))),
                None => Task::none(),
            };
        }
        let branches = self.toile.nombre_branches(self.roue.choix);
        if let Some(s) = sens {
            self.roue.bouger(s, branches);
            return Task::none();
        }
        match touche {
            Key::Named(Named::Enter) => return self.valider_roue(),
            Key::Character(c) if c == " " => return self.ouvrir(Volet::Lanceur),
            Key::Character(c) => {
                if let Some(fil) = self.toile.fil_de_lettre(c) {
                    self.roue.viser(fil, branches);
                }
            }
            _ => {}
        }
        Task::none()
    }
}

impl Volets {
    fn recevoir(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Demande(canal::Appel { demande, jeton }) => match demande {
                Demande::Volet(volet) => {
                    if self.est_ouvert(volet) {
                        return self.fermer();
                    }
                    let a_l_instant =
                        self.ferme.is_some_and(|(v, q)| v == volet && q.elapsed() < Duration::from_millis(250));
                    if a_l_instant { Task::none() } else { self.ouvrir(volet) }
                }
                Demande::RoueTenue => {
                    let t = if self.est_ouvert(Volet::Roue) { Task::none() } else { self.ouvrir(Volet::Roue) };
                    self.roue.tenue = true;
                    t
                }
                Demande::Fil(n) => self.lancer_fil(n.into(), jeton),
                Demande::Chercher(c) => {
                    let t = if self.est_ouvert(Volet::Lanceur) { Task::none() } else { self.ouvrir(Volet::Lanceur) };
                    let requete = format!("{}{c}", self.lanceur.requete);
                    self.lanceur.recevoir(lanceur::Message::Chercher(requete));
                    t.chain(cosmic::widget::text_input::move_cursor_to_end(lanceur::CHAMP.clone()))
                }
            },
            Message::ToileActive(oui) => {
                self.toile_active = oui;
                self.poser_toile();
                Task::none()
            }
            Message::Heure => {
                let secondes = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                self.toile.passer(secondes, seda::oled::protege);
                Task::none()
            }
            Message::Places(p) => {
                self.places = p;
                self.poser_toile();
                Task::none()
            }
            Message::Fenetres(f) => {
                self.fenetres = f;
                self.poser_toile();
                Task::none()
            }
            Message::Super(tenue) => {
                if tenue || !self.roue.tenue || !self.est_ouvert(Volet::Roue) {
                    return Task::none();
                }
                self.roue.tenue = false;
                self.valider_roue()
            }
            Message::Touche(touche) => self.touche(&touche),
            Message::Peintre(e) => match e {
                surface::Evenement::Pret(p) => {
                    self.peintre = Some(p);
                    self.montre = None;
                    Task::none()
                }
                surface::Evenement::Bureau(m) => self.recevoir(Message::Toile(m)),
                surface::Evenement::Roue(m) if self.est_ouvert(Volet::Roue) => self.recevoir(Message::Roue(m)),
                surface::Evenement::Touche(t) if self.est_ouvert(Volet::Roue) => self.touche(&t),
                surface::Evenement::Super(tenue) => self.recevoir(Message::Super(tenue)),
                surface::Evenement::Quittee if self.est_ouvert(Volet::Roue) => self.fermer(),
                _ => Task::none(),
            },
            Message::Toile(m) => match m {
                toile::Message::Clic(Some(Zone::Fil(i))) => match self.toile.fil(i) {
                    Some(f) => {
                        let appli = Arc::clone(&f.appli);
                        self.aller_a(appli)
                    }
                    None => self.choisir_pour(i),
                },
                toile::Message::Clic(Some(Zone::Centre)) => self.ouvrir(Volet::Lanceur),
                toile::Message::Clic(_) | toile::Message::Survol(_) => Task::none(),
                toile::Message::ClicDroit(i) => self.choisir_pour(i),
            },
            Message::Roue(m) => match m {
                toile::Message::Survol(z) => {
                    match z {
                        Some(Zone::Fil(i)) if self.roue.choix == Some(i) => self.roue.branche = None,
                        Some(Zone::Fil(i)) => self.roue = Roue { choix: Some(i), branche: None, ..self.roue },
                        Some(Zone::Branche(b)) => self.roue.branche = Some(b),
                        // Revenir au centre annule. À côté, le choix reste.
                        Some(Zone::Centre) => self.roue = Roue { choix: None, branche: None, ..self.roue },
                        None => {}
                    }
                    Task::none()
                }
                toile::Message::Clic(Some(Zone::Centre)) => self.ouvrir(Volet::Lanceur),
                toile::Message::Clic(Some(_)) => self.valider_roue(),
                toile::Message::Clic(None) => self.fermer(),
                toile::Message::ClicDroit(i) => self.choisir_pour(i),
            },
            Message::Surface(e, id) => {
                #[cfg(debug_assertions)]
                eprintln!("surface {e:?} {id:?}");
                let Some(o) = self.ouvert.as_ref().filter(|o| o.id == id) else { return Task::none() };
                match e {
                    LayerEvent::Focused if o.volet == Volet::Lanceur => {
                        // Le curseur passe après la lettre tapée sur le bureau.
                        cosmic::widget::text_input::focus(lanceur::CHAMP.clone())
                            .chain(cosmic::widget::text_input::move_cursor_to_end(lanceur::CHAMP.clone()))
                    }
                    LayerEvent::Focused => Task::none(),
                    LayerEvent::Unfocused => self.fermer(),
                    LayerEvent::Done => {
                        self.ouvert = None;
                        Task::none()
                    }
                }
            }
            Message::Lanceur(m) => {
                let ouvert = self.ouvert.as_ref().is_some_and(|o| o.volet == Volet::Lanceur);
                let applis = matches!(m, lanceur::Message::Applis(_));
                let suivre = matches!(m, lanceur::Message::Bouger(_) | lanceur::Message::Chercher(_));
                if !ouvert && matches!(m, lanceur::Message::Bouger(_)) {
                    return Task::none();
                }
                if let Some(cible) = self.lanceur.recevoir(m) {
                    return self.ouvrir_cible(cible);
                }
                if applis {
                    self.poser_toile();
                }
                if suivre && ouvert {
                    let y = self.lanceur.defilement().unwrap_or(0.0);
                    return operation::scroll_to(
                        lanceur::LISTE.clone(),
                        AbsoluteOffset { x: None, y: Some(y) },
                    );
                }
                Task::none()
            }
            Message::Lancer(appli, action, jeton) => {
                let mut env = Vec::new();
                if let Some(j) = jeton {
                    env.push(("XDG_ACTIVATION_TOKEN".into(), j.clone()));
                    env.push(("DESKTOP_STARTUP_ID".into(), j));
                }
                let lancement = cosmic::task::future(async move {
                    let nom = appli.entree.name.clone();
                    let resultat = match zbus::Connection::session().await {
                        Ok(c) => {
                            cosmic_launch::spawn(&c, &appli.entree, action.as_deref(), &[], None, env, &[] as &[String])
                                .await
                                .map_err(|e| e.to_string())
                        }
                        Err(e) => Err(e.to_string()),
                    };
                    if let Err(e) = resultat {
                        eprintln!("seda-volets : {nom} : {e}");
                    }
                    Message::Rien
                });
                Task::batch([lancement, self.fermer()])
            }
            Message::Controle(m) => {
                let suite = self.controle.recevoir(m);
                self.suivre(suite)
            }
            Message::Copies(m) => match self.copies.recevoir(m) {
                copies::Suite::Rien => Task::none(),
                copies::Suite::Coller(c) => self.coller(c),
                copies::Suite::Vider => {
                    self.copiee = None;
                    if let Some(p) = &self.presse {
                        p.vider();
                    }
                    Task::none()
                }
            },
            Message::Presse(e) => {
                self.noter_copie(e);
                Task::none()
            }
            Message::Relire => Self::lire_controle(),
            Message::Rien => Task::none(),
        }
    }
}

impl Application for Volets {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "org.seda.Volets";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, (): ()) -> (Self, Task<Message>) {
        core.set_app_type(AppType::System);
        core.set_keyboard_nav(false);
        garder_seda();
        let volets = Self {
            core,
            ouvert: None,
            ferme: None,
            lanceur: Lanceur::nouveau(),
            controle: Controle::default(),
            copies: Copies::default(),
            presse: None,
            copiee: None,
            toile: Toile::nouvelle(),
            places: seda::toile::places(),
            fenetres: Vec::new(),
            toile_active: false,
            roue: Roue::default(),
            peintre: None,
            montre: None,
        };
        if let Err(e) = seda::mettre_a_niveau() {
            eprintln!("seda-volets : barre : {e}");
        }
        // Tout est prêt avant la première ouverture.
        let taches = Task::batch([volets.preparer_lanceur(), Self::lire_controle()]);
        (volets, taches)
    }

    fn subscription(&self) -> Subscription<Message> {
        let demandes = Subscription::run(|| {
            cosmic::iced::stream::channel(4, |vers| async move {
                canal::ecouter(vers).await;
                std::future::pending::<()>().await;
            })
        })
        .map(Message::Demande);
        let mut v = vec![demandes, suivre_toile(), suivre_peintre(), suivre_presse(), suivre_fenetres(), cosmic::iced::event::listen_raw(evenement)];
        if self.toile_active {
            v.push(suivre_places());
            v.push(cosmic::iced::time::every(Duration::from_secs(5)).map(|_| Message::Heure));
        }
        if self.ouvert.as_ref().is_some_and(|o| o.volet == Volet::Controle) {
            v.push(cosmic::iced::time::every(Duration::from_secs(3)).map(|_| Message::Relire));
        }
        Subscription::batch(v)
    }

    fn system_theme_update(&mut self, _: &[&'static str], _: &cosmic::cosmic_theme::Theme) -> Task<Message> {
        self.montrer_toile();
        Task::none()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let tache = self.recevoir(message);
        self.montrer_toile();
        tache
    }

    fn view(&self) -> Element<'_, Message> {
        cosmic::widget::space::horizontal().into()
    }

    fn view_window(&self, id: window::Id) -> Element<'_, Message> {
        match &self.ouvert {
            Some(o) if o.id == id => match o.volet {
                Volet::Lanceur => self.lanceur.vue().map(Message::Lanceur),
                Volet::Controle => self.controle.vue().map(Message::Controle),
                Volet::Copies => self.copies.vue().map(Message::Copies),
                Volet::Roue => self.view(),
            },
            _ => self.view(),
        }
    }
}

pub fn lancer() -> cosmic::iced::Result {
    cosmic::app::run::<Volets>(Settings::default().no_main_window(true).exit_on_close(false), ())
}
