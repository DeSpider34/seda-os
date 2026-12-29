//! Lien avec le presse-papiers du bureau, sur une connexion à part.
//!
//! Le protocole `ext-data-control` n'est ouvert qu'aux programmes non isolés : une appli
//! Flatpak ou une bulle ne peut pas s'en servir pour lire ce que l'on copie.

use cosmic::cctk::sctk::reexports::protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use cosmic::cctk::wayland_client::globals::{GlobalListContents, registry_queue_init};
use cosmic::cctk::wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use cosmic::cctk::wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child};
use cosmic::cctk::wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self as appareil, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self as offre, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self as source, ExtDataControlSourceV1},
};
use futures::channel::mpsc::UnboundedSender;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::copies::{Apercu, Contenu, Copie, FORMATS, TAILLE, TEXTE};

/// Posé sur nos propres copies, pour ne pas les relire.
const MARQUE: &str = "application/x-seda-copie";
/// Posé par les gestionnaires de mots de passe sur ce qu'il ne faut pas retenir.
const SECRET: &str = "x-kde-passwordManagerHint";
/// Autres noms du texte brut, pour les vieilles applis.
const NOMS_TEXTE: [&str; 5] = [TEXTE, "UTF8_STRING", "text/plain", "TEXT", "STRING"];
/// Temps laissé à une appli pour donner sa copie.
const PATIENCE: Duration = Duration::from_secs(3);
/// Envois en même temps. Au-delà, on refuse : une appli ne peut pas nous épuiser.
const ENVOIS: usize = 16;

/// Clavier réduit aux trois touches qui servent à coller.
const CLAVIER: &str = r#"xkb_keymap {
xkb_keycodes "seda" { minimum = 8; maximum = 255; <LCTL> = 37; <LFSH> = 50; <AB04> = 55; };
xkb_types "seda" { include "complete" };
xkb_compatibility "seda" { include "complete" };
xkb_symbols "seda" {
  key <LCTL> { [ Control_L ] };
  key <LFSH> { [ Shift_L ] };
  key <AB04> { type = "TWO_LEVEL", [ v, V ] };
  modifier_map Control { <LCTL> };
  modifier_map Shift { <LFSH> };
};
};
"#;
const CTRL: u32 = 29;
const MAJ: u32 = 42;
const TOUCHE_V: u32 = 47;

#[derive(Clone, Debug)]
pub enum Evenement {
    Pret(Lien),
    Copie(Copie),
    /// Une copie à ne pas retenir.
    Secret,
    /// L'appli qui avait copié s'est fermée, ou a tout effacé.
    Vide,
}

/// De quoi poser une copie et la coller, depuis n'importe quel fil d'exécution.
#[derive(Clone)]
pub struct Lien {
    lien: Connection,
    file: QueueHandle<Suivi>,
    gestion: ExtDataControlManagerV1,
    appareil: ExtDataControlDeviceV1,
    clavier: Option<ZwpVirtualKeyboardV1>,
}

impl fmt::Debug for Lien {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Lien")
    }
}

impl Lien {
    /// Met cette copie dans le presse-papiers du bureau.
    pub fn poser(&self, contenu: &Arc<Contenu>) {
        let s = self.gestion.create_data_source(&self.file, Arc::clone(contenu));
        for f in contenu.formats() {
            if f == TEXTE {
                NOMS_TEXTE.iter().for_each(|n| s.offer((*n).into()));
            } else {
                s.offer(f.into());
            }
        }
        s.offer(MARQUE.into());
        self.appareil.set_selection(Some(&s));
        self.envoyer();
    }

    pub fn vider(&self) {
        self.appareil.set_selection(None);
        self.envoyer();
    }

    /// Appuie sur Ctrl + V à la place de la personne, dans la fenêtre qui a le clavier.
    /// Bloque un court instant : à appeler hors de l'affichage.
    pub fn coller(&self, avec_maj: bool) {
        let Some(c) = &self.clavier else { return };
        // De vraies touches, et non l'état « Ctrl tenue » : COSMIC l'oublie en changeant
        // de clavier.
        let touches: &[u32] = if avec_maj { &[CTRL, MAJ, TOUCHE_V] } else { &[CTRL, TOUCHE_V] };
        let presser = |t: u32, enfoncee: u32| {
            c.key(0, t, enfoncee);
            self.envoyer();
            std::thread::sleep(Duration::from_millis(8));
        };
        touches.iter().for_each(|t| presser(*t, 1));
        touches.iter().rev().for_each(|t| presser(*t, 0));
    }

    fn envoyer(&self) {
        if let Err(e) = self.lien.flush() {
            eprintln!("seda-volets : presse-papiers : {e}");
        }
    }
}

enum Travail {
    Lire(Vec<(&'static str, UnixStream)>),
    Secret,
    Vide,
}

struct Suivi {
    lecteur: SyncSender<Travail>,
    actuelle: Option<ExtDataControlOfferV1>,
    fini: bool,
}

/// Ce que l'on fait d'une copie, d'après les seuls formats annoncés.
#[derive(Debug, Eq, PartialEq)]
enum Choix {
    /// Format retenu, et nom sous lequel le demander.
    Lire(Vec<(&'static str, &'static str)>),
    Secret,
    /// Notre propre copie, ou rien que l'on sache montrer.
    Ignorer,
}

fn choisir(annonces: &[String]) -> Choix {
    let a = |n: &str| annonces.iter().any(|x| x == n);
    if a(SECRET) {
        return Choix::Secret;
    }
    if a(MARQUE) {
        return Choix::Ignorer;
    }
    let voulus: Vec<_> = FORMATS
        .into_iter()
        .filter_map(|f| {
            if f == TEXTE { NOMS_TEXTE.into_iter().find(|n| a(n)).map(|n| (f, n)) } else { a(f).then_some((f, f)) }
        })
        .collect();
    if voulus.is_empty() { Choix::Ignorer } else { Choix::Lire(voulus) }
}

/// Lit jusqu'au bout, sans dépasser la taille ni le temps permis.
fn lire(mut prise: UnixStream, max: usize, patience: Duration) -> Option<Vec<u8>> {
    let fin = Instant::now() + patience;
    let mut recu = Vec::new();
    let mut bloc = vec![0_u8; 64 << 10];
    loop {
        let reste = fin.checked_duration_since(Instant::now()).filter(|r| !r.is_zero())?;
        prise.set_read_timeout(Some(reste)).ok()?;
        match prise.read(&mut bloc) {
            Ok(0) => return Some(recu),
            Ok(n) if recu.len() + n <= max => recu.extend_from_slice(&bloc[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            _ => return None,
        }
    }
}

/// Lit les copies une par une, dans l'ordre, à côté du suivi qui ne doit jamais attendre.
fn lecteur(de: &Receiver<Travail>, vers: &UnboundedSender<Evenement>) {
    for travail in de {
        let e = match travail {
            Travail::Secret => Evenement::Secret,
            Travail::Vide => Evenement::Vide,
            Travail::Lire(prises) => {
                // Tous les formats à la fois : une appli peut les donner dans n'importe quel ordre.
                let recus: Vec<_> = std::thread::scope(|s| {
                    let fils: Vec<_> =
                        prises.into_iter().map(|(f, p)| (f, s.spawn(move || lire(p, TAILLE, PATIENCE)))).collect();
                    fils.into_iter().filter_map(|(f, t)| Some((f, t.join().ok()??))).collect()
                });
                let Some(contenu) = Contenu::nouveau(recus) else { continue };
                let Some(apercu) = Apercu::nouveau(&contenu) else { continue };
                Evenement::Copie(Copie { contenu: Arc::new(contenu), apercu })
            }
        };
        if vers.unbounded_send(e).is_err() {
            return;
        }
    }
}

/// Fichier déjà retiré du dossier de la session : seul le bureau reçoit de quoi le lire.
fn fichier_clavier() -> std::io::Result<File> {
    let dossier = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_absolute());
    let chemin = dossier.ok_or(std::io::ErrorKind::NotFound)?.join(format!("seda-clavier-{}", std::process::id()));
    let _ = fs::remove_file(&chemin);
    let mut f = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&chemin)?;
    fs::remove_file(&chemin)?;
    f.write_all(CLAVIER.as_bytes())?;
    f.write_all(&[0])?;
    Ok(f)
}

/// Suit le presse-papiers dans un fil d'exécution à part, qui dort entre deux copies.
pub fn suivre(vers: UnboundedSender<Evenement>) {
    std::thread::spawn(move || {
        if let Err(e) = boucle(&vers) {
            eprintln!("seda-volets : presse-papiers : {e}");
        }
    });
}

fn boucle(vers: &UnboundedSender<Evenement>) -> Result<(), Box<dyn std::error::Error>> {
    let lien = Connection::connect_to_env()?;
    let (globales, mut file) = registry_queue_init::<Suivi>(&lien)?;
    let q = file.handle();
    let siege: WlSeat = globales.bind(&q, 1..=1, ())?;
    let gestion: ExtDataControlManagerV1 = globales.bind(&q, 1..=1, ())?;
    // Sans clavier virtuel, choisir une copie la pose : il reste à faire Ctrl + V.
    let clavier = globales.bind::<ZwpVirtualKeyboardManagerV1, _, _>(&q, 1..=1, ()).ok().and_then(|g| {
        let f = fichier_clavier().inspect_err(|e| eprintln!("seda-volets : clavier : {e}")).ok()?;
        let c = g.create_virtual_keyboard(&siege, &q, ());
        c.keymap(1, f.as_fd(), u32::try_from(CLAVIER.len() + 1).ok()?);
        Some(c)
    });
    let appareil = gestion.get_data_device(&siege, &q, ());
    lien.flush()?;
    vers.unbounded_send(Evenement::Pret(Lien { lien: lien.clone(), file: q, gestion, appareil, clavier }))?;
    let (lecteur_vers, lecteur_de) = sync_channel(32);
    let sortie = vers.clone();
    std::thread::spawn(move || lecteur(&lecteur_de, &sortie));
    let mut suivi = Suivi { lecteur: lecteur_vers, actuelle: None, fini: false };
    while !suivi.fini && !vers.is_closed() {
        file.blocking_dispatch(&mut suivi)?;
    }
    Ok(())
}

impl Suivi {
    fn confier(&self, t: Travail) {
        // File pleine : des centaines de copies par seconde. On en perd, sans bloquer.
        let _ = self.lecteur.try_send(t);
    }

    fn nouvelle(&mut self, offre: Option<ExtDataControlOfferV1>, lien: &Connection) {
        if let Some(vieille) = std::mem::replace(&mut self.actuelle, offre) {
            vieille.destroy();
        }
        let Some(o) = &self.actuelle else { return self.confier(Travail::Vide) };
        let Some(formats) = o.data::<Mutex<Vec<String>>>().and_then(|f| f.lock().ok().map(|f| f.clone())) else {
            return;
        };
        match choisir(&formats) {
            Choix::Ignorer => {}
            Choix::Secret => self.confier(Travail::Secret),
            Choix::Lire(voulus) => {
                let mut prises = Vec::with_capacity(voulus.len());
                for (format, nom) in voulus {
                    // Une prise plutôt qu'un tube : elle seule sait limiter l'attente.
                    let Ok((ici, la_bas)) = UnixStream::pair() else { continue };
                    o.receive(nom.into(), la_bas.as_fd());
                    let _ = lien.flush();
                    prises.push((format, ici));
                }
                self.confier(Travail::Lire(prises));
            }
        }
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Suivi {
    fn event(
        suivi: &mut Self,
        _: &ExtDataControlDeviceV1,
        e: appareil::Event,
        (): &(),
        lien: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            appareil::Event::Selection { id } => suivi.nouvelle(id, lien),
            // Le texte seulement surligné ne nous regarde pas.
            appareil::Event::PrimarySelection { id: Some(o) } => o.destroy(),
            appareil::Event::Finished => suivi.fini = true,
            _ => {}
        }
    }

    event_created_child!(Suivi, ExtDataControlDeviceV1, [
        appareil::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, Mutex::new(Vec::new())),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, Mutex<Vec<String>>> for Suivi {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        e: offre::Event,
        formats: &Mutex<Vec<String>>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let offre::Event::Offer { mime_type } = e
            && let Ok(mut f) = formats.lock()
            && f.len() < 256
        {
            f.push(mime_type);
        }
    }
}

/// Une appli lente à lire ne doit bloquer que son propre envoi.
fn donner(contenu: Arc<Contenu>, format: &'static str, fd: OwnedFd) {
    static EN_COURS: AtomicUsize = AtomicUsize::new(0);
    if EN_COURS.fetch_add(1, Ordering::Relaxed) >= ENVOIS {
        EN_COURS.fetch_sub(1, Ordering::Relaxed);
        return;
    }
    std::thread::spawn(move || {
        if let Some(octets) = contenu.octets(format) {
            // L'autre côté a le droit de raccrocher avant la fin.
            let _ = File::from(fd).write_all(octets);
        }
        EN_COURS.fetch_sub(1, Ordering::Relaxed);
    });
}

impl Dispatch<ExtDataControlSourceV1, Arc<Contenu>> for Suivi {
    fn event(
        _: &mut Self,
        s: &ExtDataControlSourceV1,
        e: source::Event,
        contenu: &Arc<Contenu>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            source::Event::Send { mime_type, fd } => {
                let voulu = if NOMS_TEXTE.contains(&mime_type.as_str()) { TEXTE } else { &mime_type };
                if let Some(f) = FORMATS.into_iter().find(|f| *f == voulu) {
                    donner(Arc::clone(contenu), f, fd);
                }
            }
            source::Event::Cancelled => s.destroy(),
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Suivi {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Suivi: ignore WlSeat);
delegate_noop!(Suivi: ExtDataControlManagerV1);
delegate_noop!(Suivi: ZwpVirtualKeyboardManagerV1);
delegate_noop!(Suivi: ZwpVirtualKeyboardV1);

#[cfg(test)]
mod tests {
    use super::*;

    fn noms(n: &[&str]) -> Vec<String> {
        n.iter().map(|x| (*x).into()).collect()
    }

    #[test]
    fn secrets_et_nos_copies_jamais_lus() {
        assert_eq!(choisir(&noms(&["text/plain", SECRET])), Choix::Secret);
        assert_eq!(choisir(&noms(&["text/plain", MARQUE])), Choix::Ignorer);
        assert_eq!(choisir(&noms(&[])), Choix::Ignorer);
        assert_eq!(choisir(&noms(&["application/x-truc"])), Choix::Ignorer);
    }

    #[test]
    fn meilleur_nom_du_texte() {
        assert_eq!(choisir(&noms(&["STRING", "UTF8_STRING"])), Choix::Lire(vec![(TEXTE, "UTF8_STRING")]));
        assert_eq!(
            choisir(&noms(&["text/html", "text/plain", TEXTE, "image/png"])),
            Choix::Lire(vec![(TEXTE, TEXTE), ("image/png", "image/png"), ("text/html", "text/html")])
        );
    }

    #[test]
    fn lecture_bornee() {
        let envoi = |octets: &'static [u8], ferme: bool| {
            let (ici, mut la_bas) = UnixStream::pair().unwrap();
            la_bas.write_all(octets).unwrap();
            let garde = if ferme { None } else { Some(la_bas) };
            (ici, garde)
        };
        let bref = Duration::from_millis(80);
        assert_eq!(lire(envoi(b"salut", true).0, 5, bref).unwrap(), b"salut");
        assert!(lire(envoi(b"trop long", true).0, 5, bref).is_none());
        // Une appli qui ne termine jamais ne nous retient pas.
        let (ici, _garde) = envoi(b"abc", false);
        let debut = Instant::now();
        assert!(lire(ici, 50, bref).is_none());
        assert!(debut.elapsed() < Duration::from_secs(1));
    }
}
