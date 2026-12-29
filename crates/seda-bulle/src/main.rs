//! Bulle : ouvre un fichier ou un lien douteux dans un espace qui n'existe qu'en mémoire.
//!
//! Aucun droit particulier. bubblewrap construit l'espace, pasta le relie à Internet s'il y
//! a droit, le bureau lui donne un accès isolé à l'écran, et systemd limite sa mémoire.
//! Si l'une de ces protections manque, rien ne s'ouvre.

mod ecran;
mod prison;

use prison::Preparatifs;
use seda_bulle::demande::{AIDE, Demande};
use rustix::process::{Pid, Signal, kill_process};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const MODELES: &str = "/usr/share/seda/bulle";

/// Appelle les programmes par leur chemin complet : le `PATH` peut être piégé.
fn outil(chemin: &str) -> Command {
    let mut c = Command::new(chemin);
    c.stdin(Stdio::null());
    c
}

/// Se relance dans son propre groupe systemd : mémoire et nombre de programmes limités, et
/// visible à part dans Sentinelle.
fn dans_son_groupe(arguments: &[OsString]) {
    let deja = fs::read_to_string("/proc/self/cgroup").unwrap_or_default().contains("/app-org.seda.Bulle-");
    let Ok(moi) = std::env::current_exe() else { return };
    if deja {
        return;
    }
    let unite = format!("--unit=app-org.seda.Bulle-{}.scope", std::process::id());
    let e = Command::new("/usr/bin/systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "--slice=app.slice", &unite])
        .args(["-p", "MemoryMax=4G", "-p", "MemorySwapMax=1G", "-p", "TasksMax=1024", "--"])
        .arg(moi)
        .args(arguments)
        .exec();
    eprintln!("seda-bulle : sans limite de mémoire ({e})");
}

/// Numéro du premier programme de la bulle, donné par bubblewrap.
fn premier(texte: &str) -> Option<u32> {
    let v: serde_json::Value = serde_json::from_str(texte).ok()?;
    v.get("child-pid")?.as_u64().and_then(|p| u32::try_from(p).ok()).filter(|p| *p > 1)
}

/// Attend que bubblewrap ait fini de poser ses murs. Il change une dernière fois d'espace de
/// noms juste avant d'attendre notre feu vert : agir plus tôt viserait le mauvais.
fn attendre_les_murs(pid: u32) -> Result<(), String> {
    let debut = Instant::now();
    while debut.elapsed() < Duration::from_secs(10) {
        let table = fs::read_to_string(format!("/proc/{pid}/uid_map")).map_err(|_| "la bulle s'est arrêtée")?;
        if table.split_whitespace().next() == Some("1000") {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    Err("la bulle ne répond pas".into())
}

/// Entre dans le réseau d'un programme, avec le droit de le régler. Ce droit ne vaut que
/// pour ce réseau-là.
fn dans_le_reseau(pid: u32, options: &[&str]) -> Command {
    let mut c = outil("/usr/bin/nsenter");
    c.args(["--preserve-credentials", "--keep-caps"])
        .args(options)
        .arg(format!("--net=/proc/{pid}/ns/net"))
        .args(["--target", &pid.to_string(), "--"]);
    c
}

/// Lien de la bulle vers Internet. Tout s'arrête quand il disparaît.
#[derive(Default)]
struct Lien {
    gardien: Option<Child>,
    pasta: Option<Pid>,
}

impl Drop for Lien {
    fn drop(&mut self) {
        if let Some(p) = self.pasta {
            let _ = kill_process(p, Signal::TERM);
        }
        if let Some(g) = &mut self.gardien {
            let _ = g.kill();
            let _ = g.wait();
        }
    }
}

/// Relie la bulle à Internet, réseaux privés exclus.
fn relier(pid: u32, dossier: &Path) -> Result<Lien, String> {
    attendre_les_murs(pid)?;
    let mut lien = Lien::default();
    // Un programme immobile garde ouvert l'espace qui possède ce réseau : pasta en a besoin.
    let gardien = dans_le_reseau(pid, &["--user-parent"])
        .args(["/usr/bin/sleep", "infinity"])
        .spawn()
        .map_err(|e| format!("nsenter : {e}"))?;
    let porte = gardien.id();
    lien.gardien = Some(gardien);
    // Le temps qu'il soit entré : son espace n'est alors plus le nôtre.
    let mien = fs::read_link("/proc/self/ns/user").ok();
    let debut = Instant::now();
    while fs::read_link(format!("/proc/{porte}/ns/user")).ok() == mien
        || fs::read_to_string(format!("/proc/{porte}/comm")).is_ok_and(|c| c.trim() != "sleep")
    {
        if debut.elapsed() > Duration::from_secs(5) {
            return Err("le réseau de la bulle est inaccessible".into());
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    let mut ip = dans_le_reseau(porte, &["--user"])
        .args(["/usr/sbin/ip", "-batch", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("nsenter : {e}"))?;
    let ecrit = ip.stdin.take().is_some_and(|mut e| e.write_all(prison::routes().as_bytes()).is_ok());
    // Le réseau local est fermé avant même que la bulle ait une connexion.
    if !(ip.wait().is_ok_and(|s| s.success()) && ecrit) {
        return Err("le réseau local n'a pas pu être fermé".into());
    }

    let fichier = dossier.join("pasta.pid");
    // pasta passe en fond une fois le réseau prêt.
    let s = outil("/usr/bin/pasta").args(prison::options_reseau(&fichier, porte)).output().map_err(|e| format!("pasta : {e}"))?;
    lien.pasta = fs::read_to_string(&fichier).ok().and_then(|t| t.trim().parse().ok()).and_then(Pid::from_raw);
    if s.status.success() && lien.pasta.is_some() {
        Ok(lien)
    } else {
        Err(String::from_utf8_lossy(&s.stderr).lines().last().unwrap_or("pasta a échoué").into())
    }
}

fn preparer(dossier: &Path, reseau: bool) -> std::io::Result<()> {
    fs::set_permissions(dossier, fs::Permissions::from_mode(0o700))?;
    for (nom, contenu) in prison::etc(reseau) {
        fs::write(dossier.join(nom), contenu)?;
    }
    Ok(())
}

fn ouvrir(d: &Demande) -> Result<ExitCode, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .ok_or("Bulle s'ouvre depuis une session du bureau.")?;
    let dossier = tempfile::Builder::new().prefix("seda-bulle-").tempdir_in(base).map_err(|e| e.to_string())?;
    let instance = dossier.path().file_name().unwrap_or_default().to_string_lossy().into_owned();
    preparer(dossier.path(), d.reseau).map_err(|e| e.to_string())?;
    let prise = dossier.path().join("ecran");
    let _entree = ecran::ouvrir(&prise, &instance)?;

    let (info, info_bulle) = ecran::tuyau().map_err(|e| e.to_string())?;
    let (attente_bulle, attente) = ecran::tuyau().map_err(|e| e.to_string())?;
    for bout in [&info_bulle, &attente_bulle] {
        ecran::transmettre(bout).map_err(|e| e.to_string())?;
    }
    let maison = std::env::home_dir().unwrap_or_default();
    let p = Preparatifs {
        dossier: dossier.path(),
        ecran: &prise,
        modeles: Path::new(MODELES),
        cosmic: std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or(Some(maison.join(".config"))).map(|c| c.join("cosmic")),
    };
    let arguments = prison::arguments(
        &d.quoi,
        &p,
        std::env::vars_os(),
        (info_bulle.as_raw_fd(), attente_bulle.as_raw_fd()),
        Path::new("/usr/bin/libreoffice").exists(),
    );
    let mut bulle: Child = Command::new("/usr/bin/bwrap").args(arguments).spawn().map_err(|e| format!("bubblewrap : {e}"))?;
    drop((info_bulle, attente_bulle));

    let mut texte = String::new();
    let _ = File::from(info).take(4096).read_to_string(&mut texte);
    let suite = premier(&texte)
        .ok_or_else(|| "L'espace isolé n'a pas pu être créé.".to_string())
        .and_then(|pid| if d.reseau { relier(pid, dossier.path()) } else { Ok(Lien::default()) });
    let lien = match suite {
        Ok(l) => l,
        Err(e) => {
            // Rien n'a encore démarré dans la bulle : elle attend notre feu vert.
            let _ = bulle.kill();
            let _ = bulle.wait();
            return Err(format!("Rien n'a été ouvert : {e}"));
        }
    };
    let vert = File::from(attente).write_all(b"1");
    let fin = bulle.wait();
    drop(lien);
    vert.map_err(|e| e.to_string())?;
    let code = fin.map_err(|e| e.to_string())?.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1);
    Ok(ExitCode::from(code))
}

/// Sans terminal, l'erreur ne se verrait pas.
fn signaler(texte: &str) {
    eprintln!("{texte}");
    let _ = outil("/usr/bin/notify-send").args(["--app-name=Bulle", "--icon=org.seda.Bulle", "Bulle", texte]).status();
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let d = match Demande::lire(arguments.iter().cloned()) {
        Ok(d) => d,
        Err(e) if e == AIDE => {
            print!("{e}");
            return ExitCode::from(2);
        }
        Err(e) => {
            signaler(&e);
            return ExitCode::from(2);
        }
    };
    dans_son_groupe(&arguments);
    ouvrir(&d).unwrap_or_else(|e| {
        signaler(&e);
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reponse_de_bubblewrap() {
        assert_eq!(premier("{\n    \"child-pid\": 4242,\n    \"net-namespace\": 402653\n}\n"), Some(4242));
        for x in ["", "{}", "{\"child-pid\": 1}", "{\"child-pid\": -5}", "{\"child-pid\": \"4\"}", "{\"child-pid\": 99999999999}"] {
            assert_eq!(premier(x), None, "{x}");
        }
    }
}
