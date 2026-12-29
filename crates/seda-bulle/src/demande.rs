//! Ce que l'on veut ouvrir, et avec quoi.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const AIDE: &str = "\
Usage : seda-bulle [--reseau | --sans-reseau] <lien ou fichier>
        seda-bulle [--reseau] --terminal [fichier]
        seda-bulle [--reseau] --commande <programme> [arguments]

Ouvre dans un espace isolé, qui disparaît à la fermeture : rien n'y voit tes
fichiers, tes mots de passe ni ton réseau local. Un lien a droit à Internet,
un fichier non, sauf si tu ajoutes --reseau.
";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Quoi {
    Lien(String),
    Fichier(PathBuf),
    Terminal(Option<PathBuf>),
    Commande(Vec<OsString>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Demande {
    pub quoi: Quoi,
    pub reseau: bool,
}

/// Programme qui ouvrira le fichier, dans la bulle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Avec {
    Navigateur,
    Editeur,
    Bureautique,
    /// Type inconnu : un terminal, pour regarder sans rien lancer.
    Terminal,
}

/// Lien web, écrit avec ou sans son début. Rien d'autre n'est accepté.
#[must_use]
pub fn lien(texte: &str) -> Option<String> {
    let t = texte.trim();
    if t.is_empty() || t.len() > 8192 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let bas = t.to_ascii_lowercase();
    if bas.starts_with("https://") || bas.starts_with("http://") {
        let reste = t.split_once("://")?.1;
        return (!reste.is_empty() && !reste.starts_with('/')).then(|| t.to_string());
    }
    // « exemple.fr/page » : un nom de site, pas un fichier ni un autre protocole.
    let site = t.split(['/', '?', '#']).next()?;
    let (nom, port) = site.split_once(':').map_or((site, None), |(n, p)| (n, Some(p)));
    let port_bon = port.is_none_or(|p| p.parse::<u16>().is_ok());
    let nom_bon = nom.rsplit_once('.').is_some_and(|(debut, fin)| {
        !debut.is_empty() && fin.len() >= 2 && fin.chars().all(char::is_alphabetic)
    }) && nom.split('.').all(|p| !p.is_empty() && !p.starts_with('-') && p.chars().all(|c| c.is_alphanumeric() || c == '-'));
    (port_bon && nom_bon).then(|| format!("https://{t}"))
}

impl Demande {
    /// # Errors
    /// Message prêt à afficher.
    pub fn lire(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut reseau = None;
        let mut suite = arguments.into_iter().peekable();
        loop {
            let Some(a) = suite.next() else { return Err(AIDE.into()) };
            match a.to_str() {
                Some("--reseau") => reseau = Some(true),
                Some("--sans-reseau") => reseau = Some(false),
                Some("--aide" | "--help" | "-h") => return Err(AIDE.into()),
                Some("--terminal") => {
                    let f = suite.next().map(|f| fichier(Path::new(&f))).transpose()?;
                    if suite.next().is_some() {
                        return Err(AIDE.into());
                    }
                    return Ok(Self { quoi: Quoi::Terminal(f), reseau: reseau.unwrap_or(false) });
                }
                Some("--commande") => {
                    let c: Vec<OsString> = suite.collect();
                    if c.is_empty() {
                        return Err(AIDE.into());
                    }
                    return Ok(Self { quoi: Quoi::Commande(c), reseau: reseau.unwrap_or(false) });
                }
                Some(x) if x.starts_with("--") => return Err(format!("Option inconnue : {x}\n\n{AIDE}")),
                texte => {
                    if suite.next().is_some() {
                        return Err("Un seul fichier ou lien à la fois.".into());
                    }
                    // Un fichier existant passe devant : « rapport.zip » n'est pas un site.
                    let local = texte.map_or(PathBuf::from(&a), |t| adresse_de_fichier(t).unwrap_or_else(|| t.into()));
                    if let Some(l) = texte.filter(|_| !local.exists()).and_then(lien) {
                        return Ok(Self { quoi: Quoi::Lien(l), reseau: reseau.unwrap_or(true) });
                    }
                    return Ok(Self { quoi: Quoi::Fichier(fichier(&local)?), reseau: reseau.unwrap_or(false) });
                }
            }
        }
    }
}

/// `file:///home/moi/mon%20fichier` devient un chemin.
fn adresse_de_fichier(texte: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let reste = texte.strip_prefix("file://")?;
    let chemin = &reste[reste.find('/')?..];
    let mut v = Vec::with_capacity(chemin.len());
    let mut o = chemin.bytes();
    while let Some(b) = o.next() {
        if b == b'%' {
            let chiffre = |c: Option<u8>| char::from(c?).to_digit(16).and_then(|d| u8::try_from(d).ok());
            v.push(chiffre(o.next())? * 16 + chiffre(o.next())?);
        } else {
            v.push(b);
        }
    }
    (!v.contains(&0)).then(|| OsString::from_vec(v).into())
}

/// Vrai chemin d'un fichier ordinaire. Un dossier, un disque ou un tuyau est refusé.
fn fichier(p: &Path) -> Result<PathBuf, String> {
    let vrai = p.canonicalize().map_err(|_| format!("Introuvable : {}", p.display()))?;
    if vrai.metadata().is_ok_and(|m| m.is_file()) {
        Ok(vrai)
    } else {
        Err(format!("Ce n'est pas un fichier : {}", p.display()))
    }
}

/// Choisi d'après la seule fin du nom : lire le contenu ici, hors de la bulle, serait
/// déjà prendre un risque.
#[must_use]
pub fn avec(p: &Path) -> Avec {
    let fin = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match fin.as_str() {
        "pdf" | "html" | "htm" | "xhtml" | "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico"
        | "mp4" | "webm" | "mp3" | "ogg" | "oga" | "ogv" | "opus" | "wav" | "flac" | "m4a" => Avec::Navigateur,
        "txt" | "md" | "log" | "csv" | "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "conf" | "sh" | "bash"
        | "zsh" | "py" | "js" | "ts" | "rs" | "c" | "h" | "cpp" | "java" | "go" | "rb" | "php" | "pl" | "lua" | "sql"
        | "ps1" | "bat" | "cmd" | "vbs" | "eml" | "desktop" | "css" => Avec::Editeur,
        "doc" | "docx" | "docm" | "dotm" | "odt" | "rtf" | "xls" | "xlsx" | "xlsm" | "ods" | "ppt" | "pptx" | "pptm"
        | "odp" => Avec::Bureautique,
        _ => Avec::Terminal,
    }
}

/// Nom donné au fichier dans la bulle. La fin est gardée, elle dit de quel type il s'agit.
#[must_use]
pub fn nom_dans_la_bulle(p: &Path) -> String {
    let propre = |t: &str| -> String {
        t.chars().map(|c| if c.is_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).take(80).collect()
    };
    let fin = p.extension().and_then(|e| e.to_str()).map(propre).unwrap_or_default();
    let mut nom = p.file_stem().map(|n| propre(&n.to_string_lossy())).unwrap_or_default();
    // Un tiret au début passerait pour une option.
    if nom.is_empty() || nom.starts_with(['-', '.']) {
        nom.insert_str(0, "fichier");
    }
    if fin.is_empty() { nom } else { format!("{nom}.{fin}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn d(a: &[&str]) -> Result<Demande, String> {
        Demande::lire(a.iter().map(OsString::from))
    }

    #[test]
    fn liens() {
        for (t, attendu) in [
            ("https://exemple.fr/a?b=c", Some("https://exemple.fr/a?b=c")),
            ("HTTP://exemple.fr", Some("HTTP://exemple.fr")),
            (" exemple.fr/page ", Some("https://exemple.fr/page")),
            ("exemple.fr:8080/x", Some("https://exemple.fr:8080/x")),
            ("été.fr", Some("https://été.fr")),
        ] {
            assert_eq!(lien(t).as_deref(), attendu, "{t}");
        }
        for t in ["", "exemple", "file:///etc/passwd", "javascript:alert(1)", "data:text/html,x", "about:config",
            "ftp://x.fr", "https://", "https:///x", "a b.fr", "x.fr\ny", "../x.fr", "-x.fr", "12.5", "x..fr", "x.fr:99999",
            "chrome://x", "192.168.1.1"] {
            assert_eq!(lien(t), None, "{t:?}");
        }
    }

    #[test]
    fn un_lien_a_internet_un_fichier_non() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("rapport.pdf");
        fs::write(&f, "x").unwrap();
        let f = f.canonicalize().unwrap();
        let c = f.to_str().unwrap();
        assert_eq!(d(&["exemple.fr"]).unwrap(), Demande { quoi: Quoi::Lien("https://exemple.fr".into()), reseau: true });
        assert_eq!(d(&[c]).unwrap(), Demande { quoi: Quoi::Fichier(f.clone()), reseau: false });
        assert!(d(&["--reseau", c]).unwrap().reseau);
        assert!(!d(&["--sans-reseau", "exemple.fr"]).unwrap().reseau);
        assert_eq!(d(&["--terminal"]).unwrap().quoi, Quoi::Terminal(None));
        assert_eq!(d(&["--terminal", c]).unwrap().quoi, Quoi::Terminal(Some(f)));
        assert_eq!(d(&["--commande", "id", "--reseau"]).unwrap(), Demande { quoi: Quoi::Commande(vec!["id".into(), "--reseau".into()]), reseau: false });
    }

    #[test]
    fn adresses_de_fichier() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().canonicalize().unwrap().join("été à la mer.png");
        fs::write(&f, "x").unwrap();
        let a = format!("file://{}/%C3%A9t%C3%A9%20%C3%A0%20la%20mer.png", f.parent().unwrap().display());
        assert_eq!(d(&[&a]).unwrap().quoi, Quoi::Fichier(f));
        for mauvais in ["file://", "file:///%zz", "file:///%00", "file:///%4"] {
            assert!(d(&[mauvais]).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn demandes_refusees() {
        for a in [&[][..], &["--truc"], &["--help"], &["/n/existe/pas"], &["/tmp"], &["/dev/null"], &["a.fr", "b.fr"], &["--commande"], &["--terminal", "/tmp"]] {
            assert!(d(a).is_err(), "{a:?}");
        }
    }

    #[test]
    fn programme_selon_le_type() {
        for (n, a) in [("a.PDF", Avec::Navigateur), ("a.sh", Avec::Editeur), ("a.docm", Avec::Bureautique), ("a.exe", Avec::Terminal), ("a", Avec::Terminal), ("a.pdf.exe", Avec::Terminal), ("a.zip", Avec::Terminal)] {
            assert_eq!(avec(Path::new(n)), a, "{n}");
        }
    }

    #[test]
    fn noms_sans_piege() {
        for (n, a) in [("/x/Mon rapport.pdf", "Mon_rapport.pdf"), ("/x/--profile.pdf", "fichier--profile.pdf"), ("/x/.bashrc", "fichier.bashrc"),
            ("/x/a\"; rm.sh", "a___rm.sh"), ("/x/facture\u{202e}fdp.exe", "facture_fdp.exe"), ("/x/été.png", "été.png")] {
            assert_eq!(nom_dans_la_bulle(Path::new(n)), a);
        }
        assert!(nom_dans_la_bulle(Path::new(&format!("/x/{}.pdf", "a".repeat(200)))).len() < 100);
    }
}
