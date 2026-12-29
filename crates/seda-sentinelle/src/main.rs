//! Service privilégié de Sentinelle. Il garde la liste des applis coupées et tient les
//! règles nftables à jour quand elles démarrent ou s'arrêtent.
//!
//! Le noyau lui dit qui parle : chacun ne peut agir que sur ses propres applis.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::inotify;
use rustix::net::sockopt::socket_peercred;
use seda_sentinelle::coupures::{Groupe, Memoire, groupes, regles};
use seda_sentinelle::noms::Noms;
use seda_sentinelle::{DEMANDE, Demande, PRISE, applis};
use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

const CGROUPES: &str = "/sys/fs/cgroup";
const MEMOIRE: &str = "/var/lib/seda-sentinelle";

fn poser(regles: &str) -> io::Result<()> {
    let mut nft = Command::new("/usr/sbin/nft")
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut entree) = nft.stdin.take() {
        entree.write_all(regles.as_bytes())?;
    }
    let fin = nft.wait_with_output()?;
    if fin.status.success() {
        return Ok(());
    }
    let e = String::from_utf8_lossy(&fin.stderr);
    Err(io::Error::other(e.lines().next().unwrap_or("nft a échoué").chars().take(300).collect::<String>()))
}

struct Service {
    memoire: Memoire,
    noms: Noms,
    veille: OwnedFd,
    /// Personnes dont le dossier d'applis est surveillé.
    suivies: BTreeMap<u32, i32>,
    /// Groupes visés par les règles en place. `None` tant que rien n'est posé.
    en_place: Option<Vec<Groupe>>,
}

impl Service {
    fn nouveau() -> io::Result<Self> {
        Ok(Self {
            memoire: Memoire::nouvelle(MEMOIRE),
            noms: Noms::default(),
            veille: inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?,
            suivies: BTreeMap::new(),
            en_place: None,
        })
    }

    /// Surveille les personnes concernées. Vrai si l'une d'elles n'a pas encore de session.
    fn suivre(&mut self) -> bool {
        let voulues = self.memoire.personnes();
        let partis: Vec<u32> = self.suivies.keys().copied().filter(|u| !voulues.contains(u)).collect();
        for u in partis {
            if let Some(w) = self.suivies.remove(&u) {
                let _ = inotify::remove_watch(&self.veille, w);
            }
        }
        for u in &voulues {
            if !self.suivies.contains_key(u) {
                let dossier = Path::new(CGROUPES).join(applis::dossier(*u));
                let quoi = inotify::WatchFlags::CREATE | inotify::WatchFlags::ONLYDIR;
                if let Ok(w) = inotify::add_watch(&self.veille, &dossier, quoi) {
                    self.suivies.insert(*u, w);
                }
            }
        }
        self.suivies.len() < voulues.len()
    }

    /// Vide la file des changements. Une session fermée emporte sa surveillance.
    fn vider_la_veille(&mut self) {
        let mut tampon = [MaybeUninit::uninit(); 4096];
        let mut lecteur = inotify::Reader::new(&self.veille, &mut tampon);
        while let Ok(e) = lecteur.next() {
            if e.events().contains(inotify::ReadFlags::IGNORED) {
                self.suivies.retain(|_, w| *w != e.wd());
            }
        }
    }

    /// Remet les règles d'accord avec ce qui tourne.
    fn accorder(&mut self) -> io::Result<()> {
        // Un groupe peut disparaître entre la lecture et la règle : on relit et on recommence.
        let mut dernier = Ok(());
        for _ in 0..5 {
            let vises: Vec<Groupe> = self
                .memoire
                .personnes()
                .into_iter()
                .flat_map(|u| groupes(Path::new(CGROUPES), u, &self.memoire.lire(u)))
                .collect();
            if self.en_place.as_ref() == Some(&vises) {
                return Ok(());
            }
            dernier = poser(&regles(&vises));
            if dernier.is_ok() {
                self.en_place = Some(vises);
                return Ok(());
            }
        }
        dernier
    }

    fn repondre(&mut self, d: Demande, uid: u32) -> io::Result<String> {
        match d {
            Demande::Liste => Ok(self.memoire.lire(uid).iter().map(|c| format!("{c}\n")).collect()),
            Demande::Changer(cle, coupee) => {
                self.memoire.changer(uid, &cle, coupee)?;
                self.suivre();
                self.accorder()?;
                Ok("ok\n".into())
            }
            Demande::Noms(ips) => {
                if ips.iter().any(|ip| self.noms.de(*ip).is_none()) {
                    let cache = Command::new("/usr/bin/resolvectl")
                        .args(["show-cache", "--json=short"])
                        .stdin(Stdio::null())
                        .stderr(Stdio::null())
                        .output()?;
                    self.noms.apprendre(&String::from_utf8_lossy(&cache.stdout));
                }
                Ok(ips.iter().filter_map(|ip| Some(format!("{ip} {}\n", self.noms.de(*ip)?))).collect())
            }
        }
    }

    fn servir(&mut self, prise: &UnixStream) -> io::Result<()> {
        let uid = socket_peercred(prise)?.uid.as_raw();
        prise.set_read_timeout(Some(Duration::from_millis(500)))?;
        prise.set_write_timeout(Some(Duration::from_millis(500)))?;
        let mut ligne = String::new();
        BufReader::new(prise.take(DEMANDE)).read_line(&mut ligne)?;
        let reponse = match Demande::lire(&ligne) {
            Some(d) => self.repondre(d, uid).unwrap_or_else(|e| format!("erreur {e}\n")),
            None => "erreur demande inconnue\n".into(),
        };
        let mut sortie = prise;
        sortie.write_all(reponse.as_bytes())
    }
}

fn servir_toujours() -> io::Result<()> {
    let _ = fs::remove_file(PRISE);
    let prise = UnixListener::bind(PRISE)?;
    // Ouverte à tous : c'est l'identité donnée par le noyau qui compte.
    fs::set_permissions(PRISE, Permissions::from_mode(0o666))?;
    prise.set_nonblocking(true)?;
    let mut s = Service::nouveau()?;
    loop {
        let attente = s.suivre();
        if let Err(e) = s.accorder() {
            eprintln!("règles : {e}");
        }
        // Avant l'ouverture d'une session, son dossier n'existe pas encore : on repasse.
        let delai = Timespec { tv_sec: if attente { 0 } else { 60 }, tv_nsec: if attente { 400_000_000 } else { 0 } };
        let mut file = [PollFd::new(&prise, PollFlags::IN), PollFd::new(&s.veille, PollFlags::IN)];
        match poll(&mut file, Some(&delai)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(e) => return Err(e.into()),
        }
        s.vider_la_veille();
        s.accorder().unwrap_or_else(|e| eprintln!("règles : {e}"));
        while let Ok((client, _)) = prise.accept() {
            if let Err(e) = s.servir(&client) {
                eprintln!("demande : {e}");
            }
        }
    }
}

fn main() -> ExitCode {
    if !rustix::process::geteuid().is_root() {
        eprintln!("Ce service est lancé par systemd : systemctl status seda-sentinelle");
        return ExitCode::FAILURE;
    }
    match servir_toujours() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Sentinelle : {e}");
            ExitCode::FAILURE
        }
    }
}
