//! Canal entre le raccourci clavier et le programme resté ouvert : une prise dans le
//! dossier privé de la session, que les autres comptes ne peuvent pas atteindre.

use crate::Demande;
use futures::SinkExt;
use futures::channel::mpsc::Sender;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs, thread};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixListener;

fn chemin() -> Option<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute() && d.is_dir())
        .map(|d| d.join("seda-volets"))
}

/// Demande reçue, avec le jeton qui autorise une appli à passer devant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Appel {
    pub demande: Demande,
    pub jeton: Option<String>,
}

/// Les jetons du bureau n'ont que ces caractères. Un autre texte est ignoré.
fn jeton_valable(j: &str) -> bool {
    !j.is_empty() && j.len() <= 128 && j.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn ecrire(demande: Demande, jeton: Option<&str>) -> String {
    format!("{}|{}\n", demande.texte(), jeton.filter(|j| jeton_valable(j)).unwrap_or(""))
}

fn lire(texte: &str) -> Option<Appel> {
    let (demande, jeton) = texte.trim_end().split_once('|')?;
    Some(Appel {
        demande: Demande::lire(demande)?,
        jeton: Some(jeton).filter(|j| jeton_valable(j)).map(Into::into),
    })
}

fn envoyer(demande: Demande, jeton: Option<&str>) -> bool {
    let Some(mut prise) = chemin().and_then(|c| UnixStream::connect(c).ok()) else { return false };
    let delai = Some(Duration::from_millis(1500));
    let _ = prise.set_read_timeout(delai);
    let _ = prise.set_write_timeout(delai);
    let mut reponse = [0_u8; 2];
    // En un seul envoi : l'autre côté répond et raccroche dès la fin de la ligne.
    prise.write_all(ecrire(demande, jeton).as_bytes()).is_ok()
        && prise.read_exact(&mut reponse).is_ok()
        && &reponse == b"ok"
}

/// Demande l'ouverture. S'il ne tourne pas, le programme est relancé une fois.
pub fn demander(demande: Demande, jeton: Option<&str>) -> bool {
    if envoyer(demande, jeton) {
        return true;
    }
    let lance = Command::new("/usr/bin/systemctl")
        .args(["--user", "restart", "seda-volets.service"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    lance
        && (0..20).any(|_| {
            thread::sleep(Duration::from_millis(100));
            envoyer(demande, jeton)
        })
}

/// Reçoit les demandes, une par connexion, tant que le programme tourne.
pub async fn ecouter(mut vers: Sender<Appel>) {
    let Some(chemin) = chemin() else { return };
    // Reste d'un arrêt brutal. Si un autre exemplaire tourne, il garde sa prise ouverte
    // et systemd n'en lance de toute façon qu'un seul.
    let _ = fs::remove_file(&chemin);
    let prise = match UnixListener::bind(&chemin) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("seda-volets : {} : {e}", chemin.display());
            return;
        }
    };
    loop {
        let Ok((mut client, _)) = prise.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let mut recu = [0_u8; 256];
        let lecture = tokio::time::timeout(Duration::from_millis(500), client.read(&mut recu)).await;
        let Ok(Ok(n)) = lecture else { continue };
        let Some(appel) = str::from_utf8(&recu[..n]).ok().and_then(lire) else { continue };
        if vers.send(appel).await.is_err() {
            return;
        }
        let _ = client.write_all(b"ok").await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_transmis_ou_ignore() {
        let a = lire(&ecrire(Demande::Fil(2), Some("abc-12_3"))).unwrap();
        assert_eq!((a.demande, a.jeton.as_deref()), (Demande::Fil(2), Some("abc-12_3")));
        for j in [None, Some(""), Some("a b"), Some("a|b"), Some("a\nlanceur|")] {
            assert_eq!(lire(&ecrire(Demande::RoueTenue, j)).unwrap().jeton, None, "{j:?}");
        }
        assert_eq!(lire("lanceur"), None);
        assert_eq!(lire("autre|x"), None);
    }
}
