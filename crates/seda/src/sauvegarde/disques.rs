//! Disques externes : les trouver, les monter, les rendre. Rien n'est jamais formaté.

use crate::commande::{lire, lire_avant};
use serde::Deserialize;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const LSBLK: &str = "/usr/bin/lsblk";
const UDISKS: &str = "/usr/bin/udisksctl";
/// Systèmes de fichiers sur lesquels Linux sait écrire sans risque.
const CONNUS: [&str; 8] = ["ext4", "ext3", "btrfs", "xfs", "exfat", "vfat", "ntfs", "f2fs"];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Disque {
    pub uuid: String,
    pub nom: String,
    /// En octets.
    pub taille: u64,
    /// Place libre, connue seulement si le disque est ouvert.
    pub libre: Option<u64>,
}

#[derive(Deserialize)]
struct Reponse {
    blockdevices: Vec<Bloc>,
}

#[derive(Deserialize)]
struct Bloc {
    uuid: Option<String>,
    label: Option<String>,
    model: Option<String>,
    fstype: Option<String>,
    size: Option<u64>,
    fsavail: Option<Nombre>,
    #[serde(default)]
    mountpoints: Vec<Option<String>>,
    #[serde(default)]
    rm: bool,
    #[serde(default)]
    hotplug: bool,
    /// « usb », « mmc », « nvme »… Le plus sûr des trois : `hotplug` est faux pour un disque
    /// dur USB avec util-linux 2.41.
    tran: Option<String>,
    #[serde(default)]
    ro: bool,
    #[serde(default)]
    children: Vec<Bloc>,
}

/// Selon sa version, `lsblk` écrit la place libre comme un nombre ou comme un texte.
#[derive(Deserialize)]
#[serde(untagged)]
enum Nombre {
    Nombre(u64),
    Texte(String),
}

impl Nombre {
    fn valeur(&self) -> Option<u64> {
        match self {
            Self::Nombre(n) => Some(*n),
            Self::Texte(t) => t.parse().ok(),
        }
    }
}

/// Le texte finit dans un chemin : lettres, chiffres et tirets seulement.
pub(super) fn uuid_valable(u: &str) -> bool {
    (4..=64).contains(&u.len()) && u.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn chemin(uuid: &str) -> PathBuf {
    Path::new("/dev/disk/by-uuid").join(uuid)
}

pub(super) fn present(uuid: &str) -> bool {
    uuid_valable(uuid) && chemin(uuid).exists()
}

/// Vrai si ce disque porte le système en cours, ou la clé d'essai.
fn du_systeme(b: &Bloc) -> bool {
    b.mountpoints.iter().flatten().any(|m| {
        matches!(m.as_str(), "/" | "/boot" | "/boot/efi" | "/home" | "[SWAP]" | "/cdrom") || m.starts_with("/run/live")
    }) || b.children.iter().any(du_systeme)
}

/// Vrai si le disque se débranche.
fn externe(b: &Bloc) -> bool {
    b.hotplug || b.rm || matches!(b.tran.as_deref(), Some("usb" | "mmc"))
}

fn ramasser(b: &Bloc, modele: Option<&str>, vers: &mut Vec<Disque>) {
    let modele = b.model.as_deref().or(modele);
    if let (Some(uuid), Some(fs)) = (&b.uuid, &b.fstype)
        && CONNUS.contains(&fs.as_str())
        && uuid_valable(uuid)
        && !b.ro
    {
        let nom = [b.label.as_deref(), modele].into_iter().flatten().map(str::trim).find(|n| !n.is_empty()).unwrap_or("Disque externe");
        vers.push(Disque {
            uuid: uuid.clone(),
            nom: nom.chars().filter(|c| !c.is_control()).take(60).collect(),
            taille: b.size.unwrap_or(0),
            libre: b.fsavail.as_ref().and_then(Nombre::valeur),
        });
    }
    for e in &b.children {
        ramasser(e, modele, vers);
    }
}

fn lire_disques(json: &str) -> Vec<Disque> {
    let Ok(r) = serde_json::from_str::<Reponse>(json) else { return Vec::new() };
    let mut v = Vec::new();
    for b in r.blockdevices.iter().filter(|b| externe(b) && !du_systeme(b)) {
        ramasser(b, None, &mut v);
    }
    // Les petites partitions de démarrage des clés n'intéressent personne.
    v.retain(|d| d.taille >= 1 << 30);
    v
}

/// Disques externes branchés, où une sauvegarde peut aller.
#[must_use]
pub fn disques() -> Vec<Disque> {
    lire(LSBLK, &["--json", "--bytes", "--output", "UUID,LABEL,MODEL,FSTYPE,SIZE,FSAVAIL,MOUNTPOINTS,RM,HOTPLUG,TRAN,RO"])
        .map(|t| lire_disques(&t))
        .unwrap_or_default()
}

/// Disque ouvert. Seul celui que nous avons ouvert nous-mêmes est refermé, et par le dernier
/// qui s'en sert : la fenêtre et le service travaillent parfois en même temps.
pub(super) struct Montage {
    pub chemin: PathBuf,
    uuid: String,
    usage: Usage,
}

/// Verrou partagé par tous ceux qui se servent du disque, et témoin de notre montage.
struct Usage {
    verrou: File,
    temoin: PathBuf,
}

impl Usage {
    fn nouveau(dossier: &Path) -> std::io::Result<Self> {
        let verrou = File::options().create(true).truncate(false).write(true).open(dossier.join("seda-disque"))?;
        verrou.lock_shared()?;
        Ok(Self { verrou, temoin: dossier.join("seda-disque-ouvert") })
    }

    /// Vrai si plus personne ne s'en sert et que c'est nous qui l'avions ouvert.
    fn dernier(&self) -> bool {
        self.verrou.unlock().is_ok() && self.verrou.try_lock().is_ok() && self.temoin.exists()
    }
}

impl Montage {
    /// Referme le disque : il peut alors être débranché sans rien demander.
    pub fn rendre(self) {
        // Le verrou exclusif tient jusqu'à la fin : personne n'arrive pendant la fermeture.
        if self.usage.dernier() && demonter(&self.uuid).is_ok() {
            let _ = fs::remove_file(&self.usage.temoin);
        }
    }

    /// Laisse le disque ouvert après nous.
    pub fn garder(self) {
        let _ = fs::remove_file(&self.usage.temoin);
    }
}

fn ou_monte(uuid: &str) -> Option<PathBuf> {
    let t = lire(LSBLK, &["--noheadings", "--raw", "--nodeps", "--output", "MOUNTPOINT", chemin(uuid).to_str()?])?;
    let l = decoder(t.lines().next()?);
    l.starts_with('/').then(|| l.into())
}

/// `lsblk` écrit les espaces et les accents sous la forme `\x20`.
fn decoder(t: &str) -> String {
    let mut o = Vec::new();
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let code = b.get(i + 2..i + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        if let (b'\\', Some(b'x'), Some(c)) = (b[i], b.get(i + 1), code) {
            o.push(c);
            i += 4;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}

pub(super) fn monter(uuid: &str) -> Result<Montage, String> {
    if !present(uuid) {
        return Err("le disque de sauvegarde n'est pas branché".into());
    }
    let usage = Usage::nouveau(&super::volatil()?).map_err(|e| e.to_string())?;
    if let Some(chemin) = ou_monte(uuid) {
        return Ok(Montage { chemin, uuid: uuid.into(), usage });
    }
    let s = Command::new(UDISKS)
        .args(["mount", "--no-user-interaction", "--block-device"])
        .arg(chemin(uuid))
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("udisks : {e}"))?;
    // Un autre programme a pu l'ouvrir entre-temps : seul le résultat compte.
    match ou_monte(uuid) {
        Some(chemin) => {
            if s.status.success() {
                let _ = fs::write(&usage.temoin, "");
            }
            Ok(Montage { chemin, uuid: uuid.into(), usage })
        }
        None => Err("le disque ne s'ouvre pas. Débranche-le, rebranche-le, puis réessaie".into()),
    }
}

fn demonter(uuid: &str) -> Result<(), String> {
    let c = chemin(uuid);
    let c = c.to_str().ok_or("disque invalide")?;
    // Peut être long : tout ce qui attend encore est écrit à ce moment-là.
    lire_avant(UDISKS, &["unmount", "--no-user-interaction", "--block-device", c], Duration::from_secs(120))
        .map(|_| ())
        .ok_or_else(|| "le disque est encore utilisé : ferme les fenêtres qui le montrent".into())
}

pub(super) fn ejecter(uuid: &str) -> Result<(), String> {
    if !present(uuid) {
        return Ok(());
    }
    if ou_monte(uuid).is_some() {
        demonter(uuid)?;
    }
    // Couper le courant est un plus : certains lecteurs ne savent pas le faire.
    if let Some(c) = chemin(uuid).to_str() {
        let _ = lire_avant(UDISKS, &["power-off", "--no-user-interaction", "--block-device", c], Duration::from_secs(20));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LSBLK_ICI: &str = r#"{"blockdevices":[
      {"uuid":null,"label":null,"model":"SAMSUNG","fstype":null,"size":512110190592,"fsavail":null,"mountpoints":[null],"rm":false,"hotplug":false,"ro":false,"children":[
        {"uuid":"AAAA-0001","label":null,"model":null,"fstype":"vfat","size":536870912,"fsavail":"1","mountpoints":["/boot/efi"],"rm":false,"hotplug":false,"ro":false},
        {"uuid":"0123456789ABCDEF","label":"Windows","model":null,"fstype":"ntfs","size":300000000000,"fsavail":null,"mountpoints":[null],"rm":false,"hotplug":false,"ro":false}]},
      {"uuid":null,"label":null,"model":"Elements 25A2 ","fstype":null,"size":1000170586112,"fsavail":null,"mountpoints":[null],"rm":false,"hotplug":false,"tran":"usb","ro":false,"children":[
        {"uuid":"6A1B-22C3","label":null,"model":null,"fstype":"exfat","size":1000168488960,"fsavail":"900000000","mountpoints":["/media/moi/x"],"rm":false,"hotplug":true,"ro":false}]},
      {"uuid":"F00D-CAFE","label":"Clé","model":"USB","fstype":"vfat","size":32000000000,"fsavail":5,"mountpoints":[null],"rm":true,"hotplug":true,"ro":false},
      {"uuid":"0000-1111","label":"Protégée","model":"USB","fstype":"vfat","size":32000000000,"mountpoints":[null],"rm":true,"hotplug":true,"ro":true},
      {"uuid":"../../etc","label":"Piège","model":"USB","fstype":"vfat","size":32000000000,"mountpoints":[null],"rm":true,"hotplug":true,"ro":false},
      {"uuid":"2026-12-01-00-00-00-00","label":"Ventoy","model":"USB","fstype":"exfat","size":64000000000,"mountpoints":[null],"rm":true,"hotplug":true,"ro":false,"children":[
        {"uuid":"BEEF-0001","label":"x","model":null,"fstype":"vfat","size":64000000000,"mountpoints":["/cdrom"],"rm":true,"hotplug":true,"ro":false}]}
    ]}"#;

    #[test]
    fn seuls_les_disques_externes_et_sans_danger() {
        let d = lire_disques(LSBLK_ICI);
        let noms: Vec<_> = d.iter().map(|d| (d.nom.as_str(), d.libre)).collect();
        assert_eq!(noms, [("Elements 25A2", Some(900_000_000)), ("Clé", Some(5))]);
        assert!(lire_disques("").is_empty());
        assert!(lire_disques("{\"blockdevices\":[{}]}").is_empty());
    }

    #[test]
    fn un_uuid_ne_mene_jamais_ailleurs() {
        assert!(uuid_valable("6A1B-22C3"));
        for mauvais in ["", "..", "../../etc/passwd", "a b c d", "6A1B/22C3", &"a".repeat(65)] {
            assert!(!uuid_valable(mauvais), "{mauvais}");
        }
    }

    #[test]
    fn le_dernier_sorti_referme_le_disque() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (Usage::nouveau(d.path()).unwrap(), Usage::nouveau(d.path()).unwrap());
        fs::write(&a.temoin, "").unwrap();
        assert!(!a.dernier(), "quelqu'un s'en sert encore");
        assert!(b.dernier());
        drop((a, b));
        // Ouvert par la personne elle-même : on n'y touche pas.
        fs::remove_file(d.path().join("seda-disque-ouvert")).unwrap();
        assert!(!Usage::nouveau(d.path()).unwrap().dernier());
    }

    #[test]
    fn noms_de_dossiers_de_lsblk() {
        assert_eq!(decoder(r"/media/moi/Mon\x20disque"), "/media/moi/Mon disque");
        assert_eq!(decoder(r"/media/moi/Cl\xc3\xa9"), "/media/moi/Clé");
        assert_eq!(decoder(r"/a\x"), r"/a\x");
        assert_eq!(decoder(r"\"), r"\");
    }
}
