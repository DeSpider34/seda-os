//! Fenêtres ouvertes, suivies par une connexion à part au bureau.
//!
//! On ne lit que le nom de l'appli et si la fenêtre est devant. La seule action possible
//! est de la ramener devant. Si le bureau ne le propose pas, la toile marche sans.

use cosmic::cctk::cosmic_protocols::toplevel_info::v1::client::zcosmic_toplevel_handle_v1::{
    State, ZcosmicToplevelHandleV1,
};
use cosmic::cctk::cosmic_protocols::toplevel_management::v1::client::zcosmic_toplevel_manager_v1::{
    ZcosmicToplelevelManagementCapabilitiesV1, ZcosmicToplevelManagerV1,
};
use cosmic::cctk::sctk::output::{OutputHandler, OutputState};
use cosmic::cctk::sctk::registry::{ProvidesRegistryState, RegistryState};
use cosmic::cctk::sctk::seat::{Capability, SeatHandler, SeatState};
use cosmic::cctk::sctk::{self};
use cosmic::cctk::toplevel_info::{ToplevelInfoHandler, ToplevelInfoState};
use cosmic::cctk::toplevel_management::{ToplevelManagerHandler, ToplevelManagerState};
use cosmic::cctk::wayland_client::globals::registry_queue_init;
use cosmic::cctk::wayland_client::protocol::{wl_output::WlOutput, wl_seat::WlSeat};
use cosmic::cctk::wayland_client::{Connection, EventQueue, Proxy, QueueHandle, WEnum};
use cosmic::cctk::wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1;
use futures::channel::mpsc::UnboundedSender;

/// Une fenêtre. Dans une liste, les plus récemment utilisées viennent d'abord.
#[derive(Clone, Debug)]
pub struct Fenetre {
    pub appli: String,
    pub devant: bool,
    poignee: ExtForeignToplevelHandleV1,
    commande: Option<Commande>,
}

/// De quoi ramener une fenêtre devant.
#[derive(Clone, Debug)]
struct Commande {
    gestion: ZcosmicToplevelManagerV1,
    fenetre: ZcosmicToplevelHandleV1,
    siege: WlSeat,
    lien: Connection,
}

impl Fenetre {
    /// Faux si le bureau ne permet pas de la ramener devant.
    pub fn montrer(&self) -> bool {
        let Some(c) = self.commande.as_ref().filter(|c| c.fenetre.is_alive() && c.siege.is_alive()) else {
            return false;
        };
        c.gestion.activate(&c.fenetre, &c.siege);
        c.lien.flush().is_ok()
    }
}

struct Suivi {
    vers: UnboundedSender<Vec<Fenetre>>,
    lien: Connection,
    fenetres: Vec<Fenetre>,
    registre: RegistryState,
    ecrans: OutputState,
    sieges: SeatState,
    infos: ToplevelInfoState,
    gestion: ToplevelManagerState,
}

/// Remplace ou ajoute une fenêtre. Passer devant la met en tête.
fn ranger<T>(liste: &mut Vec<T>, neuve: T, meme: impl Fn(&T, &T) -> bool, devant: impl Fn(&T) -> bool) {
    let avant = liste.iter().position(|f| meme(f, &neuve));
    let passe_devant = devant(&neuve) && !avant.is_some_and(|i| devant(&liste[i]));
    match avant {
        Some(i) if passe_devant => {
            liste.remove(i);
            liste.insert(0, neuve);
        }
        Some(i) => liste[i] = neuve,
        None if passe_devant => liste.insert(0, neuve),
        None => liste.push(neuve),
    }
}

impl Suivi {
    fn noter(&mut self, poignee: &ExtForeignToplevelHandleV1) {
        let Some(i) = self.infos.info(poignee) else { return };
        let commande = i.cosmic_toplevel.clone().zip(self.sieges.seats().next()).map(|(fenetre, siege)| Commande {
            gestion: self.gestion.manager.clone(),
            fenetre,
            siege,
            lien: self.lien.clone(),
        });
        let f = Fenetre {
            appli: i.app_id.clone(),
            devant: i.state.contains(&State::Activated),
            poignee: poignee.clone(),
            commande,
        };
        ranger(&mut self.fenetres, f, |a, b| a.poignee == b.poignee, |f| f.devant);
        self.envoyer();
    }

    fn envoyer(&self) {
        let _ = self.vers.unbounded_send(self.fenetres.clone());
    }
}

/// Suit les fenêtres dans un fil d'exécution à part, qui dort tant que rien ne change.
pub fn suivre(vers: UnboundedSender<Vec<Fenetre>>) {
    std::thread::spawn(move || {
        if let Err(e) = boucle(vers) {
            eprintln!("seda-volets : fenêtres ouvertes : {e}");
        }
    });
}

/// Ramène devant la fenêtre la plus récente de cette appli. Faux si aucune n'est ouverte.
pub fn montrer(appli: &str) -> bool {
    let (vers, _garde) = futures::channel::mpsc::unbounded();
    let Ok((mut file, mut suivi)) = ouvrir(vers) else { return false };
    // Le bureau annonce les fenêtres tout de suite, mais leurs détails à l'image suivante.
    for _ in 0..75 {
        if file.roundtrip(&mut suivi).is_err() {
            return false;
        }
        if suivi.fenetres.iter().any(|f| f.appli == appli && f.montrer()) {
            // Laisse la demande arriver avant de raccrocher.
            return file.roundtrip(&mut suivi).is_ok();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

type Ouverture = Result<(EventQueue<Suivi>, Suivi), Box<dyn std::error::Error>>;

fn ouvrir(vers: UnboundedSender<Vec<Fenetre>>) -> Ouverture {
    let lien = Connection::connect_to_env()?;
    let (globales, file) = registry_queue_init::<Suivi>(&lien)?;
    let q = file.handle();
    let registre = RegistryState::new(&globales);
    let infos = ToplevelInfoState::try_new(&registre, &q).ok_or("liste des fenêtres indisponible")?;
    let gestion = ToplevelManagerState::try_new(&registre, &q).ok_or("gestion des fenêtres indisponible")?;
    let suivi = Suivi {
        vers,
        lien,
        fenetres: Vec::new(),
        ecrans: OutputState::new(&globales, &q),
        sieges: SeatState::new(&globales, &q),
        infos,
        gestion,
        registre,
    };
    Ok((file, suivi))
}

fn boucle(vers: UnboundedSender<Vec<Fenetre>>) -> Result<(), Box<dyn std::error::Error>> {
    let (mut file, mut suivi) = ouvrir(vers)?;
    while !suivi.vers.is_closed() {
        file.blocking_dispatch(&mut suivi)?;
    }
    Ok(())
}

impl ToplevelInfoHandler for Suivi {
    fn toplevel_info_state(&mut self) -> &mut ToplevelInfoState {
        &mut self.infos
    }
    fn new_toplevel(&mut self, _: &Connection, _: &QueueHandle<Self>, f: &ExtForeignToplevelHandleV1) {
        self.noter(f);
    }
    fn update_toplevel(&mut self, _: &Connection, _: &QueueHandle<Self>, f: &ExtForeignToplevelHandleV1) {
        self.noter(f);
    }
    fn toplevel_closed(&mut self, _: &Connection, _: &QueueHandle<Self>, f: &ExtForeignToplevelHandleV1) {
        self.fenetres.retain(|x| x.poignee != *f);
        self.envoyer();
    }
}

impl ToplevelManagerHandler for Suivi {
    fn toplevel_manager_state(&mut self) -> &mut ToplevelManagerState {
        &mut self.gestion
    }
    fn capabilities(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: Vec<WEnum<ZcosmicToplelevelManagementCapabilitiesV1>>,
    ) {
    }
}

impl SeatHandler for Suivi {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.sieges
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, _: Capability) {}
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl OutputHandler for Suivi {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.ecrans
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for Suivi {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registre
    }
    sctk::registry_handlers!(OutputState, SeatState);
}

sctk::delegate_registry!(Suivi);
sctk::delegate_output!(Suivi);
sctk::delegate_seat!(Suivi);
cosmic::cctk::delegate_toplevel_info!(Suivi);
cosmic::cctk::delegate_toplevel_manager!(Suivi);

#[cfg(test)]
mod tests {
    use super::ranger;

    #[test]
    fn la_derniere_utilisee_en_tete() {
        let mut l: Vec<(char, bool)> = Vec::new();
        let mut note = |c, d| {
            ranger(&mut l, (c, d), |a, b| a.0 == b.0, |f| f.1);
            l.iter().map(|f| f.0).collect::<String>()
        };
        assert_eq!(note('a', true), "a");
        assert_eq!(note('b', false), "ab");
        assert_eq!(note('b', true), "ba");
        // Un changement de titre ne déplace rien.
        assert_eq!(note('a', false), "ba");
        assert_eq!(note('b', true), "ba");
        assert_eq!(note('c', false), "bac");
    }
}
