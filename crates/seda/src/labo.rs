//! Labo : un espace pentest à part, dans un conteneur sans droits sur l'ordinateur.
//!
//! Ce module prépare et lit, il n'attend rien : chaque étape longue est rendue sous forme
//! de commande, que la fenêtre lance en montrant l'avancement.
//!
//! - Le Labo ne voit de l'ordinateur que le dossier `~/Labo`.
//! - Les cibles d'entraînement vivent sur un réseau fermé : elles n'ont jamais Internet.
//! - « root » dans le Labo n'est qu'un utilisateur ordinaire au-dehors.

use crate::commande::lire;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const PODMAN: &str = "/usr/bin/podman";
pub const CONTENEUR: &str = "seda-labo";
const IMAGE: &str = "docker.io/kalilinux/kali-rolling:latest";
/// Réseau fermé, partagé avec les cibles.
const FERME: &str = "seda-labo";
/// Réseau qui mène à Internet, débranché à la demande.
const OUVERT: &str = "seda-labo-internet";
/// Témoins des outils installés, dans le Labo.
const TEMOINS: &str = "/var/lib/seda";

/// Commande à lancer, et ce qu'elle fait.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Etape {
    pub titre: &'static str,
    pub arguments: Vec<String>,
    /// Un échec n'arrête pas la suite. C'est le cas du ménage : podman efface bien, mais se
    /// plaint de ne pas pouvoir arrêter pasta, que protège AppArmor.
    pub facultative: bool,
}

/// Étape de ménage : on continue quoi qu'il arrive.
fn menage(titre: &'static str, arguments: &[&str]) -> Etape {
    Etape { facultative: true, ..etape(titre, arguments) }
}

fn etape(titre: &'static str, arguments: &[&str]) -> Etape {
    Etape { titre, arguments: arguments.iter().map(|a| (*a).to_string()).collect(), facultative: false }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Famille {
    pub id: &'static str,
    pub titre: &'static str,
    pub detail: &'static str,
    paquets: &'static [&'static str],
}

pub const FAMILLES: [Famille; 5] = [
    Famille {
        id: "reseau",
        titre: "Réseau",
        detail: "nmap, tshark, tcpdump, arp-scan",
        paquets: &["nmap", "tshark", "tcpdump", "arp-scan", "netcat-traditional", "dnsutils", "whois", "traceroute"],
    },
    Famille {
        id: "web",
        titre: "Web",
        detail: "sqlmap, ffuf, gobuster, nikto, whatweb",
        paquets: &["sqlmap", "ffuf", "gobuster", "nikto", "whatweb", "dirb", "curl"],
    },
    Famille {
        id: "secrets",
        titre: "Mots de passe",
        detail: "john, hashcat, hydra, listes de mots",
        paquets: &["john", "hashcat", "hydra", "hashid", "wordlists"],
    },
    Famille {
        id: "analyse",
        titre: "Analyse de fichiers",
        detail: "binwalk, yara, radare2, gdb, exiftool",
        paquets: &["binwalk", "foremost", "yara", "radare2", "gdb", "libimage-exiftool-perl", "binutils", "file", "xxd"],
    },
    Famille {
        id: "failles",
        titre: "Failles connues",
        detail: "Metasploit et Exploit-DB. Plus d'un giga",
        paquets: &["metasploit-framework", "exploitdb"],
    },
];

#[derive(Debug, Eq, PartialEq)]
pub struct Cible {
    pub id: &'static str,
    pub titre: &'static str,
    pub detail: &'static str,
    image: &'static str,
    port: u16,
    chemin: &'static str,
}

/// Sites volontairement troués, faits pour apprendre.
pub const CIBLES: [Cible; 2] = [
    Cible {
        id: "juice-shop",
        titre: "Juice Shop",
        detail: "Une boutique moderne pleine de failles, avec un tableau des scores",
        image: "docker.io/bkimminich/juice-shop:latest",
        port: 3000,
        chemin: "/",
    },
    Cible {
        id: "webgoat",
        titre: "WebGoat",
        detail: "Des leçons guidées, faille par faille",
        image: "docker.io/webgoat/webgoat:latest",
        port: 8080,
        chemin: "/WebGoat",
    },
];

impl Cible {
    /// Adresse à ouvrir sur cet ordinateur. Personne d'autre sur le réseau ne la voit.
    #[must_use]
    pub fn adresse(&self) -> String {
        format!("http://127.0.0.1:{}{}", self.port, self.chemin)
    }

    /// Adresse à attaquer depuis le Labo.
    #[must_use]
    pub fn adresse_du_labo(&self) -> String {
        format!("http://{}:{}{}", self.id, self.port, self.chemin)
    }

    fn conteneur(&self) -> String {
        format!("seda-cible-{}", self.id)
    }

    #[must_use]
    pub fn demarrer(&self) -> Vec<Etape> {
        let nom = self.conteneur();
        let port = format!("127.0.0.1:{0}:{0}", self.port);
        vec![
            creer_reseau_ferme(),
            etape("Téléchargement de la cible", &["pull", "--quiet", "--policy=missing", self.image]),
            etape(
                "Démarrage",
                &[
                    "run", "--detach", "--replace", "--name", &nom, "--hostname", self.id, "--network", FERME,
                    "--network-alias", self.id, "--publish", &port, "--cap-drop=all",
                    "--security-opt=no-new-privileges", "--memory=1g", "--pids-limit=512", self.image,
                ],
            ),
        ]
    }

    #[must_use]
    pub fn arreter(&self) -> Vec<Etape> {
        vec![menage("Arrêt", &["rm", "--force", "--time=3", &self.conteneur()])]
    }
}

fn creer_reseau_ferme() -> Etape {
    etape("Réseau fermé", &["network", "create", "--ignore", "--internal", FERME])
}

/// Dossier partagé, le seul que le Labo peut lire.
#[must_use]
pub fn dossier(maison: &Path) -> PathBuf {
    maison.join("Labo")
}

/// Crée le dossier partagé, fermé aux autres comptes.
///
/// # Errors
/// Si un fichier ou un lien occupe déjà ce nom, ou si le disque refuse.
pub fn creer_dossier(maison: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let d = dossier(maison);
    match fs::symlink_metadata(&d) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(io::Error::new(io::ErrorKind::AlreadyExists, "« Labo » existe déjà et n'est pas un dossier")),
        Err(_) => fs::DirBuilder::new().mode(0o700).create(d),
    }
}

#[must_use]
pub fn installer(maison: &Path) -> Vec<Etape> {
    let partage = format!("{}:/labo", dossier(maison).display());
    vec![
        creer_reseau_ferme(),
        etape("Réseau du Labo", &["network", "create", "--ignore", OUVERT]),
        etape("Téléchargement de Kali Linux", &["pull", IMAGE]),
        etape(
            "Création de l'espace",
            &[
                "create", "--replace", "--name", CONTENEUR, "--hostname", "labo", "--network", FERME, "--network", OUVERT,
                "--volume", &partage, "--workdir", "/labo", "--cap-add=NET_RAW", "--security-opt=no-new-privileges",
                "--pids-limit=8192", "--env", "LANG=C.UTF-8", IMAGE, "sleep", "infinity",
            ],
        ),
        etape("Démarrage", &["start", CONTENEUR]),
        dans_le_labo("Préparation", &format!("mkdir -p {TEMOINS} && apt-get update -q")),
    ]
}

fn dans_le_labo(titre: &'static str, script: &str) -> Etape {
    etape(titre, &["exec", "--env", "DEBIAN_FRONTEND=noninteractive", CONTENEUR, "sh", "-ec", script])
}

impl Famille {
    #[must_use]
    pub fn installer(&self) -> Vec<Etape> {
        let script = format!(
            "apt-get update -q; apt-get install -y -q --no-install-recommends {}; touch {TEMOINS}/{}",
            self.paquets.join(" "),
            self.id
        );
        vec![etape("Démarrage", &["start", CONTENEUR]), dans_le_labo("Installation des outils", &script)]
    }
}

/// Branche ou débranche Internet. Les cibles restent joignables.
#[must_use]
pub fn internet(oui: bool) -> Vec<Etape> {
    let (titre, verbe) = if oui { ("Connexion", "connect") } else { ("Déconnexion", "disconnect") };
    vec![etape(titre, &["network", verbe, OUVERT, CONTENEUR])]
}

/// Efface le Labo et ses outils. `~/Labo` n'est pas touché.
#[must_use]
pub fn effacer() -> Vec<Etape> {
    let mut v: Vec<Etape> = CIBLES.iter().flat_map(Cible::arreter).collect();
    v.push(menage("Suppression du Labo", &["rm", "--force", "--time=3", CONTENEUR]));
    v.push(menage("Réseaux", &["network", "rm", "--force", FERME, OUVERT]));
    let images: Vec<&str> = std::iter::once(IMAGE).chain(CIBLES.iter().map(|c| c.image)).collect();
    v.push(menage("Images", &[&["rmi", "--force", "--ignore"], images.as_slice()].concat()));
    v
}

/// Ce qui ouvre un terminal dans le Labo.
#[must_use]
pub fn entrer() -> Vec<String> {
    let v = ["exec", "--interactive", "--tty", "--env", "TERM=xterm-256color", CONTENEUR, "bash", "-l"];
    v.map(String::from).into()
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Etat {
    /// podman est là.
    pub possible: bool,
    pub installe: bool,
    pub en_marche: bool,
    pub internet: bool,
    pub familles: BTreeSet<String>,
    pub cibles: BTreeSet<String>,
}

fn lire_conteneurs(texte: &str) -> Etat {
    let mut e = Etat { possible: true, ..Etat::default() };
    for l in texte.lines() {
        let mut c = l.split('\t');
        let (Some(nom), Some(etat), Some(reseaux)) = (c.next(), c.next(), c.next()) else { continue };
        let marche = etat == "running";
        if nom == CONTENEUR {
            e.installe = true;
            e.en_marche = marche;
            e.internet = reseaux.split([',', ' ', '[', ']']).any(|r| r == OUVERT);
        } else if let Some(id) = nom.strip_prefix("seda-cible-").filter(|_| marche) {
            e.cibles.insert(id.into());
        }
    }
    e
}

/// État actuel. Peut durer une seconde.
#[must_use]
pub fn etat() -> Etat {
    // Pour dessiner la fenêtre sans podman, seulement dans les versions d'essai.
    #[cfg(debug_assertions)]
    if std::env::var_os("SEDA_DEMO").is_some() {
        let v = |l: &[&str]| l.iter().map(|x| (*x).to_string()).collect();
        return Etat {
            possible: true,
            installe: true,
            en_marche: true,
            internet: true,
            familles: v(&["reseau", "web"]),
            cibles: v(&["juice-shop"]),
        };
    }
    let modele = "{{.Names}}\t{{.State}}\t{{.Networks}}";
    let Some(t) = lire(PODMAN, &["ps", "--all", "--filter", "name=^seda-", "--format", modele]) else {
        return Etat::default();
    };
    let mut e = lire_conteneurs(&t);
    if e.en_marche {
        let temoins = lire(PODMAN, &["exec", CONTENEUR, "ls", TEMOINS]).unwrap_or_default();
        e.familles = temoins.lines().filter(|l| FAMILLES.iter().any(|f| f.id == *l)).map(String::from).collect();
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contient(e: &Etape, suite: &[&str]) -> bool {
        e.arguments.windows(suite.len()).any(|f| f.iter().zip(suite).all(|(a, b)| a == b))
    }

    #[test]
    fn le_labo_ne_voit_que_son_dossier() {
        let v = installer(Path::new("/home/moi"));
        let c = v.iter().find(|e| e.arguments[0] == "create").unwrap();
        let montages: Vec<_> = c.arguments.iter().zip(&c.arguments[1..]).filter(|(a, _)| *a == "--volume").collect();
        assert_eq!(montages.len(), 1);
        assert_eq!(montages[0].1, "/home/moi/Labo:/labo");
        assert!(contient(c, &["--security-opt=no-new-privileges"]));
        for e in v.iter().chain(&CIBLES.iter().flat_map(Cible::demarrer).collect::<Vec<_>>()) {
            for a in &e.arguments {
                assert!(!a.contains("privileged=") && a != "--privileged" && a != "--network=host" && a != "host", "{a}");
                assert!(!a.contains("podman.sock") && !a.contains("docker.sock"));
            }
        }
    }

    #[test]
    fn les_cibles_sont_enfermees() {
        for c in &CIBLES {
            let v = c.demarrer();
            let e = v.last().unwrap();
            assert!(contient(e, &["--network", FERME]) && !e.arguments.iter().any(|a| a == OUVERT));
            assert!(contient(e, &["--cap-drop=all", "--security-opt=no-new-privileges"]));
            let port = &e.arguments[e.arguments.iter().position(|a| a == "--publish").unwrap() + 1];
            assert!(port.starts_with("127.0.0.1:"), "visible du réseau : {port}");
            assert!(c.adresse().starts_with("http://127.0.0.1:"));
            assert!(v.iter().any(|e| contient(e, &["--internal", FERME])));
        }
        assert_ne!(CIBLES[0].port, CIBLES[1].port);
    }

    #[test]
    fn etat_lu() {
        let t = "seda-labo\trunning\tseda-labo,seda-labo-internet\nseda-cible-juice-shop\trunning\tseda-labo\n\
                 seda-cible-webgoat\texited\tseda-labo\nabîmé\n";
        let e = lire_conteneurs(t);
        assert!(e.possible && e.installe && e.en_marche && e.internet);
        assert_eq!(e.cibles.iter().map(String::as_str).collect::<Vec<_>>(), ["juice-shop"]);
        assert!(!lire_conteneurs("seda-labo\trunning\t[seda-labo]").internet);
        assert!(lire_conteneurs("seda-labo\trunning\t[seda-labo-internet seda-labo]").internet);
        let e = lire_conteneurs("seda-labo\texited\t");
        assert!(e.installe && !e.en_marche);
        assert!(!lire_conteneurs("").installe);
    }

    #[test]
    fn dossier_partage_prudent() {
        let d = tempfile::tempdir().unwrap();
        creer_dossier(d.path()).unwrap();
        creer_dossier(d.path()).unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(d.path().join("Labo")).unwrap().permissions().mode() & 0o777, 0o700);
        // Un lien ferait partager un autre dossier que celui annoncé.
        let e = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/etc", e.path().join("Labo")).unwrap();
        assert!(creer_dossier(e.path()).is_err());
    }

    #[test]
    fn paquets_et_effacement() {
        for f in &FAMILLES {
            let s = f.installer().last().unwrap().arguments.last().unwrap().clone();
            assert!(f.paquets.iter().all(|p| p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')));
            assert!(s.ends_with(f.id));
        }
        let v = effacer();
        assert!(!v.iter().flat_map(|e| &e.arguments).any(|a| a.contains("/Labo")), "~/Labo n'est jamais effacé");
        assert!(v.iter().any(|e| contient(e, &["rm", "--force", "--time=3", CONTENEUR])));
        assert!(v.iter().all(|e| e.facultative) && installer(Path::new("/x")).iter().all(|e| !e.facultative));
    }
}
