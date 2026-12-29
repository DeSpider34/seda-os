//! Construction de l'espace isolé : arguments de bubblewrap, et réseau à part.

use seda_bulle::demande::{Avec, Quoi, avec, nom_dans_la_bulle};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Mémoire du dossier personnel jetable, au plus.
const TAILLE: &str = "2147483648";
/// Adresses de la bulle. Son réseau n'existe que pour elle.
pub const ICI: &str = "10.200.200.2";
pub const PASSERELLE: &str = "10.200.200.1";

/// Réseaux privés : box, imprimantes, autres appareils, et services de l'entreprise.
const INTERDITS: [&str; 8] = [
    "10.0.0.0/8",
    "100.64.0.0/10",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "192.0.0.0/24",
    "198.18.0.0/15",
    "224.0.0.0/3",
];

/// Ordres pour `ip -batch` : un paquet vers un réseau privé ne part pas.
#[must_use]
pub fn routes() -> String {
    INTERDITS.iter().map(|r| format!("route add prohibit {r}\n")).collect()
}

/// Options de pasta, qui relie la bulle à Internet sans aucun droit.
#[must_use]
pub fn options_reseau(fichier_pid: &Path, pid: u32) -> Vec<OsString> {
    let mut v: Vec<OsString> = [
        "--quiet", "--ipv4-only", "--config-net", "--no-map-gw",
        "--address", ICI, "--netmask", "24", "--gateway", PASSERELLE,
        "--dns-forward", PASSERELLE,
        // Rien n'entre dans la bulle, et elle ne voit aucun service de cet ordinateur.
        "--tcp-ports", "none", "--udp-ports", "none", "--tcp-ns", "none", "--udp-ns", "none",
        "--pid",
    ]
    .map(OsString::from)
    .into();
    v.push(fichier_pid.into());
    v.push(pid.to_string().into());
    v
}

/// Fichiers préparés à l'extérieur, montrés en lecture seule.
pub struct Preparatifs<'a> {
    /// Dossier où ils se trouvent.
    pub dossier: &'a Path,
    pub ecran: &'a Path,
    /// Modèles livrés avec Seda : réglages du navigateur, invite du terminal.
    pub modeles: &'a Path,
    /// Réglages d'allure de la personne, pour que la bulle ressemble au reste.
    pub cosmic: Option<PathBuf>,
}

/// Contenu des petits fichiers de `/etc` de la bulle.
#[must_use]
pub fn etc(reseau: bool) -> [(&'static str, String); 4] {
    [
        ("passwd", "bulle:x:1000:1000:Bulle:/home/bulle:/bin/bash\n".into()),
        ("group", "bulle:x:1000:\n".into()),
        ("hosts", "127.0.0.1 localhost bulle\n::1 localhost\n".into()),
        ("resolv.conf", if reseau { format!("nameserver {PASSERELLE}\noptions edns0\n") } else { String::new() }),
    ]
}

/// Variables transmises. Tout le reste de l'environnement est effacé.
fn garder(nom: &str) -> bool {
    matches!(nom, "LANG" | "LANGUAGE" | "TZ" | "XCURSOR_THEME" | "XCURSOR_SIZE" | "COLORTERM")
        // Réglages de secours pour une carte graphique capricieuse.
        || matches!(nom, "ICED_BACKEND" | "WGPU_BACKEND" | "LIBGL_ALWAYS_SOFTWARE")
        || nom.starts_with("LC_")
}

/// Commande à lancer dans la bulle, et fichier qu'elle a le droit de lire.
fn programme(quoi: &Quoi, bureautique: bool) -> (Vec<OsString>, Option<&Path>) {
    let mots = |l: &[&str]| l.iter().map(OsString::from).collect::<Vec<_>>();
    let navigateur = |adresse: OsString| {
        let mut v = mots(&["firefox", "--no-remote", "--profile", "/home/bulle/profil", "--name", "org.seda.DansBulle"]);
        v.push(adresse);
        v
    };
    match quoi {
        Quoi::Lien(l) => (navigateur(l.into()), None),
        Quoi::Commande(c) => (c.clone(), None),
        Quoi::Terminal(f) => (mots(&["cosmic-term"]), f.as_deref()),
        Quoi::Fichier(f) => {
            let entree = format!("/entree/{}", nom_dans_la_bulle(f));
            let v = match avec(f) {
                Avec::Navigateur => navigateur(format!("file://{entree}").into()),
                Avec::Editeur => mots(&["cosmic-edit", &entree]),
                Avec::Bureautique if bureautique => mots(&["libreoffice", "--norestore", "--view", &entree]),
                Avec::Bureautique | Avec::Terminal => mots(&["cosmic-term"]),
            };
            (v, Some(f))
        }
    }
}

/// Tous les arguments de bubblewrap. `info` et `attente` sont les numéros des tuyaux.
///
/// Le système est visible en lecture seule. Le dossier personnel, lui, n'existe pas : la
/// bulle en reçoit un vide, en mémoire.
#[must_use]
pub fn arguments(
    quoi: &Quoi,
    p: &Preparatifs,
    variables: impl IntoIterator<Item = (OsString, OsString)>,
    (info, attente): (i32, i32),
    bureautique: bool,
) -> Vec<OsString> {
    let mut v: Vec<OsString> = Vec::with_capacity(160);
    let mut mettre = |l: &[&OsStr]| v.extend(l.iter().map(|x| (*x).to_owned()));
    let s = OsStr::new;
    let (info, attente) = (info.to_string(), attente.to_string());
    mettre(&["--unshare-all", "--die-with-parent", "--new-session", "--clearenv"].map(s));
    mettre(&["--uid", "1000", "--gid", "1000", "--hostname", "bulle", "--cap-drop", "ALL"].map(s));
    mettre(&["--info-fd", &info, "--block-fd", &attente].map(s));

    mettre(&["--ro-bind", "/usr", "/usr"].map(s));
    for (cible, lien) in [("usr/bin", "/bin"), ("usr/sbin", "/sbin"), ("usr/lib", "/lib"), ("usr/lib64", "/lib64")] {
        mettre(&["--symlink", cible, lien].map(s));
    }
    for f in ["fonts", "alternatives", "ld.so.cache", "localtime", "ssl/certs", "ca-certificates", "mime.types", "drirc",
        "vulkan", "glvnd", "libreoffice", "terminfo"] {
        let chemin = format!("/etc/{f}");
        mettre(&["--ro-bind-try", &chemin, &chemin].map(s));
    }
    for (nom, _) in etc(false) {
        mettre(&[s("--ro-bind"), p.dossier.join(nom).as_os_str(), s(&format!("/etc/{nom}"))]);
    }
    mettre(&["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"].map(s));
    // Carte graphique : sans elle, la moindre page serait lente.
    mettre(&["--dev-bind-try", "/dev/dri", "/dev/dri"].map(s));
    for d in ["/sys/dev/char", "/sys/devices"] {
        mettre(&["--ro-bind-try", d, d].map(s));
    }
    mettre(&["--size", TAILLE, "--tmpfs", "/home/bulle", "--dir", "/home/bulle/profil"].map(s));
    for (modele, cible) in [("user.js", "profil/user.js"), ("userChrome.css", "profil/chrome/userChrome.css"), ("bashrc", ".bashrc")] {
        mettre(&[s("--ro-bind"), p.modeles.join(modele).as_os_str(), s(&format!("/home/bulle/{cible}"))]);
    }
    if let Some(c) = &p.cosmic {
        for id in ["CosmicTheme.Dark", "CosmicTheme.Light", "CosmicTheme.Mode", "CosmicTk"] {
            let nom = format!("com.system76.{id}");
            mettre(&[s("--ro-bind-try"), c.join(&nom).as_os_str(), s(&format!("/home/bulle/.config/cosmic/{nom}"))]);
        }
    }
    mettre(&["--perms", "0700", "--tmpfs", "/run/bulle"].map(s));
    mettre(&[s("--ro-bind"), p.ecran.as_os_str(), s("/run/bulle/wayland-0")]);

    let (commande, fichier) = programme(quoi, bureautique);
    if let Some(f) = fichier {
        mettre(&[s("--ro-bind"), f.as_os_str(), s(&format!("/entree/{}", nom_dans_la_bulle(f)))]);
    }
    for (nom, valeur) in [
        ("PATH", "/usr/local/bin:/usr/bin:/usr/sbin"),
        ("HOME", "/home/bulle"),
        ("USER", "bulle"),
        ("SHELL", "/bin/bash"),
        ("XDG_RUNTIME_DIR", "/run/bulle"),
        ("WAYLAND_DISPLAY", "wayland-0"),
        ("XDG_SESSION_TYPE", "wayland"),
        ("XDG_CURRENT_DESKTOP", "COSMIC"),
        ("MOZ_ENABLE_WAYLAND", "1"),
        ("MOZ_APP_REMOTINGNAME", "org.seda.DansBulle"),
        ("SEDA_BULLE", "1"),
    ] {
        mettre(&["--setenv", nom, valeur].map(s));
    }
    for (nom, valeur) in variables {
        if nom.to_str().is_some_and(garder) {
            mettre(&[s("--setenv"), &nom, &valeur]);
        }
    }
    let ici = if fichier.is_some() { "/entree" } else { "/home/bulle" };
    // Plus rien ne peut s'ajouter à la racine.
    mettre(&["--remount-ro", "/", "--chdir", ici, "--"].map(s));
    v.extend(commande);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(quoi: &Quoi) -> Vec<String> {
        let p = Preparatifs {
            dossier: Path::new("/run/user/1/b"),
            ecran: Path::new("/run/user/1/b/ecran"),
            modeles: Path::new("/usr/share/seda/bulle"),
            cosmic: Some("/home/moi/.config/cosmic".into()),
        };
        let env = [("LANG", "fr_FR.UTF-8"), ("SECRET", "x"), ("SSH_AUTH_SOCK", "/x"), ("DBUS_SESSION_BUS_ADDRESS", "x"), ("LC_TIME", "fr"), ("LD_PRELOAD", "x")];
        let v = arguments(quoi, &p, env.map(|(a, b)| (a.into(), b.into())), (7, 8), true);
        v.into_iter().map(|x| x.into_string().unwrap()).collect()
    }

    fn suite(v: &[String], cherche: &[&str]) -> bool {
        v.windows(cherche.len()).any(|f| f.iter().zip(cherche).all(|(a, b)| a == b))
    }

    #[test]
    fn rien_de_personnel_n_entre() {
        for q in [Quoi::Lien("https://x.fr".into()), Quoi::Fichier("/home/moi/Téléchargements/a.pdf".into()), Quoi::Terminal(None), Quoi::Commande(vec!["id".into()])] {
            let v = args(&q);
            assert!(suite(&v, &["--unshare-all"]) && suite(&v, &["--clearenv"]) && suite(&v, &["--new-session"]));
            assert!(!v.iter().any(|a| a == "--share-net"), "le réseau de l'ordinateur n'est jamais partagé");
            // Aucun montage ouvert en écriture, à part la carte graphique.
            assert!(!v.iter().any(|a| a == "--bind" || a == "--bind-try" || a == "--dev-bind"));
            for (i, a) in v.iter().enumerate().filter(|(_, a)| a.starts_with("--ro-bind") || *a == "--dev-bind-try") {
                let source = &v[i + 1];
                let permis = ["/usr", "/etc/", "/sys/", "/run/user/1/b", "/usr/share/seda/bulle", "/dev/dri", "/home/moi/.config/cosmic/com.system76.Cosmic"]
                    .iter().any(|d| source.starts_with(d)) || source == "/home/moi/Téléchargements/a.pdf";
                assert!(permis, "{a} {source}");
                assert!(!["/etc", "/etc/passwd", "/etc/shadow", "/run", "/home", "/", "/var"].contains(&source.as_str()));
            }
            let fin = v.iter().position(|a| a == "--").unwrap();
            for secret in ["SECRET", "SSH_AUTH_SOCK", "DBUS_SESSION_BUS_ADDRESS", "LD_PRELOAD"] {
                assert!(!v[..fin].iter().any(|a| a == secret), "{secret}");
            }
            assert!(suite(&v, &["--setenv", "LANG", "fr_FR.UTF-8"]) && suite(&v, &["--setenv", "LC_TIME", "fr"]));
        }
    }

    #[test]
    fn le_bon_programme() {
        let apres = |q: &Quoi| { let v = args(q); let i = v.iter().position(|a| a == "--").unwrap(); v[i + 1..].to_vec() };
        let v = apres(&Quoi::Lien("https://x.fr/--a".into()));
        assert_eq!((v[0].as_str(), v.last().unwrap().as_str()), ("firefox", "https://x.fr/--a"));
        let q = Quoi::Fichier("/d/--mon doc.pdf".into());
        assert_eq!(apres(&q).last().unwrap(), "file:///entree/fichier--mon_doc.pdf");
        assert!(suite(&args(&q), &["--ro-bind", "/d/--mon doc.pdf", "/entree/fichier--mon_doc.pdf"]));
        assert_eq!(apres(&Quoi::Fichier("/d/a.sh".into())), ["cosmic-edit", "/entree/a.sh"]);
        assert_eq!(apres(&Quoi::Fichier("/d/a.docm".into()))[0], "libreoffice");
        assert_eq!(apres(&Quoi::Fichier("/d/a.exe".into())), ["cosmic-term"]);
        assert_eq!(apres(&Quoi::Commande(vec!["id".into(), "-u".into()])), ["id", "-u"]);
    }

    #[test]
    fn reseau_a_part() {
        let r = routes();
        for prive in ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16"] {
            assert!(r.contains(&format!("route add prohibit {prive}\n")));
        }
        let o: Vec<String> = options_reseau(Path::new("/r/pid"), 42).into_iter().map(|x| x.into_string().unwrap()).collect();
        assert_eq!(o.last().unwrap(), "42");
        for (a, b) in [("--tcp-ports", "none"), ("--udp-ports", "none"), ("--tcp-ns", "none"), ("--udp-ns", "none")] {
            assert!(suite(&o, &[a, b]), "{a}");
        }
        assert!(o.contains(&"--no-map-gw".to_string()));
        assert!(etc(false)[3].1.is_empty() && etc(true)[3].1.contains(PASSERELLE));
        assert!(!etc(true)[0].1.contains("root"));
    }
}
