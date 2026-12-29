//! Lecture de la configuration : `~/.config/seda/gestes.toml` complète et
//! remplace, geste par geste, `/etc/seda/gestes.toml`.

use crate::geste::Geste;
use serde::Deserialize;
use std::{collections::HashMap, env, fs, io, path::PathBuf};

const SYSTEME: &str = "/etc/seda/gestes.toml";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Integree {
    Rien,
    Espaces,
    Recherche,
    Fenetres,
    Applications,
    Terminal,
    Fichiers,
    Reglages,
    Capture,
    Verrouiller,
    LecturePause,
    PisteSuivante,
    PistePrecedente,
    CouperSon,
    CouperMicro,
}

/// Une action connue, ou une commande libre sous forme de liste. Rien ne passe
/// par un shell : il n'y a donc pas d'injection possible par les arguments.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(untagged)]
pub enum Action {
    Integree(Integree),
    Commande(Vec<String>),
}

impl Action {
    pub fn arguments(&self) -> Vec<&str> {
        match self {
            Self::Commande(c) => c.iter().map(String::as_str).collect(),
            Self::Integree(i) => match i {
                Integree::Rien => vec![],
                Integree::Espaces => vec!["cosmic-workspaces"],
                Integree::Recherche => vec!["seda-volets", "lanceur"],
                Integree::Fenetres => vec!["cosmic-launcher", "alt-tab"],
                Integree::Applications => vec!["seda-volets", "lanceur"],
                Integree::Terminal => vec!["cosmic-term"],
                Integree::Fichiers => vec!["cosmic-files"],
                Integree::Reglages => vec!["cosmic-settings"],
                Integree::Capture => vec!["cosmic-screenshot"],
                Integree::Verrouiller => vec!["loginctl", "lock-session"],
                Integree::LecturePause => vec!["playerctl", "play-pause"],
                Integree::PisteSuivante => vec!["playerctl", "next"],
                Integree::PistePrecedente => vec!["playerctl", "previous"],
                Integree::CouperSon => vec!["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
                Integree::CouperMicro => {
                    vec!["wpctl", "set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"]
                }
            },
        }
    }
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub gestes: HashMap<Geste, Action>,
}

impl Config {
    pub fn charger() -> Result<Self, String> {
        let perso = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|h| h.join(".config")))
            .map(|d| d.join("seda/gestes.toml"));
        let mut config = Self::default();
        for chemin in [Some(PathBuf::from(SYSTEME)), perso].into_iter().flatten() {
            match fs::read_to_string(&chemin) {
                Ok(texte) => {
                    let lu: Self = toml::from_str(&texte)
                        .map_err(|e| format!("{} : {e}", chemin.display()))?;
                    config.gestes.extend(lu.gestes);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{} : {e}", chemin.display())),
            }
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_livree_valide() {
        let c: Config =
            toml::from_str(include_str!("../../../rootfs/etc/seda/gestes.toml")).unwrap();
        assert_eq!(c.gestes.len(), 10, "tous les gestes sont définis");
    }

    #[test]
    fn commande_libre_et_erreurs() {
        let c: Config = toml::from_str("[gestes]\n3-haut = [\"firefox\", \"--new-window\"]").unwrap();
        assert_eq!(c.gestes[&Geste::TroisHaut].arguments(), ["firefox", "--new-window"]);
        assert!(toml::from_str::<Config>("[gestes]\n4-gauche = \"terminal\"").is_err());
        assert!(toml::from_str::<Config>("[gestes]\n3-haut = \"nimporte-quoi\"").is_err());
    }
}
