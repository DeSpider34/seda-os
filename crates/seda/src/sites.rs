//! Sites en applis : un site a son icône, sa fenêtre et sa place dans le lanceur et l'Orbe.
//!
//! Chaque site a son propre profil Firefox, donc ses propres comptes : le reste de la
//! navigation ne le voit pas, et lui non plus.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::commande::lire_avant;
use crate::recherche::normaliser;

const CURL: &str = "/usr/bin/curl";
const FIREFOX: &str = "/usr/bin/firefox";
const MODELES: &str = "/usr/share/seda/site";
const PREFIXE: &str = "org.seda.Site-";
/// Une page d'accueil ou une icône au-delà de cette taille n'en est pas une.
const PAGE: usize = 200 * 1024;
const ICONE: u64 = 2 * 1024 * 1024;

/// Sites proposés d'un clic.
pub const IDEES: [(&str, &str); 12] = [
    ("Claude", "https://claude.ai/"),
    ("ChatGPT", "https://chatgpt.com/"),
    ("Notion", "https://www.notion.so/"),
    ("Gmail", "https://mail.google.com/"),
    ("Google Agenda", "https://calendar.google.com/"),
    ("Google Docs", "https://docs.google.com/"),
    ("Outlook", "https://outlook.office.com/"),
    ("Teams", "https://teams.microsoft.com/"),
    ("WhatsApp", "https://web.whatsapp.com/"),
    ("YouTube", "https://www.youtube.com/"),
    ("Figma", "https://www.figma.com/"),
    ("GitHub", "https://github.com/"),
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Site {
    /// Nom court, en lettres simples : sert de nom de dossier.
    pub id: String,
    pub nom: String,
    pub adresse: String,
    pub icone: PathBuf,
}

fn donnees() -> io::Result<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(".local/share")))
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Complète et contrôle une adresse tapée à la main. Seuls les sites web passent.
#[must_use]
pub fn adresse(tape: &str) -> Option<String> {
    let t = tape.trim();
    let bas = t.to_ascii_lowercase();
    let entiere = if bas.starts_with("https://") || bas.starts_with("http://") {
        t.to_string()
    } else if bas.contains("://") || bas.starts_with(['/', '-', '.']) {
        return None;
    } else {
        format!("https://{t}")
    };
    if entiere.len() > 2000 || entiere.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '<' | '>' | '`')) {
        return None;
    }
    let h = hote(&entiere)?;
    let nom = h.split(':').next()?;
    let bon = nom == "localhost" || (nom.contains('.') && nom.split('.').all(|m| !m.is_empty()));
    (bon && nom.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'))).then(|| if entiere.matches('/').count() == 2 { entiere + "/" } else { entiere })
}

/// Nom du serveur, port compris. Une adresse « gentil.fr@mechant.fr » n'en a pas.
fn hote(adresse: &str) -> Option<&str> {
    let apres = adresse.split_once("://")?.1;
    let h = apres.split(['/', '?', '#']).next()?;
    (!h.is_empty() && !h.contains('@')).then_some(h)
}

/// « https://www.notion.so/ » donne « Notion ».
fn nom_probable(adresse: &str) -> String {
    let h = hote(adresse).unwrap_or("Site").split(':').next().unwrap_or("Site");
    let h = h.strip_prefix("www.").unwrap_or(h);
    let mots: Vec<&str> = h.split('.').collect();
    let mot = if mots.len() >= 2 { mots[mots.len() - 2] } else { h };
    let mut c = mot.chars();
    c.next().map_or(String::from("Site"), |p| p.to_uppercase().chain(c).collect())
}

fn identifiant(nom: &str, pris: &[String]) -> String {
    let mut base = String::new();
    for c in normaliser(nom).chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.ends_with('-') && !base.is_empty() {
            base.push('-');
        }
    }
    let base: String = base.trim_matches('-').chars().take(40).collect();
    let base = if base.is_empty() { "site".to_string() } else { base };
    (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") }).find(|n| !pris.contains(n)).unwrap_or(base)
}

fn id_valable(id: &str) -> bool {
    !id.is_empty() && id.len() <= 50 && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Une ligne de lanceur : ni retour, ni barre oblique inverse.
fn propre(nom: &str) -> String {
    let n: String = nom.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control() && *c != '\\').take(48).collect();
    n.trim().to_string()
}

// --- Lecture de la page d'accueil

/// Valeur d'un attribut dans une balise. Les guillemets sont facultatifs en HTML.
fn attribut<'a>(balise: &'a str, nom: &str) -> Option<&'a str> {
    // Minuscules ASCII seulement : les positions restent les mêmes.
    let bas = balise.to_ascii_lowercase();
    let mut depuis = 0;
    while let Some(i) = bas[depuis..].find(nom).map(|i| i + depuis) {
        depuis = i + nom.len();
        let avant = bas[..i].chars().next_back();
        let reste = balise[depuis..].trim_start();
        if avant.is_some_and(|c| c.is_ascii_whitespace() || matches!(c, '"' | '\''))
            && let Some(v) = reste.strip_prefix('=')
        {
            let v = v.trim_start();
            return match v.chars().next()? {
                g @ ('"' | '\'') => v[1..].split(g).next(),
                _ => v.split(|c: char| c.is_ascii_whitespace() || c == '>').next(),
            };
        }
    }
    None
}

fn balises<'a>(page: &'a str, nom: &'a str) -> impl Iterator<Item = &'a str> {
    page.split('<').filter_map(move |b| {
        let debut = b.get(..nom.len())?;
        let suite = b[nom.len()..].chars().next()?;
        (debut.eq_ignore_ascii_case(nom) && (suite.is_ascii_whitespace() || suite == '>')).then(|| b.split('>').next().unwrap_or(b))
    })
}

fn sans_codes(t: &str) -> String {
    [("&amp;", "&"), ("&#39;", "'"), ("&#x27;", "'"), ("&quot;", "\""), ("&nbsp;", " "), ("&eacute;", "é"), ("&egrave;", "è"), ("&lt;", "‹"), ("&gt;", "›")]
        .iter()
        .fold(t.to_string(), |t, (a, b)| t.replace(a, b))
}

/// Nom que le site se donne, s'il est court.
fn nom_du_site(page: &str) -> Option<String> {
    let meta = |cle: &str| {
        balises(page, "meta")
            .find(|b| attribut(b, "property").or_else(|| attribut(b, "name")).is_some_and(|n| n.eq_ignore_ascii_case(cle)))
            .and_then(|b| attribut(b, "content"))
    };
    ["application-name", "apple-mobile-web-app-title", "og:site_name"]
        .into_iter()
        .filter_map(meta)
        .map(|n| propre(&sans_codes(n)))
        .find(|n| (2..=30).contains(&n.chars().count()))
}

/// Adresse complète d'un lien trouvé dans une page.
fn relier(base: &str, lien: &str) -> Option<String> {
    let l = sans_codes(lien.trim());
    let (protocole, _) = base.split_once("://")?;
    let entier = if l.starts_with("https://") || l.starts_with("http://") {
        l
    } else if let Some(r) = l.strip_prefix("//") {
        format!("{protocole}://{r}")
    } else if l.contains(':') {
        return None;
    } else if l.starts_with('/') {
        format!("{protocole}://{}{l}", hote(base)?)
    } else {
        let sans = base.split(['?', '#']).next()?;
        let dossier = if sans.matches('/').count() > 2 { &sans[..=sans.rfind('/')?] } else { sans };
        format!("{}/{l}", dossier.trim_end_matches('/'))
    };
    adresse(&entier)
}

/// Icônes annoncées par la page, la plus grande d'abord.
fn icones(page: &str, base: &str) -> Vec<String> {
    let mut v: Vec<(u32, String)> = balises(page, "link")
        .filter_map(|b| {
            let rel = attribut(b, "rel")?.to_ascii_lowercase();
            let pomme = rel.contains("apple-touch-icon");
            if !pomme && !rel.split_whitespace().any(|r| r == "icon") {
                return None;
            }
            let taille = attribut(b, "sizes")
                .and_then(|s| s.split(['x', 'X']).next()?.trim().parse().ok())
                .unwrap_or(if pomme { 180 } else { 32 });
            Some((taille.min(1024), relier(base, attribut(b, "href")?)?))
        })
        .collect();
    v.sort_by_key(|(taille, _)| std::cmp::Reverse(*taille));
    let mut v: Vec<String> = v.into_iter().map(|(_, l)| l).take(4).collect();
    v.extend(relier(base, "/apple-touch-icon.png"));
    v.dedup();
    v
}

/// Côté d'une image PNG carrée ou presque, si c'en est une et qu'elle est assez grande.
fn png(o: &[u8]) -> Option<u32> {
    if !o.starts_with(b"\x89PNG\r\n\x1a\n") || o.get(12..16)? != b"IHDR" {
        return None;
    }
    let lire = |i: usize| Some(u32::from_be_bytes(o.get(i..i + 4)?.try_into().ok()?));
    let (l, h) = (lire(16)?, lire(20)?);
    ((48..=2048).contains(&l) && (48..=2048).contains(&h) && l.abs_diff(h) * 5 <= l).then_some(l)
}

fn telecharger(adresse: &str, vers: &Path, max: u64) -> bool {
    let (Some(vers), max) = (vers.to_str(), max.to_string()) else { return false };
    lire_avant(
        CURL,
        &[
            "--silent", "--fail", "--location", "--max-redirs", "6", "--max-time", "9", "--max-filesize", &max,
            "--proto", "=http,https", "--proto-redir", "=http,https", "--compressed",
            "--user-agent", "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
            "--output", vers, "--", adresse,
        ],
        Duration::from_secs(12),
    )
    .is_some()
}

/// Ce que l'on a pu apprendre d'un site avant de l'ajouter.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Decouverte {
    pub adresse: String,
    pub nom: String,
    /// Image PNG du site. Vide : une icône sera dessinée.
    icone: Vec<u8>,
}

/// Regarde un site : son nom et son icône. Hors ligne, ou s'il refuse, on devine le nom.
///
/// # Errors
/// Si l'adresse n'est pas celle d'un site.
pub fn decouvrir(tape: &str) -> Result<Decouverte, String> {
    let adresse = adresse(tape).ok_or("cette adresse n'est pas celle d'un site web")?;
    let mut d = Decouverte { nom: nom_probable(&adresse), icone: Vec::new(), adresse };
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let ici = base.join(format!("seda-site-{}", std::process::id()));
    let _ = fs::remove_dir_all(&ici);
    if fs::DirBuilder::new().mode(0o700).create(&ici).is_err() {
        return Ok(d);
    }
    let f = ici.join("page");
    if telecharger(&d.adresse, &f, 6 * 1024 * 1024) {
        let octets = fs::read(&f).unwrap_or_default();
        let page = String::from_utf8_lossy(&octets[..octets.len().min(PAGE)]).into_owned();
        if let Some(n) = nom_du_site(&page) {
            d.nom = n;
        }
        for lien in icones(&page, &d.adresse) {
            let f = ici.join("icone");
            if telecharger(&lien, &f, ICONE) {
                let o = fs::read(&f).unwrap_or_default();
                if png(&o).is_some() {
                    d.icone = o;
                    break;
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&ici);
    Ok(d)
}

/// Icône de secours : la première lettre, sur la soie violette.
fn dessiner(nom: &str) -> String {
    let lettre = nom.chars().find(|c| c.is_alphanumeric()).unwrap_or('S').to_uppercase().next().unwrap_or('S');
    // Une teinte par nom, dans les couleurs de Seda.
    let (haut, bas) = [("#8B6CF6", "#4B2FB0"), ("#5AA9F7", "#22539E"), ("#3DC79A", "#14694D"), ("#F08BB4", "#9A3363"), ("#F0A35C", "#97501A")]
        [nom.bytes().map(usize::from).sum::<usize>() % 5];
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><defs><linearGradient id=\"g\" x2=\"0\" y2=\"1\">\
         <stop stop-color=\"{haut}\"/><stop offset=\"1\" stop-color=\"{bas}\"/></linearGradient></defs>\
         <rect x=\"4\" y=\"4\" width=\"56\" height=\"56\" rx=\"17\" fill=\"url(#g)\"/>\
         <text x=\"32\" y=\"43\" font-family=\"Figtree, sans-serif\" font-size=\"32\" font-weight=\"700\" text-anchor=\"middle\" fill=\"#fff\">{lettre}</text></svg>\n"
    )
}

fn ecrire(ou: &Path, contenu: &[u8]) -> io::Result<()> {
    let provisoire = ou.with_extension("seda-tmp");
    let _ = fs::remove_file(&provisoire);
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(&provisoire)?.write_all(contenu)?;
    fs::rename(&provisoire, ou)
}

fn lanceur(s: &Site) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nGenericName=Site web\nComment={}\nExec=/usr/local/bin/seda site {}\nIcon={}\n\
         Terminal=false\nCategories=Network;\nKeywords=site;web;\nStartupNotify=true\nStartupWMClass={PREFIXE}{}\nX-Seda-Site={}\n",
        s.nom, s.adresse.replace('\\', ""), s.id, s.icone.display(), s.id, s.adresse
    )
}

fn lire_lanceur(id: &str, t: &str) -> Option<Site> {
    let v = |cle: &str| t.lines().find_map(|l| l.strip_prefix(cle)?.strip_prefix('=')).map(str::to_string);
    Some(Site { id: id.into(), nom: v("Name")?, adresse: adresse(&v("X-Seda-Site")?)?, icone: v("Icon")?.into() })
}

fn lanceurs() -> io::Result<PathBuf> {
    Ok(donnees()?.join("applications"))
}

fn chemin_lanceur(id: &str) -> io::Result<PathBuf> {
    Ok(lanceurs()?.join(format!("{PREFIXE}{id}.desktop")))
}

/// Sites ajoutés, par ordre alphabétique.
#[must_use]
pub fn liste() -> Vec<Site> {
    let mut v: Vec<Site> = lanceurs()
        .and_then(fs::read_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().into_string().ok()?;
            let id = n.strip_prefix(PREFIXE)?.strip_suffix(".desktop")?;
            id_valable(id).then_some(())?;
            lire_lanceur(id, &fs::read_to_string(e.path()).ok()?)
        })
        .collect();
    v.sort_by_cached_key(|s| normaliser(&s.nom));
    v
}

/// Ajoute un site au lanceur.
///
/// # Errors
/// Message prêt à afficher.
pub fn ajouter(d: &Decouverte, nom: &str) -> Result<Site, String> {
    let r = (|| {
        let nom = Some(propre(nom)).filter(|n| !n.is_empty()).unwrap_or_else(|| nom_probable(&d.adresse));
        let pris: Vec<String> = liste().into_iter().map(|s| s.id).collect();
        let id = identifiant(&nom, &pris);
        let dossier = donnees()?.join("seda/sites").join(&id);
        // Le profil contient les sessions ouvertes : à la personne seule.
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dossier.join("profil/chrome"))?;
        let icone = dossier.join(if d.icone.is_empty() { "icone.svg" } else { "icone.png" });
        if d.icone.is_empty() { ecrire(&icone, dessiner(&nom).as_bytes())? } else { ecrire(&icone, &d.icone)? }
        let s = Site { id, nom, adresse: d.adresse.clone(), icone };
        fs::create_dir_all(lanceurs()?)?;
        ecrire(&chemin_lanceur(&s.id)?, lanceur(&s).as_bytes())?;
        Ok(s)
    })();
    r.map_err(|e: io::Error| format!("ce site n'a pas pu être ajouté : {e}"))
}

/// Retire un site, avec ses comptes et ses données.
///
/// # Errors
/// Message prêt à afficher.
pub fn retirer(id: &str) -> Result<(), String> {
    if !id_valable(id) {
        return Err("site inconnu".into());
    }
    // Firefox réécrirait son profil derrière nous.
    if donnees().is_ok_and(|d| en_cours(&d.join("seda/sites").join(id).join("profil"))) {
        return Err("ferme d'abord la fenêtre de ce site".into());
    }
    let r = (|| {
        fs::remove_file(chemin_lanceur(id)?)?;
        match fs::remove_dir_all(donnees()?.join("seda/sites").join(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    })();
    r.map_err(|e: io::Error| format!("ce site n'a pas pu être retiré : {e}"))
}

/// Firefox laisse dans son profil un lien « adresse:+numéro » tant qu'il tourne.
fn en_cours(profil: &Path) -> bool {
    fs::read_link(profil.join("lock")).is_ok_and(|l| {
        let l = l.to_string_lossy();
        let pid = l.rsplit(['+', ':']).next().and_then(|p| p.parse::<u32>().ok());
        pid.is_some_and(|p| Path::new("/proc").join(p.to_string()).exists())
    })
}

/// Site déjà ouvert : sa fenêtre revient devant, plutôt qu'un onglet en double.
#[must_use]
pub fn montrer(id: &str) -> bool {
    id_valable(id)
        && donnees().is_ok_and(|d| en_cours(&d.join("seda/sites").join(id).join("profil")))
        && Command::new("/usr/local/bin/seda-volets")
            .args(["montrer", &format!("{PREFIXE}{id}")])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

/// Commande qui ouvre un site déjà ajouté.
///
/// # Errors
/// Message prêt à afficher.
pub fn ouvrir(id: &str) -> Result<Command, String> {
    if !id_valable(id) {
        return Err("site inconnu".into());
    }
    if !Path::new(FIREFOX).exists() {
        return Err("il faut Firefox pour ouvrir tes sites : installe-le dans le Store".into());
    }
    let r = (|| {
        let s = lire_lanceur(id, &fs::read_to_string(chemin_lanceur(id)?)?).ok_or(io::ErrorKind::InvalidData)?;
        let profil = donnees()?.join("seda/sites").join(id).join("profil");
        fs::DirBuilder::new().recursive(true).mode(0o700).create(profil.join("chrome"))?;
        // Recopiés à chaque fois : une mise à jour de Seda profite aussi aux anciens sites.
        for (de, vers) in [("user.js", "user.js"), ("userChrome.css", "chrome/userChrome.css")] {
            if let Ok(t) = fs::read(Path::new(MODELES).join(de)) {
                ecrire(&profil.join(vers), &t)?;
            }
        }
        let mut c = Command::new(FIREFOX);
        c.arg("--profile").arg(profil).args(["--name", &format!("{PREFIXE}{id}")]).arg(&s.adresse);
        Ok(c)
    })();
    r.map_err(|e: io::Error| format!("ce site ne s'ouvre pas : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_acceptees_et_refusees() {
        assert_eq!(adresse("notion.so").as_deref(), Some("https://notion.so/"));
        assert_eq!(adresse(" https://a.fr/x?y=1#z ").as_deref(), Some("https://a.fr/x?y=1#z"));
        assert_eq!(adresse("http://localhost:3000").as_deref(), Some("http://localhost:3000/"));
        for mauvaise in ["", "bonjour", "file:///etc/passwd", "javascript:alert(1)", "javascript://a.fr", "-P", "--help", "a b.fr", "https://", "https://banque.fr@pirate.fr/", "a..fr", "https://a.fr/\"x", "/etc", "https://a.fr/\nExec=rm"] {
            assert_eq!(adresse(mauvaise), None, "{mauvaise}");
        }
    }

    #[test]
    fn noms_et_identifiants() {
        assert_eq!(nom_probable("https://www.notion.so/"), "Notion");
        assert_eq!(nom_probable("https://mail.google.com/mail"), "Google");
        assert_eq!(identifiant("Élève & Prof !", &[]), "eleve-prof");
        assert_eq!(identifiant("../..", &[]), "site");
        assert_eq!(identifiant("Notion", &["notion".into(), "notion-2".into()]), "notion-3");
        assert_eq!(propre(" a\nExec=b \\ c "), "a Exec=b  c");
        assert!(!id_valable("../x") && !id_valable("") && id_valable("notion-2"));
    }

    const PAGE_ICI: &str = r#"<html><HEAD><title>Un titre bien trop long pour une appli</title>
      <meta property="og:site_name" content="Mon &amp; site"><meta name=viewport content=x>
      <link rel="stylesheet" href="/s.css"><link rel="icon" sizes="32x32" href="petit.png">
      <LINK REL='apple-touch-icon' HREF='//cdn.a.fr/grand.png'><link rel=icon sizes=512x512 href=/g.png>
      <link rel="icon" href="data:image/png;base64,AAAA"><link rel="icon" href="javascript:x"></html>"#;

    #[test]
    fn page_d_accueil_lue() {
        assert_eq!(nom_du_site(PAGE_ICI).as_deref(), Some("Mon & site"));
        assert_eq!(
            icones(PAGE_ICI, "https://a.fr/app/x"),
            ["https://a.fr/g.png", "https://cdn.a.fr/grand.png", "https://a.fr/app/petit.png", "https://a.fr/apple-touch-icon.png"]
        );
        for bizarre in ["", "<", "<link", "<link rel", "<link rel=", "<link rel=\"", "<meta é=ü content>", "<LINK rel=icon href>"] {
            let _ = (nom_du_site(bizarre), icones(bizarre, "https://a.fr/"));
        }
    }

    #[test]
    fn profil_en_cours_ou_non() {
        let d = std::env::temp_dir().join(format!("seda-sites-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let lien = d.join("lock");
        assert!(!en_cours(&d));
        for (vers, attendu) in [
            (format!("127.0.1.1:+{}", std::process::id()), true),
            ("127.0.1.1:+4294967295".into(), false),
            ("n'importe quoi".into(), false),
        ] {
            let _ = fs::remove_file(&lien);
            std::os::unix::fs::symlink(&vers, &lien).unwrap();
            assert_eq!(en_cours(&d), attendu, "{vers}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn seules_les_vraies_images_passent() {
        let mut o = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        o.extend([0, 0, 0, 180, 0, 0, 0, 180]);
        assert_eq!(png(&o), Some(180));
        assert_eq!(png(&o[..20]), None);
        o[19] = 16;
        assert_eq!(png(&o), None);
        assert_eq!(png(b"<svg onload=x>"), None);
    }

    #[test]
    fn le_lanceur_se_relit() {
        let s = Site { id: "notion".into(), nom: "Notion".into(), adresse: "https://www.notion.so/x?a=%20b".into(), icone: "/i/icone.png".into() };
        assert_eq!(lire_lanceur("notion", &lanceur(&s)), Some(s));
        assert_eq!(lire_lanceur("x", "Name=a\nIcon=b\nX-Seda-Site=file:///etc/passwd\n"), None);
        for (nom, a) in IDEES {
            assert_eq!(adresse(a).as_deref(), Some(a), "{nom}");
        }
        assert!(dessiner("élan").contains(">É<"));
    }
}
