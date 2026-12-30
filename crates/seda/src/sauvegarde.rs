//! Sauvegarde des fichiers personnels sur un disque externe, chiffrée, avec leurs anciennes
//! versions.
//!
//! Le travail est confié à `restic`, un programme éprouvé. Ce module choisit le disque, garde
//! la clé, prépare les commandes et lit les réponses.
//!
//! - Le disque n'est jamais effacé : tout tient dans un dossier « Sauvegarde Seda ».
//! - La clé est un code tiré au hasard. Sans lui, rien n'est lisible sur le disque.
//! - Une seule sauvegarde à la fois : systemd la lance, la fenêtre ne fait que regarder.

use serde::Deserialize;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::commande::{lire, lire_avant};

mod disques;
pub use disques::{Disque, disques};

pub const RESTIC: &str = "/usr/bin/restic";
const SYSTEMCTL: &str = "/usr/bin/systemctl";
/// Dossier créé sur le disque.
pub const DOSSIER: &str = "Sauvegarde Seda";
pub const SERVICE: &str = "seda-sauvegarde.service";
const AUTOMATIQUE: &str = "seda-sauvegarde-auto.service";
pub const MINUTERIE: &str = "seda-sauvegarde.timer";
const VERSIONS: &str = "seda-versions.service";
const ETIQUETTE: &str = "seda";
/// Sans I, L, O, U, 0 ni 1 : ils se confondent sur un papier. 30 signes.
const SIGNES: &[u8; 30] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";
const GROUPES: usize = 6;
const PAR_GROUPE: usize = 5;
/// Une sauvegarde plus récente que cela suffit au passage automatique.
const RECENTE: Duration = Duration::from_secs(50 * 60);
/// Un vieil ordinateur en plein travail met du temps à répondre.
const PATIENCE: Duration = Duration::from_secs(45);
const MENAGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// Ce qui se retrouve tout seul, ou ne sert à rien une fois rendu.
const IGNORES: [&str; 7] = [
    ".cache",
    ".local/share/Trash",
    ".local/share/containers",
    ".local/share/flatpak",
    ".local/share/Steam/steamapps/common",
    ".local/share/gvfs-metadata",
    ".var/app/*/cache",
];

const LISEZ_MOI: &str = "\
Ce dossier contient une sauvegarde faite par Seda OS.

Les fichiers y sont chiffrés : c'est normal de ne rien reconnaître. Ne modifie rien ici.

Pour les retrouver :
- sur Seda OS, ouvre l'appli Sauvegarde, choisis ce disque et tape ton code de secours ;
- sur un autre système, installe « restic » (restic.net), puis :
      restic -r <ce dossier> restore latest --target <dossier vide>
  Le mot de passe demandé est ton code de secours, avec ses tirets.
";

/// Disque choisi et dossier de la sauvegarde sur ce disque.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Choix {
    pub uuid: String,
    pub nom: String,
    /// Sous-dossier de [`DOSSIER`] : un par ordinateur.
    pub dossier: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avancement {
    /// De 0 à 1.
    pub part: f32,
    pub detail: String,
}

/// Une version de tous les fichiers, à un moment donné.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Version {
    pub id: String,
    /// « 29/12/2026 à 22h35 »
    pub quand: String,
    chemin: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Etat {
    pub choix: Option<Choix>,
    pub branche: bool,
    pub automatique: bool,
    /// Dernière réussite.
    pub derniere: Option<SystemTime>,
    pub erreur: Option<String>,
    pub en_cours: Option<Avancement>,
    /// Les anciennes versions sont ouvertes dans Fichiers.
    pub ouverte: bool,
}

fn erreur(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn dossier(variable: &str, defaut: &str) -> Result<PathBuf, String> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(defaut)))
        .ok_or_else(|| "dossier personnel introuvable".into())
}

fn reglages() -> Result<PathBuf, String> {
    Ok(dossier("XDG_CONFIG_HOME", ".config")?.join("seda/sauvegarde"))
}

fn suivi() -> Result<PathBuf, String> {
    Ok(dossier("XDG_STATE_HOME", ".local/state")?.join("seda/sauvegarde"))
}

/// Mémoire vive, effacée à l'extinction.
fn volatil() -> Result<PathBuf, String> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "session introuvable".into())
}

/// Écrit d'un seul coup : une coupure ne laisse jamais un fichier à moitié fait.
fn ecrire(ou: &Path, contenu: &str) -> io::Result<()> {
    if let Some(d) = ou.parent() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(d)?;
    }
    let provisoire = ou.with_extension(format!("tmp{}", std::process::id()));
    let r = (|| {
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&provisoire)?;
        f.write_all(contenu.as_bytes())?;
        f.sync_all()?;
        fs::rename(&provisoire, ou)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&provisoire);
    }
    r
}

/// Lit un petit fichier de réglages, sans jamais avaler un géant.
fn relire(ou: &Path) -> Option<String> {
    let mut t = String::new();
    fs::File::open(ou).ok()?.take(4096).read_to_string(&mut t).ok()?;
    Some(t)
}

/// # Errors
/// Si le générateur aléatoire du noyau ne répond pas.
pub fn nouveau_code() -> io::Result<String> {
    let mut hasard = fs::File::open("/dev/urandom")?;
    let mut code = String::new();
    let mut faits = 0;
    while faits < GROUPES * PAR_GROUPE {
        let mut o = [0u8; 64];
        hasard.read_exact(&mut o)?;
        // 240 est un multiple de 30 : chaque signe a exactement la même chance.
        for s in o.into_iter().filter(|o| *o < 240).take(GROUPES * PAR_GROUPE - faits) {
            if faits > 0 && faits % PAR_GROUPE == 0 {
                code.push('-');
            }
            code.push(char::from(SIGNES[usize::from(s) % SIGNES.len()]));
            faits += 1;
        }
    }
    Ok(code)
}

/// Remet en forme un code recopié à la main : minuscules, espaces et tirets oubliés.
#[must_use]
pub fn lire_code(tape: &str) -> Option<String> {
    let signes: Vec<u8> = tape
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if signes.len() != GROUPES * PAR_GROUPE || !signes.iter().all(|c| SIGNES.contains(c)) {
        return None;
    }
    let groupes: Vec<String> = signes.chunks(PAR_GROUPE).map(|g| String::from_utf8_lossy(g).into_owned()).collect();
    Some(groupes.join("-"))
}

impl Choix {
    fn texte(&self) -> String {
        format!("{}\n{}\n{}\n", self.uuid, self.dossier, self.nom)
    }

    fn lire(t: &str) -> Option<Self> {
        let mut l = t.lines();
        let c = Self { uuid: l.next()?.into(), dossier: l.next()?.into(), nom: l.next()?.into() };
        (disques::uuid_valable(&c.uuid) && nom_simple(&c.dossier)).then_some(c)
    }
}

/// Un nom de dossier, et rien d'autre : ni chemin, ni « .. ».
fn nom_simple(n: &str) -> bool {
    !n.is_empty() && n.len() <= 80 && !n.starts_with('.') && !n.contains(['/', '\0', '\n'])
}

#[must_use]
pub fn choix() -> Option<Choix> {
    Choix::lire(&relire(&reglages().ok()?.join("disque"))?)
}

/// Code de secours de cette sauvegarde.
#[must_use]
pub fn code() -> Option<String> {
    lire_code(&relire(&cle().ok()?)?)
}

fn cle() -> Result<PathBuf, String> {
    Ok(reglages()?.join("cle"))
}

fn ordinateur() -> String {
    let n = relire(Path::new("/etc/hostname")).unwrap_or_default();
    let n: String = n.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect();
    if n.is_empty() { "seda".into() } else { n }
}

/// Dossier « Sauvegarde Seda » du disque. Un lien posé là pour mener ailleurs est refusé.
fn racine(montage: &Path) -> Result<PathBuf, String> {
    let r = montage.join(DOSSIER);
    match fs::symlink_metadata(&r) {
        Ok(m) if !m.is_dir() => Err(format!("« {DOSSIER} » existe déjà sur ce disque et n'est pas un dossier")),
        Ok(_) => Ok(r),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(r),
        Err(e) => Err(erreur(e)),
    }
}

/// Sauvegardes déjà présentes sur un disque monté.
#[must_use]
pub fn existantes(montage: &Path) -> Vec<String> {
    let Ok(racine) = racine(montage) else { return Vec::new() };
    let mut v: Vec<String> = fs::read_dir(racine)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("config").is_file() && e.path().join("keys").is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| nom_simple(n))
        .collect();
    v.sort();
    v
}

/// Nom encore libre pour cet ordinateur.
fn dossier_libre(existants: &[String], ordinateur: &str) -> String {
    (1..)
        .map(|i| if i == 1 { ordinateur.to_string() } else { format!("{ordinateur} {i}") })
        .find(|n| !existants.contains(n))
        .unwrap_or_default()
}

/// `restic`, réglé pour ce dossier et cette clé.
fn restic(depot: &Path, cle: &Path) -> Command {
    let mut c = Command::new(RESTIC);
    c.env("RESTIC_REPOSITORY", depot)
        .env("RESTIC_PASSWORD_FILE", cle)
        .env("RESTIC_PROGRESS_FPS", "2")
        // Aucun réglage de la personne ne doit envoyer la sauvegarde ailleurs.
        .env_remove("RESTIC_REPOSITORY_FILE")
        .env_remove("RESTIC_PASSWORD")
        .env_remove("RESTIC_PASSWORD_COMMAND")
        .stdin(Stdio::null());
    c
}

/// Dernière phrase utile de restic, en français quand on la connaît.
fn traduire(message: &str) -> String {
    let connus = [
        ("wrong password", "ce code n'ouvre pas la sauvegarde"),
        ("no space left", "le disque est plein"),
        ("read-only file system", "le disque refuse l'écriture"),
        ("permission denied", "le disque refuse l'écriture"),
        ("input/output error", "le disque a été débranché, ou il est abîmé"),
        ("unable to open config file", "la sauvegarde n'est plus sur ce disque"),
        ("already locked", "une autre sauvegarde est en cours sur ce disque"),
    ];
    let bas = message.to_lowercase();
    if let Some((_, fr)) = connus.iter().find(|(en, _)| bas.contains(en)) {
        return (*fr).into();
    }
    message
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .map_or("restic n'a pas répondu".into(), |l| l.trim().trim_start_matches("Fatal: ").chars().take(160).collect())
}

fn faire(c: &mut Command) -> Result<String, String> {
    let s = c.output().map_err(|e| format!("restic : {e}"))?;
    if s.status.success() {
        Ok(String::from_utf8_lossy(&s.stdout).into_owned())
    } else {
        Err(traduire(&String::from_utf8_lossy(&s.stderr)))
    }
}

/// Sauvegardes déjà présentes sur ce disque, le temps de regarder.
///
/// # Errors
/// Message prêt à afficher.
pub fn regarder_disque(d: &Disque) -> Result<Vec<String>, String> {
    let m = disques::monter(&d.uuid)?;
    let v = racine(&m.chemin).map(|_| existantes(&m.chemin));
    m.rendre();
    v
}

/// Commence une sauvegarde sur ce disque. Rend le code de secours à noter.
///
/// # Errors
/// Message prêt à afficher.
pub fn commencer(d: &Disque) -> Result<String, String> {
    let m = disques::monter(&d.uuid)?;
    let r = (|| {
        let racine = racine(&m.chemin)?;
        fs::create_dir_all(&racine).map_err(|e| match e.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                String::from("ce disque refuse l'écriture. Essaie-en un autre, ou formate-le")
            }
            _ => erreur(e),
        })?;
        let dossier = dossier_libre(&existantes(&m.chemin), &ordinateur());
        let code = nouveau_code().map_err(erreur)?;
        // La clé d'abord : une sauvegarde sans clé serait perdue.
        let essai = reglages()?.join("cle.nouvelle");
        ecrire(&essai, &code).map_err(erreur)?;
        let depot = racine.join(&dossier);
        if let Err(e) = faire(restic(&depot, &essai).args(["init", "--quiet"])) {
            let _ = fs::remove_file(&essai);
            return Err(e);
        }
        let _ = fs::write(racine.join("LISEZ-MOI.txt"), LISEZ_MOI);
        adopter(&essai, &Choix { uuid: d.uuid.clone(), nom: d.nom.clone(), dossier })?;
        Ok(code)
    })();
    m.rendre();
    r
}

/// Reprend une sauvegarde existante, avec son code de secours.
///
/// # Errors
/// Message prêt à afficher.
pub fn reprendre(d: &Disque, dossier: &str, tape: &str) -> Result<(), String> {
    let code = lire_code(tape).ok_or("ce code n'est pas complet : 6 groupes de 5 signes")?;
    if !nom_simple(dossier) {
        return Err("nom de sauvegarde invalide".into());
    }
    let m = disques::monter(&d.uuid)?;
    let r = (|| {
        let essai = reglages()?.join("cle.nouvelle");
        ecrire(&essai, &code).map_err(erreur)?;
        let depot = racine(&m.chemin)?.join(dossier);
        if let Err(e) = faire(restic(&depot, &essai).args(["cat", "config"])) {
            let _ = fs::remove_file(&essai);
            return Err(e);
        }
        adopter(&essai, &Choix { uuid: d.uuid.clone(), nom: d.nom.clone(), dossier: dossier.into() })
    })();
    m.rendre();
    r
}

fn adopter(cle_essayee: &Path, c: &Choix) -> Result<(), String> {
    fs::rename(cle_essayee, cle()?).map_err(erreur)?;
    ecrire(&reglages()?.join("disque"), &c.texte()).map_err(erreur)?;
    let s = suivi()?;
    for f in ["derniere", "erreur", "menage"] {
        let _ = fs::remove_file(s.join(f));
    }
    Ok(())
}

/// N'utilise plus ce disque. Rien n'est effacé dessus. La clé reste ici sous un autre nom,
/// au cas où le code n'aurait pas été noté.
///
/// # Errors
/// Message prêt à afficher.
pub fn oublier() -> Result<(), String> {
    fermer_versions();
    let r = reglages()?;
    fs::remove_file(r.join("disque")).map_err(erreur)?;
    let _ = fs::rename(r.join("cle"), r.join("ancienne-cle"));
    Ok(())
}

fn moment(ou: &Path) -> Option<SystemTime> {
    let s: u64 = relire(ou)?.trim().parse().ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(s))
}

fn noter_moment(ou: &Path) {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Err(e) = ecrire(ou, &s.to_string()) {
        eprintln!("Sauvegarde : {e}");
    }
}

/// Une date dans le futur (horloge déréglée) compte comme ancienne.
fn plus_vieux_que(quand: Option<SystemTime>, delai: Duration) -> bool {
    quand.is_none_or(|q| q.elapsed().is_ok_and(|e| e > delai) || q > SystemTime::now() + Duration::from_secs(300))
}

fn fichier_avancement() -> Result<PathBuf, String> {
    Ok(volatil()?.join("seda-sauvegarde"))
}

/// Valeur dans une réponse de `systemctl show`, où un vide sépare les unités.
fn propriete<'a>(reponse: &'a str, unite: &str, nom: &str) -> Option<&'a str> {
    let bloc = reponse.split("\n\n").find(|b| b.lines().any(|l| l.strip_prefix("Id=") == Some(unite)))?;
    bloc.lines().find_map(|l| l.strip_prefix(nom)?.strip_prefix('='))
}

/// Minuteur activé. On regarde le lien que pose systemd plutôt que de l'interroger : une
/// machine très occupée tarde à répondre, et l'interrupteur se disait éteint.
fn automatique() -> bool {
    dossier("XDG_CONFIG_HOME", ".config").is_ok_and(|c| c.join("systemd/user/timers.target.wants").join(MINUTERIE).is_symlink())
}

#[must_use]
pub fn etat() -> Etat {
    let Some(c) = choix() else { return Etat::default() };
    let s = suivi().unwrap_or_default();
    let unites = lire(SYSTEMCTL, &["--user", "show", "--property=Id,ActiveState", SERVICE, AUTOMATIQUE, VERSIONS]);
    let unites = unites.unwrap_or_default();
    let active = |u| matches!(propriete(&unites, u, "ActiveState"), Some("active" | "activating"));
    let travaille = active(SERVICE) || active(AUTOMATIQUE);
    Etat {
        branche: disques::present(&c.uuid),
        automatique: automatique(),
        derniere: moment(&s.join("derniere")),
        erreur: relire(&s.join("erreur")).map(|e| e.trim().to_string()).filter(|e| !e.is_empty()),
        en_cours: travaille.then(|| {
            fichier_avancement().ok().and_then(|f| relire(&f)).map(|t| lire_avancement(&t)).unwrap_or_default()
        }),
        ouverte: active(VERSIONS),
        choix: Some(c),
    }
}

fn lire_avancement(t: &str) -> Avancement {
    let (part, detail) = t.split_once('\n').unwrap_or((t, ""));
    Avancement { part: part.trim().parse::<f32>().ok().filter(|p| p.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0), detail: detail.trim().into() }
}

/// Lance la sauvegarde sans l'attendre.
///
/// # Errors
/// Message prêt à afficher.
pub fn lancer() -> Result<(), String> {
    lire_avant(SYSTEMCTL, &["--user", "start", "--no-block", SERVICE], PATIENCE).map(|_| ()).ok_or_else(|| "le service de sauvegarde ne répond pas".into())
}

/// Active ou coupe la sauvegarde automatique.
///
/// # Errors
/// Message prêt à afficher.
pub fn choisir_automatique(oui: bool) -> Result<(), String> {
    let ordre = if oui { "enable" } else { "disable" };
    lire_avant(SYSTEMCTL, &["--user", ordre, "--now", MINUTERIE], PATIENCE).map(|_| ()).ok_or_else(|| "le réglage n'a pas été accepté".into())
}

#[derive(Deserialize)]
struct Ligne {
    message_type: String,
    #[serde(default)]
    percent_done: f32,
    #[serde(default)]
    files_done: u64,
    #[serde(default)]
    total_files: u64,
    #[serde(default)]
    seconds_remaining: u64,
    #[serde(default)]
    total_files_processed: u64,
}

/// Nombre de fichiers vus, donné par restic à la toute fin.
fn total(ligne: &str) -> Option<u64> {
    let l: Ligne = serde_json::from_str(ligne).ok()?;
    (l.message_type == "summary").then_some(l.total_files_processed)
}

/// Disques, partages réseau et autres montés à l'intérieur du dossier personnel, sous la forme
/// attendue par `--exclude`.
fn montages_dedans(mountinfo: &str, maison: &Path) -> Vec<String> {
    let base = format!("{}/", maison.display());
    mountinfo
        .lines()
        .filter_map(|l| l.split(' ').nth(4))
        .map(|m| [("\\040", " "), ("\\011", "\t"), ("\\012", "\n"), ("\\134", "\\")].iter().fold(m.to_string(), |m, (a, b)| m.replace(a, b)))
        .filter(|m| m.starts_with(&base))
        .map(|m| m.chars().flat_map(|c| matches!(c, '*' | '?' | '[' | '\\').then_some('\\').into_iter().chain([c])).collect())
        .collect()
}

/// Avancement d'après une ligne de restic, s'il y en a un dedans.
fn suivre(ligne: &str) -> Option<Avancement> {
    let l: Ligne = serde_json::from_str(ligne).ok()?;
    if l.message_type != "status" {
        return None;
    }
    let reste = match l.seconds_remaining {
        0 => String::new(),
        s if s < 90 => ", moins de deux minutes".into(),
        s if s < 5400 => format!(", environ {} min", s.div_ceil(60)),
        s => format!(", environ {} h", s.div_ceil(3600)),
    };
    let detail = if l.total_files == 0 { "Recherche des changements".into() } else { format!("{} fichiers sur {}{reste}", l.files_done, l.total_files) };
    Some(Avancement { part: l.percent_done.clamp(0.0, 1.0), detail })
}

/// Copie les fichiers. Vrai si certains, illisibles, ont été laissés de côté.
fn copier(depot: &Path, cle: &Path, maison: &Path, mut avance: impl FnMut(&Avancement)) -> Result<bool, String> {
    let mut c = restic(depot, cle);
    c.args(["backup", "--json", "--exclude-caches", "--tag", ETIQUETTE, "--host", &ordinateur()]);
    for i in IGNORES {
        c.arg("--exclude").arg(maison.join(i));
    }
    // Pas « --one-file-system » : sur certains systèmes (clé d'essai, conteneurs), il saute
    // tous les fichiers sans rien dire. On écarte plutôt ce qui est monté dans le dossier.
    let montages = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    for m in montages_dedans(&montages, maison) {
        c.arg("--exclude").arg(m);
    }
    let mut enfant = c.arg("--").arg(maison).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("restic : {e}"))?;
    let erreurs = enfant.stderr.take();
    // Lues à part, et seulement la fin : une liste de fichiers illisibles peut être longue.
    let erreurs = std::thread::spawn(move || {
        let mut fin = String::new();
        for l in erreurs.into_iter().flat_map(|e| BufReader::new(e).lines()).map_while(Result::ok) {
            if fin.len() > 8000 {
                fin.clear();
            }
            fin.push_str(&l);
            fin.push('\n');
        }
        fin
    });
    let mut copies = None;
    if let Some(sortie) = enfant.stdout.take() {
        for l in BufReader::new(sortie).lines().map_while(Result::ok) {
            copies = total(&l).or(copies);
            if let Some(a) = suivre(&l) {
                avance(&a);
            }
        }
    }
    let fin = enfant.wait().map_err(erreur)?;
    let erreurs = erreurs.join().unwrap_or_default();
    match fin.code() {
        // Une réussite sans aucun fichier n'en est pas une.
        Some(0 | 3) if copies.is_none_or(|n| n == 0) => Err("aucun fichier n'a été copié".into()),
        Some(0) => Ok(false),
        // La copie est faite, sauf des fichiers que même leur propriétaire ne peut pas lire.
        Some(3) => Ok(true),
        _ => Err(traduire(&erreurs)),
    }
}

/// Garde une version par heure sur un jour, par jour sur deux semaines, par semaine sur deux
/// mois, puis par mois sur un an. Une fois par semaine, libère la place et vérifie.
fn ranger(depot: &Path, cle: &Path, a_fond: bool) -> Result<(), String> {
    let mut c = restic(depot, cle);
    c.args(["forget", "--quiet", "--tag", ETIQUETTE, "--host", &ordinateur(), "--group-by", "host"]);
    c.args(["--keep-hourly", "24", "--keep-daily", "14", "--keep-weekly", "8", "--keep-monthly", "12"]);
    if a_fond {
        c.arg("--prune");
    }
    faire(&mut c)?;
    if a_fond {
        faire(restic(depot, cle).args(["check", "--quiet", "--read-data-subset=2%"]))
            .map_err(|_| String::from("la vérification a trouvé un problème : ce disque est peut-être en fin de vie"))?;
    }
    Ok(())
}

fn prevenir(titre: &str, texte: &str) {
    let _ = Command::new("/usr/bin/notify-send")
        .args(["--app-name=Sauvegarde", "--icon=org.seda.Sauvegarde", "--", titre, texte])
        .stdin(Stdio::null())
        .status();
}

/// Ce que lance systemd. `automatique` : ne rien faire si le disque est absent, ou si la
/// dernière sauvegarde est récente.
///
/// # Errors
/// Message prêt à afficher. Il est aussi noté pour la fenêtre.
pub fn sauvegarder(automatique: bool) -> Result<(), String> {
    let c = choix().ok_or("aucun disque choisi : ouvre l'appli Sauvegarde")?;
    let s = suivi()?;
    if !disques::present(&c.uuid) {
        return if automatique { Ok(()) } else { Err(format!("branche « {} » puis réessaie", c.nom)) };
    }
    // Le branchement du disque nous appelle aussi : l'interrupteur vaut pour lui.
    if automatique && (!self::automatique() || !plus_vieux_que(moment(&s.join("derniere")), RECENTE)) {
        return Ok(());
    }
    // Une seule copie à la fois. Le verrou tombe tout seul, même après un plantage.
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&s).map_err(erreur)?;
    let verrou = OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(s.join("verrou")).map_err(erreur)?;
    if verrou.try_lock().is_err() {
        return if automatique { Ok(()) } else { Err("une copie est déjà en cours".into()) };
    }
    let suivi_vif = fichier_avancement()?;
    let r = une_fois(&c, &s, &suivi_vif);
    let _ = fs::remove_file(&suivi_vif);
    match &r {
        Ok(oublis) => {
            let _ = fs::remove_file(s.join("erreur"));
            let suite = if *oublis { "Quelques fichiers illisibles ont été laissés de côté." } else { "Tes fichiers sont à l'abri." };
            // Chaque heure serait trop. On prévient à la demande, ou après une longue absence.
            if !automatique || plus_vieux_que(moment(&s.join("prevenu")), Duration::from_secs(20 * 3600)) {
                prevenir("Sauvegarde terminée", suite);
                noter_moment(&s.join("prevenu"));
            }
        }
        Err(e) => {
            let nouvelle = relire(&s.join("erreur")).is_none_or(|avant| avant.trim() != e);
            let _ = ecrire(&s.join("erreur"), e);
            if nouvelle || !automatique {
                prevenir("La sauvegarde n'a pas marché", e);
            }
        }
    }
    r.map(|_| ())
}

fn une_fois(c: &Choix, s: &Path, suivi_vif: &Path) -> Result<bool, String> {
    let m = disques::monter(&c.uuid)?;
    let r = (|| {
        let depot = racine(&m.chemin)?.join(&c.dossier);
        let cle = cle()?;
        let maison = std::env::home_dir().filter(|h| h.is_absolute() && h.is_dir()).ok_or("dossier personnel introuvable")?;
        // Un disque débranché en plein travail laisse un verrou. restic n'enlève que les morts.
        faire(restic(&depot, &cle).args(["unlock", "--quiet"]))?;
        let oublis = copier(&depot, &cle, &maison, |a| {
            let _ = ecrire(suivi_vif, &format!("{}\n{}", a.part, a.detail));
        })?;
        noter_moment(&s.join("derniere"));
        // Rien à ranger la première fois : on compte la semaine à partir d'ici.
        if !s.join("menage").exists() {
            noter_moment(&s.join("menage"));
        }
        let menage = plus_vieux_que(moment(&s.join("menage")), MENAGE);
        let _ = ecrire(suivi_vif, if menage { "1\nVérification du disque" } else { "1\nRangement" });
        ranger(&depot, &cle, menage)?;
        if menage {
            noter_moment(&s.join("menage"));
        }
        Ok(oublis)
    })();
    m.rendre();
    r
}

#[derive(Deserialize)]
struct Cliche {
    time: String,
    short_id: String,
    #[serde(default)]
    paths: Vec<PathBuf>,
}

/// Date de restic, en français. Elle est déjà à l'heure de l'ordinateur.
fn en_francais(t: &str) -> Option<String> {
    let (jour, heure) = t.split_once('T')?;
    let mut j = jour.splitn(3, '-');
    let (a, m, d) = (j.next()?, j.next()?, j.next()?);
    let (h, min) = (heure.get(0..2)?, heure.get(3..5)?);
    Some(format!("{d}/{m}/{a} à {h}h{min}"))
}

fn lire_versions(json: &str) -> Vec<Version> {
    let mut v: Vec<Cliche> = serde_json::from_str(json).unwrap_or_default();
    v.sort_by(|a, b| b.time.cmp(&a.time));
    v.into_iter()
        .filter(|c| c.short_id.bytes().all(|o| o.is_ascii_hexdigit()) && !c.short_id.is_empty())
        .filter_map(|c| Some(Version { quand: en_francais(&c.time)?, id: c.short_id, chemin: c.paths.into_iter().next()? }))
        .collect()
}

/// Versions gardées sur le disque, la plus récente d'abord.
///
/// # Errors
/// Message prêt à afficher.
pub fn versions() -> Result<Vec<Version>, String> {
    let c = choix().ok_or("aucun disque choisi")?;
    let m = disques::monter(&c.uuid)?;
    let depot = racine(&m.chemin)?.join(&c.dossier);
    let r = faire(restic(&depot, &cle()?).args(["snapshots", "--json", "--no-lock", "--tag", ETIQUETTE])).map(|t| lire_versions(&t));
    m.rendre();
    r
}

/// Ouvre une version comme un dossier ordinaire, en lecture seule. Rend son chemin.
///
/// # Errors
/// Message prêt à afficher.
pub fn ouvrir_version(v: &Version) -> Result<PathBuf, String> {
    let c = choix().ok_or("aucun disque choisi")?;
    let ou = volatil()?.join("seda-versions");
    let relatif = v.chemin.strip_prefix("/").unwrap_or(&v.chemin);
    let cible = ou.join("ids").join(&v.id).join(relatif);
    if cible.is_dir() {
        return Ok(cible);
    }
    fermer_versions();
    // Le disque reste monté tant que les versions sont ouvertes.
    let m = disques::monter(&c.uuid)?;
    let depot = racine(&m.chemin)?.join(&c.dossier);
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&ou).map_err(erreur)?;
    let mut s = Command::new("/usr/bin/systemd-run");
    s.args(["--user", "--quiet", "--collect", "--unit", VERSIONS])
        .args(["--property=RuntimeMaxSec=4h", "--property=KillSignal=SIGINT", "--property=TimeoutStopSec=10s"]);
    for (nom, valeur) in [("RESTIC_REPOSITORY", depot.as_os_str()), ("RESTIC_PASSWORD_FILE", cle()?.as_os_str())] {
        let mut e = std::ffi::OsString::from(format!("--setenv={nom}="));
        e.push(valeur);
        s.arg(e);
    }
    let lance = s.args(["--", RESTIC, "mount", "--no-lock", "--quiet"]).arg(&ou).stdin(Stdio::null()).output().map_err(erreur)?;
    if !lance.status.success() {
        m.rendre();
        return Err("les anciennes versions ne s'ouvrent pas".into());
    }
    for _ in 0..100 {
        if cible.is_dir() {
            m.garder();
            return Ok(cible);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    fermer_versions();
    m.rendre();
    Err("les anciennes versions tardent à s'ouvrir : réessaie".into())
}

pub fn fermer_versions() {
    let _ = lire_avant(SYSTEMCTL, &["--user", "stop", VERSIONS], Duration::from_secs(12));
}

/// Remet toute une version dans un nouveau dossier, sans toucher aux fichiers actuels.
/// Rend ce dossier.
///
/// # Errors
/// Message prêt à afficher.
pub fn tout_recuperer(v: &Version) -> Result<PathBuf, String> {
    let c = choix().ok_or("aucun disque choisi")?;
    let maison = std::env::home_dir().ok_or("dossier personnel introuvable")?;
    let nom = format!("Récupéré du {}", v.quand.replace('/', "-"));
    let ou = (1..100)
        .map(|i| maison.join(if i == 1 { nom.clone() } else { format!("{nom} ({i})") }))
        .find(|p| !p.exists())
        .ok_or("trop de dossiers « Récupéré » : range-les d'abord")?;
    let m = disques::monter(&c.uuid)?;
    let depot = racine(&m.chemin)?.join(&c.dossier);
    let source = format!("{}:{}", v.id, v.chemin.display());
    let r = faire(restic(&depot, &cle()?).args([OsStr::new("restore"), OsStr::new("--quiet"), OsStr::new(&source), OsStr::new("--target"), ou.as_os_str()]));
    m.rendre();
    r.map(|_| ou)
}

/// Prépare le disque à être débranché.
///
/// # Errors
/// Message prêt à afficher.
pub fn ejecter() -> Result<(), String> {
    let c = choix().ok_or("aucun disque choisi")?;
    fermer_versions();
    disques::ejecter(&c.uuid)
}

/// « il y a 3 heures »
#[must_use]
pub fn il_y_a(quand: SystemTime) -> String {
    let m = quand.elapsed().map_or(0, |d| d.as_secs()) / 60;
    let pluriel = |n: u64, mot: &str| format!("il y a {n} {mot}{}", if n > 1 { "s" } else { "" });
    match m {
        0 => "à l'instant".into(),
        1..60 => pluriel(m, "minute"),
        60..1440 => pluriel(m / 60, "heure"),
        _ => pluriel(m / 1440, "jour"),
    }
}

#[cfg(test)]
mod tests;
