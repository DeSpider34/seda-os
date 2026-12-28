//! Gestes au pavé tactile pour Seda OS.
//!
//! Le programme tourne sans privilège, dans la session. Une règle udev ne lui
//! ouvre que les pavés tactiles, jamais les claviers : il ne peut donc pas
//! servir à enregistrer la frappe.

mod config;
mod geste;

use config::Config;
use geste::{Geste, Reconnaissance};
use input::event::gesture::{
    GestureEndEvent, GestureEvent, GestureEventCoordinates, GestureEventTrait, GestureHoldEvent,
    GesturePinchEvent, GesturePinchEventTrait, GestureSwipeEvent,
};
use input::{Device, Event, Libinput, LibinputInterface};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

struct Acces;

impl LibinputInterface for Acces {
    fn open_restricted(&mut self, chemin: &Path, options: i32) -> Result<OwnedFd, i32> {
        // Seconde barrière, en plus de la règle udev.
        if !est_pave_tactile(chemin) {
            return Err(-rustix::io::Errno::ACCESS.raw_os_error());
        }
        OpenOptions::new()
            .read(true)
            .custom_flags(options & !0o3)
            .open(chemin)
            .map(Into::into)
            .map_err(|e| -e.raw_os_error().unwrap_or(1))
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        drop(File::from(fd));
    }
}

/// Interroge la base udev, sans lire le périphérique lui-même.
fn est_pave_tactile(chemin: &Path) -> bool {
    let Ok(infos) = fs::metadata(chemin) else {
        return false;
    };
    let r = infos.rdev();
    let base = format!("/run/udev/data/c{}:{}", rustix::fs::major(r), rustix::fs::minor(r));
    fs::read_to_string(base).is_ok_and(|t| t.lines().any(|l| l == "E:ID_INPUT_TOUCHPAD=1"))
}

/// Ajoute les pavés branchés et oublie ceux qui ont disparu.
fn actualiser(libinput: &mut Libinput, connus: &mut HashMap<PathBuf, Device>) {
    connus.retain(|chemin, _| chemin.exists());
    let Ok(dossier) = fs::read_dir("/dev/input") else {
        return;
    };
    for chemin in dossier.flatten().map(|e| e.path()) {
        let evenement = chemin
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("event"));
        if evenement
            && !connus.contains_key(&chemin)
            && est_pave_tactile(&chemin)
            && let Some(pave) = chemin.to_str().and_then(|c| libinput.path_add_device(c))
        {
            eprintln!("Pavé tactile : {}", pave.name());
            connus.insert(chemin, pave);
        }
    }
}

fn reconnaitre(etat: &mut Reconnaissance, evenement: &GestureEvent) -> Option<Geste> {
    match evenement {
        GestureEvent::Swipe(e) => match e {
            GestureSwipeEvent::Begin(e) => etat.balayage_debut(e.finger_count()),
            GestureSwipeEvent::Update(e) => return etat.balayage(e.dx(), e.dy()),
            _ => etat.fin(),
        },
        GestureEvent::Pinch(e) => match e {
            GesturePinchEvent::Begin(e) => etat.pincement_debut(e.finger_count()),
            GesturePinchEvent::Update(e) => return etat.pincement(e.scale()),
            _ => etat.fin(),
        },
        GestureEvent::Hold(e) => match e {
            GestureHoldEvent::Begin(e) => etat.maintien_debut(e.finger_count(), e.time()),
            GestureHoldEvent::End(e) => return etat.maintien_fin(e.time(), e.cancelled()),
            _ => {}
        },
        _ => {}
    }
    None
}

/// Passe par `systemd-run` : l'appli lancée n'hérite pas du bac à sable du service.
fn lancer(arguments: &[&str]) {
    if arguments.is_empty() {
        return;
    }
    let resultat = Command::new("systemd-run")
        .args(["--user", "--collect", "--quiet", "--"])
        .args(arguments)
        .stdin(Stdio::null())
        .status();
    match resultat {
        Ok(s) if s.success() => {}
        Ok(s) => eprintln!("{} : {s}", arguments[0]),
        Err(e) => eprintln!("{} : {e}", arguments[0]),
    }
}

fn boucle(config: &Config) -> Result<(), Box<dyn std::error::Error>> {
    let mut libinput = Libinput::new_from_path(Acces);
    let mut connus = HashMap::new();
    let mut etat = Reconnaissance::default();
    let attente = Timespec { tv_sec: 5, tv_nsec: 0 };
    loop {
        actualiser(&mut libinput, &mut connus);
        loop {
            let prets = {
                let mut fds = [PollFd::new(&libinput, PollFlags::IN)];
                match poll(&mut fds, Some(&attente)) {
                    Ok(n) => n,
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(e) => return Err(e.into()),
                }
            };
            if prets == 0 {
                break;
            }
            libinput.dispatch()?;
            for evenement in &mut libinput {
                if let Event::Gesture(g) = evenement
                    && let Some(geste) = reconnaitre(&mut etat, &g)
                    && let Some(action) = config.gestes.get(&geste)
                {
                    lancer(&action.arguments());
                }
            }
        }
    }
}

fn main() -> ExitCode {
    let config = match Config::charger() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Configuration illisible. {e}");
            return ExitCode::FAILURE;
        }
    };
    if std::env::args().nth(1).as_deref() == Some("--verifier") {
        println!("Configuration valide : {} gestes", config.gestes.len());
        return ExitCode::SUCCESS;
    }
    match boucle(&config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
