//! Copies de sécurité du système : une avant chaque mise à jour, et un retour en
//! arrière depuis le menu de démarrage.
//!
//! La racine est le sous-volume btrfs « @ », les documents sont dans « @home » : revenir
//! en arrière ne touche jamais aux documents. Une copie est instantanée et ne prend de la
//! place que pour ce qui change ensuite.
//!
//! Choisir une copie au démarrage la lance telle quelle. Si elle démarre bien, elle
//! devient le système (`terminer`), et l'ancien système devient lui-même une copie.

mod noms;

use noms::{Id, Noyau, Racine};
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs, io};

const HAUT: &str = "/run/seda-copies";
const BOOT: &str = "/boot";
/// Nombre de copies gardées.
const GARDER: usize = 8;
/// Places à laisser libres : dans /boot, une mise à jour du noyau en a besoin.
const LIBRE_BOOT: u64 = 700 << 20;
const LIBRE_RACINE: u64 = 5 << 30;

type Resultat<T> = Result<T, String>;

fn contexte<T, E: std::fmt::Display>(r: Result<T, E>, quoi: &str) -> Resultat<T> {
    r.map_err(|e| format!("{quoi} : {e}"))
}

fn lancer(programme: &str, arguments: &[&str]) -> Resultat<()> {
    let s = contexte(Command::new(programme).args(arguments).env("LC_ALL", "C").output(), programme)?;
    if s.status.success() {
        Ok(())
    } else {
        Err(format!("{programme} {} : {}", arguments.join(" "), String::from_utf8_lossy(&s.stderr).trim()))
    }
}

/// Le volume btrfs entier, monté le temps de l'opération dans un dossier privé.
struct Volume {
    haut: PathBuf,
    boot: PathBuf,
    racine: Racine,
    monte: bool,
}

impl Drop for Volume {
    fn drop(&mut self) {
        if self.monte {
            // Différé si besoin : jamais bloquant.
            let _ = lancer("/usr/bin/umount", &["--lazy", HAUT]);
            let _ = fs::remove_dir(HAUT);
        }
    }
}

impl Volume {
    /// `None` : ce système n'utilise pas la disposition de Seda, il n'y a rien à copier.
    fn ouvrir() -> Resultat<Option<Self>> {
        let infos = contexte(fs::read_to_string("/proc/self/mountinfo"), "/proc")?;
        let Some(racine) = noms::racine_btrfs(&infos) else { return Ok(None) };
        if racine.volume != "/@" && !racine.volume.starts_with("/@copies/") {
            return Ok(None);
        }
        contexte(fs::create_dir_all(HAUT), HAUT)?;
        contexte(fs::set_permissions(HAUT, std::os::unix::fs::PermissionsExt::from_mode(0o700)), HAUT)?;
        lancer("/usr/bin/mount", &["-t", "btrfs", "-o", "subvolid=5,noatime", &racine.appareil, HAUT])?;
        Ok(Some(Self { haut: HAUT.into(), boot: BOOT.into(), racine, monte: true }))
    }

    fn copies(&self) -> PathBuf {
        self.haut.join("@copies")
    }

    fn boot_de(&self, id: &Id) -> PathBuf {
        self.boot.join("seda").join(id.to_string())
    }

    /// De la plus ancienne à la plus récente.
    fn liste(&self) -> Vec<Id> {
        let mut v: Vec<Id> = fs::read_dir(self.copies())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Id::lire(e.file_name().to_str()?))
            .collect();
        v.sort();
        v
    }

    fn motif(&self, id: &Id) -> String {
        noms::propre(&fs::read_to_string(self.boot_de(id).join("motif")).unwrap_or_default())
    }

    /// Le dossier /boot est-il sur sa propre partition, lisible sans phrase de passe ?
    fn boot_a_part(&self) -> bool {
        match (fs::metadata(&self.boot), fs::metadata("/")) {
            (Ok(b), Ok(r)) => b.dev() != r.dev(),
            _ => false,
        }
    }

    /// Met de côté les noyaux actuels, sans les recopier : ce sont des liens.
    fn sauver_boot(&self, id: &Id, motif: &str) -> Resultat<()> {
        let dossier = self.boot_de(id);
        contexte(fs::create_dir_all(&dossier), "/boot")?;
        for (nom, chemin) in fichiers_noyau(&self.boot) {
            lier(&chemin, &dossier.join(nom))?;
        }
        contexte(fs::write(dossier.join("motif"), motif), "/boot")?;
        let Some(version) = noyau_par_defaut(&dossier) else {
            return Err("aucun noyau trouvé dans /boot".into());
        };
        let prefixe = if self.boot_a_part() {
            format!("/seda/{id}")
        } else {
            format!("/@copies/{id}/boot")
        };
        let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
        let racine = noms::argument(&cmdline, "root")
            .filter(|r| r.starts_with("UUID=") || r.starts_with("/dev/"))
            .unwrap_or(&self.racine.appareil);
        let noyau = Noyau { dossier: prefixe, version: &version };
        let entree = noms::entree_grub(id, motif, &noyau, racine, "quiet splash");
        contexte(fs::write(dossier.join("entree.cfg"), entree), "/boot")
    }

    fn creer(&self, motif: &str, decalage: i64) -> Resultat<Id> {
        self.nettoyer(GARDER - 1)?;
        contexte(fs::create_dir_all(self.copies()), "@copies")?;
        let mut instant = noms::maintenant() + decalage;
        let mut id = Id::du(instant);
        while self.copies().join(id.to_string()).exists() {
            instant += 1;
            id = Id::du(instant);
        }
        let but = self.copies().join(id.to_string());
        lancer("/usr/bin/btrfs", &["subvolume", "snapshot", &texte(&self.haut.join("@")), &texte(&but)])?;
        if let Err(e) = self.sauver_boot(&id, motif) {
            let _ = self.supprimer(&id);
            return Err(e);
        }
        Ok(id)
    }

    fn supprimer(&self, id: &Id) -> Resultat<()> {
        // D'abord l'entrée du menu : elle ne doit jamais mener à une copie disparue.
        let boot = self.boot_de(id);
        if boot.exists() {
            let _ = fs::remove_file(boot.join("entree.cfg"));
            contexte(fs::remove_dir_all(&boot), "/boot")?;
        }
        let copie = self.copies().join(id.to_string());
        if copie.exists() {
            lancer("/usr/bin/btrfs", &["subvolume", "delete", "--recursive", &texte(&copie)])?;
        }
        Ok(())
    }

    /// Ne garde que les plus récentes, et moins encore si la place manque.
    fn nettoyer(&self, garder: usize) -> Resultat<()> {
        let mut liste = self.liste();
        // Celle qui tourne en ce moment n'est jamais supprimée.
        liste.retain(|id| self.racine.volume != format!("/@copies/{id}"));
        while liste.len() > garder
            || (liste.len() > 1 && (libre(&self.boot) < LIBRE_BOOT || libre(&self.haut) < LIBRE_RACINE))
        {
            self.supprimer(&liste.remove(0))?;
        }
        Ok(())
    }

    /// Le système tourne sur la copie choisie au démarrage : elle devient le système.
    fn terminer(&self, id: &Id, decalage: i64) -> Resultat<()> {
        if self.racine.volume == "/@" {
            return Ok(()); // déjà fait
        }
        if self.racine.volume != format!("/@copies/{id}") {
            return Err(format!("la copie {id} n'est pas celle qui a démarré"));
        }
        let ancienne = Id::du(noms::maintenant() + decalage);
        let systeme = self.haut.join("@");
        if systeme.exists() {
            self.sauver_boot(&ancienne, "avant la restauration")?;
        }
        // Les noyaux d'abord. En cas de coupure ici, le menu mène encore à un système entier.
        restaurer_boot(&self.boot_de(id), &self.boot)?;
        if systeme.exists() {
            contexte(fs::rename(&systeme, self.copies().join(ancienne.to_string())), "@")?;
        }
        contexte(fs::rename(self.copies().join(id.to_string()), &systeme), "copie")?;
        contexte(fs::remove_dir_all(self.boot_de(id)), "/boot")?;
        rustix::fs::sync();
        lancer("/usr/sbin/update-grub", &[])
    }
}

fn texte(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn libre(p: &Path) -> u64 {
    rustix::fs::statvfs(p).map_or(u64::MAX, |s| s.f_bavail.saturating_mul(s.f_frsize))
}

/// Noyaux, images de démarrage et leurs liens « vmlinuz », « initrd.img »…
fn fichiers_noyau(dossier: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = fs::read_dir(dossier)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .filter(|(n, p)| {
            ["vmlinuz", "initrd.img", "System.map", "config"]
                .iter()
                .any(|d| n.strip_prefix(d).is_some_and(|r| r.is_empty() || r.starts_with(['-', '.'])))
                && p.symlink_metadata().is_ok_and(|m| !m.is_dir())
        })
        .collect();
    v.sort();
    v
}

/// Pose `source` en `but`, sans jamais laisser de fichier à moitié écrit.
fn lier(source: &Path, but: &Path) -> Resultat<()> {
    let nom = but.file_name().unwrap_or_default().to_string_lossy();
    let provisoire = but.with_file_name(format!(".seda-tmp-{nom}"));
    let _ = fs::remove_file(&provisoire);
    let r = match fs::read_link(source) {
        Ok(cible) => symlink(cible, &provisoire),
        // Autre disque : pas de lien possible, on recopie.
        Err(_) => fs::hard_link(source, &provisoire)
            .or_else(|_| fs::copy(source, &provisoire).map(|_| ())),
    };
    contexte(r.and_then(|()| renommer(&provisoire, but)), &texte(source))
}

/// `rename` ne fait rien si les deux noms désignent déjà le même fichier.
fn renommer(de: &Path, vers: &Path) -> io::Result<()> {
    fs::rename(de, vers)?;
    match fs::remove_file(de) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn restaurer_boot(sauvegarde: &Path, boot: &Path) -> Resultat<()> {
    let voulus = fichiers_noyau(sauvegarde);
    if noyau_par_defaut(sauvegarde).is_none() {
        return Err("noyau de la copie introuvable".into());
    }
    for (nom, chemin) in &voulus {
        lier(chemin, &boot.join(nom))?;
    }
    // Un noyau plus récent que la copie n'y a pas ses pilotes : il ne doit plus être proposé.
    for (nom, chemin) in fichiers_noyau(boot) {
        if !voulus.iter().any(|(n, _)| *n == nom) {
            contexte(fs::remove_file(chemin), "/boot")?;
        }
    }
    Ok(())
}

/// Version du noyau démarré par défaut, si son image de démarrage est là aussi.
fn noyau_par_defaut(dossier: &Path) -> Option<String> {
    let complet = |v: &str| {
        noms::version_valide(v)
            && dossier.join(format!("vmlinuz-{v}")).is_file()
            && dossier.join(format!("initrd.img-{v}")).is_file()
    };
    let lien = fs::read_link(dossier.join("vmlinuz")).ok();
    let version = lien.as_deref().and_then(Path::file_name)?.to_str()?.strip_prefix("vmlinuz-")?;
    if complet(version) {
        return Some(version.to_string());
    }
    let mut v: Vec<String> = fichiers_noyau(dossier)
        .into_iter()
        .filter_map(|(n, _)| Some(n.strip_prefix("vmlinuz-")?.to_string()))
        .filter(|v| complet(v))
        .collect();
    v.pop()
}

/// Secondes à ajouter pour obtenir l'heure locale.
fn decalage_local() -> i64 {
    let s = Command::new("/usr/bin/date").arg("+%z").env("LC_ALL", "C").output();
    s.ok().and_then(|s| lire_decalage(std::str::from_utf8(&s.stdout).ok()?.trim())).unwrap_or(0)
}

fn lire_decalage(t: &str) -> Option<i64> {
    let signe = match t.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let (h, m): (i64, i64) = (t.get(1..3)?.parse().ok()?, t.get(3..5)?.parse().ok()?);
    Some(signe * (h * 3600 + m * 60))
}

/// Une seule copie par opération d'apt, même si elle appelle dpkg plusieurs fois.
fn deja_faite() -> bool {
    let trace = Path::new("/run/seda-copies-apt");
    // On remonte jusqu'à apt, qui passe ou non par un interpréteur de commandes.
    let lire = |pid: &str| {
        let s = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let (debut, fin) = s.rsplit_once(") ")?;
        let nom = debut.split_once('(')?.1.to_string();
        let champs: Vec<&str> = fin.split(' ').collect();
        Some((nom, (*champs.get(1)?).to_string(), (*champs.get(19)?).to_string()))
    };
    let Some((_, mut pid, _)) = lire("self") else { return false };
    let cle = loop {
        let Some((nom, parent, debut)) = lire(&pid) else { return false };
        if !matches!(nom.as_str(), "sh" | "dash" | "bash") {
            break format!("{pid} {debut}");
        }
        pid = parent;
    };
    if fs::read_to_string(trace).is_ok_and(|t| t == cle) {
        return true;
    }
    let _ = fs::write(trace, cle);
    false
}

const AIDE: &str = "Copies de sécurité du système

  sudo seda-copies liste              copies disponibles
  sudo seda-copies creer [motif]      en créer une maintenant
  sudo seda-copies supprimer <copie>  en supprimer une

Pour revenir en arrière : redémarre, choisis\n« Restaurer une version plus ancienne », puis une copie.
Tes documents ne changent pas.";

fn executer(arguments: &[String]) -> Resultat<()> {
    let a: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if matches!(a[..], [] | ["aide" | "--help" | "-h"]) {
        println!("{AIDE}");
        return Ok(());
    }
    if !rustix::process::geteuid().is_root() {
        return Err("lance la commande avec sudo".into());
    }
    if a[..] == ["avant-apt"] {
        let entree = io::read_to_string(io::stdin()).unwrap_or_default();
        if !noms::change_l_existant(&entree) || deja_faite() {
            return Ok(());
        }
    }
    let Some(volume) = Volume::ouvrir()? else {
        if a[..] == ["avant-apt"] || a[..] == ["terminer"] {
            return Ok(());
        }
        return Err("les copies demandent un disque préparé par l'installateur de Seda (btrfs)".into());
    };
    match a[..] {
        ["avant-apt"] => {
            let id = volume.creer("avant mise à jour", decalage_local())?;
            println!("Copie de sécurité créée : {}", id.lisible());
        }
        ["creer"] | ["creer", _] => {
            let motif = noms::propre(a.get(1).unwrap_or(&"créée à la main"));
            let id = volume.creer(&motif, decalage_local())?;
            println!("Copie créée : {id}");
        }
        ["liste"] => {
            for id in volume.liste().iter().rev() {
                println!("{id}  {}  {}", id.lisible(), volume.motif(id));
            }
        }
        ["supprimer", nom] => {
            let id = Id::lire(nom).filter(|i| volume.liste().contains(i)).ok_or("copie inconnue")?;
            volume.supprimer(&id)?;
        }
        ["terminer"] => {
            let cmdline = contexte(fs::read_to_string("/proc/cmdline"), "/proc")?;
            let Some(id) = noms::argument(&cmdline, "seda.retour") else { return Ok(()) };
            let id = Id::lire(id).ok_or("nom de copie invalide")?;
            volume.terminer(&id, decalage_local())?;
            println!("Retour en arrière terminé : système du {}", id.lisible());
        }
        _ => return Err(format!("commande inconnue\n\n{AIDE}")),
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match executer(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Seda : {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn boot(versions: &[&str], defaut: &str) -> TempDir {
        let t = TempDir::new().unwrap();
        for v in versions {
            fs::write(t.path().join(format!("vmlinuz-{v}")), format!("noyau {v}")).unwrap();
            fs::write(t.path().join(format!("initrd.img-{v}")), format!("image {v}")).unwrap();
        }
        symlink(format!("vmlinuz-{defaut}"), t.path().join("vmlinuz")).unwrap();
        symlink(format!("initrd.img-{defaut}"), t.path().join("initrd.img")).unwrap();
        fs::create_dir_all(t.path().join("grub")).unwrap();
        fs::write(t.path().join("memtest.bin"), "x").unwrap();
        t
    }

    #[test]
    fn retour_des_noyaux() {
        let actuel = boot(&["7.1", "7.2"], "7.2");
        let copie = boot(&["7.0", "7.1"], "7.1");
        restaurer_boot(copie.path(), actuel.path()).unwrap();
        let noms: Vec<String> = fichiers_noyau(actuel.path()).into_iter().map(|(n, _)| n).collect();
        assert_eq!(noms, ["initrd.img", "initrd.img-7.0", "initrd.img-7.1", "vmlinuz", "vmlinuz-7.0", "vmlinuz-7.1"]);
        assert_eq!(noyau_par_defaut(actuel.path()).unwrap(), "7.1");
        assert!(actuel.path().join("grub").is_dir() && actuel.path().join("memtest.bin").is_file());
        // Une deuxième fois, après une coupure de courant : même résultat.
        restaurer_boot(copie.path(), actuel.path()).unwrap();
        assert_eq!(fichiers_noyau(actuel.path()).len(), 6);
        assert!(fs::read_dir(actuel.path()).unwrap().flatten().all(|e| !texte(&e.path()).contains("seda-tmp")));
    }

    #[test]
    fn copie_sans_noyau_refusee() {
        let actuel = boot(&["7.2"], "7.2");
        let vide = TempDir::new().unwrap();
        assert!(restaurer_boot(vide.path(), actuel.path()).is_err());
        assert_eq!(noyau_par_defaut(actuel.path()).unwrap(), "7.2", "rien ne doit avoir changé");
    }

    #[test]
    fn mise_a_jour_du_noyau_sans_toucher_la_copie() {
        let b = boot(&["7.1"], "7.1");
        let garde = b.path().join("seda");
        fs::create_dir(&garde).unwrap();
        for (n, p) in fichiers_noyau(b.path()) {
            lier(&p, &garde.join(n)).unwrap();
        }
        // update-initramfs écrit à côté puis renomme.
        fs::write(b.path().join("neuf"), "image refaite").unwrap();
        fs::rename(b.path().join("neuf"), b.path().join("initrd.img-7.1")).unwrap();
        assert_eq!(fs::read_to_string(garde.join("initrd.img-7.1")).unwrap(), "image 7.1");
    }

    #[test]
    fn heure_locale() {
        assert_eq!(lire_decalage("+0100"), Some(3600));
        assert_eq!(lire_decalage("-0330"), Some(-12_600));
        assert_eq!(lire_decalage("é"), None);
        assert_eq!(lire_decalage(""), None);
    }
}
