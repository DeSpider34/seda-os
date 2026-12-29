//! Centre de contrôle : état du matériel et réglages rapides.
//!
//! Tout passe par les services du système (NetworkManager, BlueZ, WirePlumber, logind),
//! avec les droits de la personne. Rien ici ne demande le mot de passe.

use crate::Erreur;
use crate::commande::{faire, lire, lire_avant};
use cosmic_config::{Config, ConfigGet, ConfigSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, thread};

const NOTIFICATIONS: &str = "com.system76.CosmicNotifications";
const SORTIE: &str = "@DEFAULT_AUDIO_SINK@";
const MICRO: &str = "@DEFAULT_AUDIO_SOURCE@";
const SESSION: [&str; 3] =
    ["org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session"];
const ENERGIE: [&str; 3] =
    ["net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profil {
    Economie,
    Equilibre,
    Performance,
}

impl Profil {
    pub const TOUS: [Self; 3] = [Self::Economie, Self::Equilibre, Self::Performance];

    const fn nom(self) -> &'static str {
        match self {
            Self::Economie => "power-saver",
            Self::Equilibre => "balanced",
            Self::Performance => "performance",
        }
    }

    #[must_use]
    pub const fn titre(self) -> &'static str {
        match self {
            Self::Economie => "Économie",
            Self::Equilibre => "Équilibré",
            Self::Performance => "Performance",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wifi {
    pub actif: bool,
    pub reseau: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Bluetooth {
    pub actif: bool,
    pub appareils: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Son {
    /// De 0 à 1. Peut dépasser 1 si la personne l'a poussé ailleurs.
    pub volume: f32,
    pub muet: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Batterie {
    pub charge: u8,
    pub branchee: bool,
}

/// `None` : ce matériel n'existe pas ici, ou ne répond pas. Il n'est pas affiché.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Etat {
    pub wifi: Option<Wifi>,
    pub bluetooth: Option<Bluetooth>,
    pub son: Option<Son>,
    pub micro: Option<Son>,
    pub luminosite: Option<f32>,
    pub batterie: Option<Batterie>,
    pub profil: Option<Profil>,
    pub silence: bool,
}

/// Coupe sur « : », sauf « \: » que nmcli met dans les noms de réseau.
fn champs(ligne: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut lettres = ligne.chars();
    while let Some(c) = lettres.next() {
        match c {
            '\\' => v.last_mut().expect("jamais vide").extend(lettres.next()),
            ':' => v.push(String::new()),
            _ => v.last_mut().expect("jamais vide").push(c),
        }
    }
    v
}

/// `nmcli -t -f WIFI radio`, puis `nmcli -t -f TYPE,STATE,CONNECTION device`.
fn lire_wifi(radio: &str, appareils: &str) -> Option<Wifi> {
    let mut present = false;
    let mut reseau = None;
    for l in appareils.lines().map(champs) {
        if l.first().is_some_and(|t| t == "wifi") {
            present = true;
            if l.get(1).is_some_and(|e| e.starts_with("connected")) {
                reseau = l.get(2).filter(|n| !n.is_empty()).cloned();
            }
        }
    }
    present.then(|| Wifi { actif: radio.trim() == "enabled", reseau })
}

/// Réponse de `wpctl get-volume` : « Volume: 0.45 [MUTED] ».
fn lire_son(texte: &str) -> Option<Son> {
    let reste = texte.trim().strip_prefix("Volume:")?.trim();
    let volume: f32 = reste.split_whitespace().next()?.parse().ok()?;
    (volume.is_finite() && volume >= 0.0).then(|| Son { volume, muet: reste.contains("[MUTED]") })
}

/// « Device AA:BB:CC:DD:EE:FF Casque de Nour ».
fn lire_appareils(texte: &str) -> Vec<String> {
    texte
        .lines()
        .filter_map(|l| l.strip_prefix("Device ")?.split_once(' ').map(|(_, nom)| nom.trim().to_string()))
        .filter(|n| !n.is_empty())
        .collect()
}

/// `busctl get-property` : « s "balanced" ».
fn lire_profil(texte: &str) -> Option<Profil> {
    let nom = texte.trim().strip_prefix("s \"")?.strip_suffix('"')?;
    Profil::TOUS.into_iter().find(|p| p.nom() == nom)
}

fn nombre(chemin: &Path) -> Option<u32> {
    fs::read_to_string(chemin).ok()?.trim().parse().ok()
}

/// Écran intégré : dossier et valeur maximale.
fn ecran(racine: &Path) -> Option<(PathBuf, u32)> {
    fs::read_dir(racine)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let max = nombre(&e.path().join("max_brightness")).filter(|m| *m > 0)?;
            // Le pilote de la carte graphique d'abord, puis le plus précis.
            let natif = fs::read_to_string(e.path().join("type")).is_ok_and(|t| t.trim() == "raw");
            Some((natif, max, e.path()))
        })
        .max()
        .map(|(_, max, chemin)| (chemin, max))
}

fn lire_luminosite(racine: &Path) -> Option<f32> {
    let (chemin, max) = ecran(racine)?;
    #[allow(clippy::cast_precision_loss)]
    let v = nombre(&chemin.join("brightness"))? as f32 / max as f32;
    Some(v.clamp(0.0, 1.0))
}

fn lire_batterie(racine: &Path) -> Option<Batterie> {
    fs::read_dir(racine).ok()?.flatten().find_map(|e| {
        let lire = |f: &str| fs::read_to_string(e.path().join(f)).ok().map(|t| t.trim().to_string());
        // Une souris sans fil a aussi une batterie, notée « Device ».
        if lire("type")? != "Battery" || lire("scope").is_some_and(|s| s == "Device") {
            return None;
        }
        let charge = lire("capacity")?.parse::<u8>().ok()?.min(100);
        Some(Batterie { charge, branchee: lire("status").is_some_and(|s| s != "Discharging") })
    })
}

const ECRANS: &str = "/sys/class/backlight";

fn busctl(objet: [&str; 3], action: &str, reste: &[&str]) -> Option<String> {
    let mut a = vec!["--system", action];
    a.extend(objet);
    a.extend(reste);
    lire("/usr/bin/busctl", &a)
}

/// Lit tout, en même temps : le plus lent des services fixe la durée totale.
#[must_use]
pub fn etat() -> Etat {
    // Pour dessiner le volet sans le matériel, seulement dans les versions d'essai.
    #[cfg(debug_assertions)]
    if std::env::var_os("SEDA_DEMO").is_some() {
        return Etat {
            wifi: Some(Wifi { actif: true, reseau: Some("Livebox du salon".into()) }),
            bluetooth: Some(Bluetooth { actif: true, appareils: vec!["Casque".into()] }),
            son: Some(Son { volume: 0.64, muet: false }),
            micro: Some(Son { volume: 1.0, muet: true }),
            luminosite: Some(0.82),
            batterie: Some(Batterie { charge: 87, branchee: false }),
            profil: Some(Profil::Equilibre),
            silence: false,
        };
    }
    let court = Duration::from_millis(1500);
    thread::scope(|s| {
        let wifi = s.spawn(move || {
            let radio = lire_avant("/usr/bin/nmcli", &["-t", "-f", "WIFI", "radio"], court)?;
            let appareils =
                lire_avant("/usr/bin/nmcli", &["-t", "-f", "TYPE,STATE,CONNECTION", "device"], court)?;
            lire_wifi(&radio, &appareils)
        });
        let bluetooth = s.spawn(move || {
            fs::read_dir("/sys/class/bluetooth").ok()?.next()?.ok()?;
            let etat = lire_avant("/usr/bin/bluetoothctl", &["show"], court)?;
            let actif = etat.lines().any(|l| l.trim() == "Powered: yes");
            let appareils = if actif {
                lire_avant("/usr/bin/bluetoothctl", &["devices", "Connected"], court).unwrap_or_default()
            } else {
                String::new()
            };
            Some(Bluetooth { actif, appareils: lire_appareils(&appareils) })
        });
        let son = s.spawn(move || lire_son(&lire_avant("/usr/bin/wpctl", &["get-volume", SORTIE], court)?));
        let micro = s.spawn(move || lire_son(&lire_avant("/usr/bin/wpctl", &["get-volume", MICRO], court)?));
        let profil = s.spawn(|| lire_profil(&busctl(ENERGIE, "get-property", &["ActiveProfile"])?));
        Etat {
            wifi: wifi.join().ok().flatten(),
            bluetooth: bluetooth.join().ok().flatten(),
            son: son.join().ok().flatten(),
            micro: micro.join().ok().flatten(),
            profil: profil.join().ok().flatten(),
            luminosite: lire_luminosite(Path::new(ECRANS)),
            batterie: lire_batterie(Path::new("/sys/class/power_supply")),
            silence: Config::new(NOTIFICATIONS, 1)
                .ok()
                .and_then(|c| c.get("do_not_disturb").ok())
                .unwrap_or(false),
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reglage {
    Wifi(bool),
    Bluetooth(bool),
    Volume(f32),
    Muet(bool),
    MicroCoupe(bool),
    Luminosite(f32),
    Profil(Profil),
    Silence(bool),
}

const fn oui(v: bool) -> &'static str {
    if v { "on" } else { "off" }
}

const fn un(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}

/// L'écran ne descend jamais jusqu'au noir : on ne pourrait plus le rallumer.
fn valeur_ecran(voulu: f32, max: u32) -> u32 {
    let v = if voulu.is_finite() { voulu.clamp(0.04, 1.0) } else { 0.5 };
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (v * max as f32).round() as u32;
    n.clamp(1, max)
}

/// Applique un réglage.
///
/// # Errors
/// Si le service concerné refuse ou ne répond pas.
pub fn regler(r: Reglage) -> Result<(), Erreur> {
    let bon = match r {
        Reglage::Wifi(v) => faire("/usr/bin/nmcli", &["radio", "wifi", oui(v)]),
        Reglage::Bluetooth(v) => {
            if v {
                // Coupé par une touche du clavier : bluetoothctl ne peut rien tant qu'il l'est.
                let _ = faire("/usr/sbin/rfkill", &["unblock", "bluetooth"]);
            }
            faire("/usr/bin/bluetoothctl", &["power", oui(v)])
        }
        Reglage::Volume(v) => {
            let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
            faire("/usr/bin/wpctl", &["set-volume", "-l", "1.0", SORTIE, &format!("{v:.2}")])
        }
        Reglage::Muet(v) => faire("/usr/bin/wpctl", &["set-mute", SORTIE, un(v)]),
        Reglage::MicroCoupe(v) => faire("/usr/bin/wpctl", &["set-mute", MICRO, un(v)]),
        Reglage::Luminosite(v) => ecran(Path::new(ECRANS)).is_some_and(|(chemin, max)| {
            let nom = chemin.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let v = valeur_ecran(v, max).to_string();
            busctl(SESSION, "call", &["SetBrightness", "ssu", "backlight", &nom, &v]).is_some()
        }),
        Reglage::Profil(p) => {
            busctl(ENERGIE, "set-property", &["ActiveProfile", "s", p.nom()]).is_some()
        }
        Reglage::Silence(v) => {
            Config::new(NOTIFICATIONS, 1)?.set("do_not_disturb", v)?;
            true
        }
    };
    if bon { Ok(()) } else { Err(Erreur::Refus) }
}

/// Verrouille l'écran.
#[must_use]
pub fn verrouiller() -> bool {
    busctl(SESSION, "call", &["Lock"]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi() {
        let w = lire_wifi("enabled\n", "ethernet:unavailable:\nwifi:connected:Livebox\\: 5 GHz\nwifi-p2p:disconnected:\n");
        assert_eq!(w, Some(Wifi { actif: true, reseau: Some("Livebox: 5 GHz".into()) }));
        let w = lire_wifi("disabled\n", "wifi:unavailable:\n");
        assert_eq!(w, Some(Wifi { actif: false, reseau: None }));
        assert_eq!(lire_wifi("enabled", "ethernet:connected:Filaire\n"), None);
        assert_eq!(lire_wifi("", ""), None);
    }

    #[test]
    fn son() {
        assert_eq!(lire_son("Volume: 0.45\n"), Some(Son { volume: 0.45, muet: false }));
        assert_eq!(lire_son("Volume: 1.20 [MUTED]\n"), Some(Son { volume: 1.2, muet: true }));
        for t in ["", "Volume:", "Volume: abc", "Volume: -1", "Volume: NaN"] {
            assert_eq!(lire_son(t), None, "{t}");
        }
    }

    #[test]
    fn appareils_et_profil() {
        assert_eq!(
            lire_appareils("Device AA:BB Casque de Nour\nautre chose\nDevice CC:DD \n"),
            ["Casque de Nour"]
        );
        assert_eq!(lire_profil("s \"power-saver\"\n"), Some(Profil::Economie));
        assert_eq!(lire_profil("s \"turbo\""), None);
        assert_eq!(lire_profil(""), None);
    }

    #[test]
    fn ecran_jamais_noir() {
        assert_eq!(valeur_ecran(0.0, 1000), 40);
        assert_eq!(valeur_ecran(0.5, 1000), 500);
        assert_eq!(valeur_ecran(9.0, 1000), 1000);
        assert_eq!(valeur_ecran(f32::NAN, 1000), 500);
        assert_eq!(valeur_ecran(0.0, 7), 1);
    }

    #[test]
    fn materiel_lu_dans_les_dossiers() {
        let d = tempfile::tempdir().unwrap();
        let ecrire = |nom: &str, fichiers: &[(&str, &str)]| {
            fs::create_dir_all(d.path().join(nom)).unwrap();
            for (f, t) in fichiers {
                fs::write(d.path().join(nom).join(f), format!("{t}\n")).unwrap();
            }
        };
        assert_eq!(lire_luminosite(d.path()), None);
        assert_eq!(lire_batterie(d.path()), None);
        ecrire("acpi_video0", &[("type", "firmware"), ("max_brightness", "2000"), ("brightness", "1")]);
        ecrire("intel_backlight", &[("type", "raw"), ("max_brightness", "400"), ("brightness", "100")]);
        assert_eq!(lire_luminosite(d.path()), Some(0.25));
        ecrire("souris", &[("type", "Battery"), ("scope", "Device"), ("capacity", "3")]);
        ecrire("BAT0", &[("type", "Battery"), ("capacity", "87"), ("status", "Discharging")]);
        assert_eq!(lire_batterie(d.path()), Some(Batterie { charge: 87, branchee: false }));
        assert_eq!(lire_batterie(Path::new("/n/existe/pas")), None);
    }

    #[test]
    fn l_etat_se_lit_meme_sans_materiel() {
        let _ = etat();
    }
}
