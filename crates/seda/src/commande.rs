//! Lance un programme du système avec un délai maximal. Un service bloqué ne doit
//! jamais figer une fenêtre.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DELAI: Duration = Duration::from_secs(4);
/// Aucune des réponses attendues n'approche cette taille.
const TAILLE: u64 = 256 * 1024;

fn attendre(enfant: &mut Child, delai: Duration) -> io::Result<bool> {
    let debut = Instant::now();
    let mut pause = Duration::from_millis(2);
    loop {
        if let Some(fin) = enfant.try_wait()? {
            return Ok(fin.success());
        }
        if debut.elapsed() > delai {
            let _ = enfant.kill();
            let _ = enfant.wait();
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(40));
    }
}

/// Réponse du programme, ou `None` s'il manque, échoue ou tarde trop.
#[must_use]
pub fn lire(programme: &str, arguments: &[&str]) -> Option<String> {
    lire_avant(programme, arguments, DELAI)
}

/// Comme [`lire`], avec son propre délai.
#[must_use]
pub fn lire_avant(programme: &str, arguments: &[&str], delai: Duration) -> Option<String> {
    let mut enfant = Command::new(programme)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sortie = enfant.stdout.take()?;
    // Lu à part : un programme bavard se bloquerait sinon en attendant qu'on le lise.
    let lecteur = thread::spawn(move || {
        let mut texte = Vec::new();
        let _ = sortie.take(TAILLE).read_to_end(&mut texte);
        texte
    });
    let bon = attendre(&mut enfant, delai).unwrap_or(false);
    if !bon {
        return None;
    }
    Some(String::from_utf8_lossy(&lecteur.join().ok()?).into_owned())
}

/// Vrai si le programme a réussi.
#[must_use]
pub fn faire(programme: &str, arguments: &[&str]) -> bool {
    lire(programme, arguments).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reponse_echec_et_absence() {
        assert_eq!(lire("/bin/echo", &["soie"]).as_deref(), Some("soie\n"));
        assert_eq!(lire("/bin/false", &[]), None);
        assert_eq!(lire("/n/existe/pas", &[]), None);
        assert!(faire("/bin/true", &[]));
    }

    #[test]
    fn un_programme_bloque_est_arrete() {
        let debut = Instant::now();
        assert_eq!(lire_avant("/bin/sleep", &["30"], Duration::from_millis(80)), None);
        assert!(debut.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn une_reponse_trop_longue_est_coupee() {
        let t = lire("/usr/bin/head", &["-c", "900000", "/dev/zero"]);
        assert!(t.is_none_or(|t| t.len() as u64 <= TAILLE));
    }
}
