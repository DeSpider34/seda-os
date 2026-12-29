//! Bureau « Toile » : les huit applis posées sur les fils, et la lettre de chaque fil.
//!
//! Les fils tournent comme une horloge, en partant du haut.

use cosmic_config::{Config, ConfigGet, ConfigSet};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::Erreur;

pub const FILS: usize = 8;
const REGLAGE: &str = "org.seda.Toile";
const CLE: &str = "fils";

/// Ce que porte un fil.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Place {
    /// Appli posée ici. `None` : fil vide.
    pub appli: Option<String>,
    /// Laisse la place à une appli ouverte qui n'est pas déjà sur la toile.
    pub souple: bool,
}

pub type Places = [Place; FILS];

/// Applis posées d'office. Les quatre plus utiles ne bougent pas.
#[must_use]
pub fn depart() -> Places {
    [
        ("com.system76.CosmicStore", true),
        ("com.system76.CosmicFiles", false),
        ("firefox", false),
        ("com.system76.CosmicTerm", false),
        ("com.system76.CosmicPlayer", true),
        ("com.system76.CosmicSettings", false),
        ("com.system76.CosmicViewer", true),
        ("com.system76.CosmicEdit", true),
    ]
    .map(|(a, souple)| Place { appli: Some(a.into()), souple })
}

/// Identifiant d'une appli installée : le nom de son fichier, sans rien d'autre.
fn valable(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | ' '))
}

/// Garde toujours huit fils : ce qui manque est vide, ce qui dépasse ou est illisible est ignoré.
fn verifier(lues: Vec<Place>) -> Places {
    let mut lues = lues.into_iter();
    std::array::from_fn(|_| {
        let mut p = lues.next().unwrap_or_default();
        p.appli = p.appli.filter(|a| valable(a));
        p
    })
}

/// Ce que porte chaque fil.
#[must_use]
pub fn places() -> Places {
    Config::new(REGLAGE, crate::VERSION)
        .ok()
        .and_then(|c| c.get::<Vec<Place>>(CLE).ok())
        .map_or_else(depart, verifier)
}

/// Pose une appli déjà ailleurs : les deux fils échangent.
fn placer(places: &mut Places, fil: usize, place: Place) {
    if place.appli.is_some()
        && let Some(avant) = places.iter().position(|p| p.appli == place.appli)
        && avant != fil
    {
        let ancienne = places[fil].appli.clone();
        places[avant].appli = ancienne;
    }
    places[fil] = place;
}

/// Change ce que porte un fil.
///
/// # Errors
/// Si le fil ou l'appli n'existe pas, ou si le réglage ne peut pas être enregistré.
pub fn poser(fil: usize, place: Place) -> Result<Places, Erreur> {
    if fil >= FILS || place.appli.as_deref().is_some_and(|a| !valable(a)) {
        return Err(Erreur::Refus);
    }
    let _verrou = crate::verrou()?;
    let mut p = places();
    placer(&mut p, fil, place);
    Config::new(REGLAGE, crate::VERSION)?.set(CLE, p.to_vec())?;
    Ok(p)
}

/// Appelle `quand_change` à chaque changement des fils, d'où qu'il vienne.
///
/// # Errors
/// Si le dossier de réglages ne peut pas être surveillé.
pub fn surveiller(quand_change: impl Fn(Places) + Send + Sync + 'static) -> Result<impl Send, Erreur> {
    Ok(Config::new(REGLAGE, crate::VERSION)?.watch(move |_, _| quand_change(places()))?)
}

/// Lettres autour du S, telles qu'elles sont imprimées sur ce clavier.
fn lettres_de(clavier: &str) -> [char; FILS] {
    match clavier.split(',').next().unwrap_or("").trim() {
        "fr" | "be" => ['Z', 'E', 'D', 'C', 'X', 'W', 'Q', 'A'],
        "de" | "at" | "ch" | "cz" | "sk" | "hu" | "si" | "hr" => ['W', 'E', 'D', 'C', 'X', 'Y', 'A', 'Q'],
        _ => ['W', 'E', 'D', 'C', 'X', 'Z', 'A', 'Q'],
    }
}

/// Seule partie utile du réglage de clavier du bureau.
#[derive(Deserialize)]
struct Clavier {
    #[serde(default)]
    layout: String,
}

#[must_use]
pub fn lettres() -> [char; FILS] {
    let bureau = Config::new(crate::COMPOSITEUR, crate::VERSION)
        .ok()
        .and_then(|c| c.get::<Clavier>("xkb_config").ok())
        .map(|c| c.layout)
        .filter(|l| !l.is_empty());
    let clavier = bureau.or_else(|| {
        let t = fs::read_to_string("/etc/default/keyboard").ok()?;
        t.lines().find_map(|l| Some(l.strip_prefix("XKBLAYOUT=")?.trim_matches('"').to_string()))
    });
    lettres_de(clavier.as_deref().unwrap_or("fr"))
}

/// Dossiers habituels de la personne, dans sa langue : nom affiché et chemin.
#[must_use]
pub fn dossiers() -> Vec<(String, PathBuf)> {
    let Some(maison) = env::home_dir() else { return Vec::new() };
    let config = maison.join(".config/user-dirs.dirs");
    let texte = fs::read_to_string(config).unwrap_or_default();
    ["DOCUMENTS", "PICTURES", "DOWNLOAD"]
        .into_iter()
        .filter_map(|d| dossier_de(&texte, d, &maison))
        .filter(|p| p.is_dir())
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), p)))
        .collect()
}

fn dossier_de(texte: &str, nom: &str, maison: &Path) -> Option<PathBuf> {
    let cle = format!("XDG_{nom}_DIR=");
    let valeur = texte.lines().find_map(|l| l.trim().strip_prefix(&cle))?.trim().trim_matches('"');
    let p = match valeur.strip_prefix("$HOME/") {
        Some(reste) => maison.join(reste),
        None => PathBuf::from(valeur),
    };
    // « $HOME/ » seul veut dire que ce dossier n'existe pas pour cette personne.
    (p.is_absolute() && p != maison && p != maison.join("")).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &str, souple: bool) -> Place {
        Place { appli: Some(a.into()), souple }
    }

    #[test]
    fn lecture_prudente() {
        let v = verifier(vec![p("firefox", true), p("../../etc/passwd", false), p("a;b", true), p("org.gnome.Maps", false)]);
        assert_eq!(v[0], p("firefox", true));
        assert_eq!(v[1].appli, None, "un chemin n'est pas une appli");
        assert_eq!(v[2], Place { appli: None, souple: true });
        assert_eq!(v[3].appli.as_deref(), Some("org.gnome.Maps"));
        assert!(v[4..].iter().all(|p| *p == Place::default()));
        assert_eq!(verifier(depart().to_vec()), depart());
        assert_eq!(verifier(vec![p("x", false); 20]).len(), FILS);
    }

    #[test]
    fn une_appli_n_est_jamais_deux_fois() {
        let mut t = depart();
        placer(&mut t, 6, p("discord", false));
        assert_eq!(t[6], p("discord", false));
        // Firefox passe à gauche : Discord prend sa place, chaque fil garde son genre.
        placer(&mut t, 6, p("firefox", false));
        assert_eq!((t[6].appli.as_deref(), t[2].appli.as_deref()), (Some("firefox"), Some("discord")));
        // Rendre souple sans changer d'appli.
        placer(&mut t, 6, p("firefox", true));
        assert_eq!(t[6], p("firefox", true));
        placer(&mut t, 6, Place { appli: None, souple: true });
        assert_eq!(t[6].appli, None);
        assert_eq!(t.iter().filter(|x| x.appli.as_deref() == Some("firefox")).count(), 0);
    }

    #[test]
    fn lettres_selon_le_clavier() {
        assert_eq!(lettres_de("fr,us")[0], 'Z');
        assert_eq!(lettres_de("us")[0], 'W');
        assert_eq!(lettres_de("de")[5], 'Y');
        for c in ["fr", "us", "de"] {
            let mut l = lettres_de(c).to_vec();
            l.sort_unstable();
            l.dedup();
            assert_eq!(l.len(), FILS);
            assert!(!l.contains(&'S'));
        }
    }

    #[test]
    fn dossiers_de_la_personne() {
        let t = "# commentaire\nXDG_DOCUMENTS_DIR=\"$HOME/Mes documents\"\nXDG_PICTURES_DIR=\"$HOME/\"\nXDG_DOWNLOAD_DIR=\"/data/t\"\n";
        let m = Path::new("/home/a");
        assert_eq!(dossier_de(t, "DOCUMENTS", m), Some("/home/a/Mes documents".into()));
        assert_eq!(dossier_de(t, "PICTURES", m), None);
        assert_eq!(dossier_de(t, "DOWNLOAD", m), Some("/data/t".into()));
        assert_eq!(dossier_de(t, "VIDEOS", m), None);
    }
}
