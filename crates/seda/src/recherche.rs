//! Recherche du lanceur : applis, fichiers et calculs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// Minuscules et sans accents : « Éditeur » se trouve en tapant « edi ».
#[must_use]
pub fn normaliser(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    for c in texte.chars().flat_map(char::to_lowercase) {
        s.push_str(match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => "a",
            'ç' => "c",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'œ' => "oe",
            'æ' => "ae",
            '’' => "'",
            _ => {
                s.push(c);
                continue;
            }
        });
    }
    s
}

/// Textes d'une appli où chercher, préparés une seule fois.
#[derive(Clone, Debug, Default)]
pub struct Index {
    nom: String,
    /// Catégorie, mots-clés et description courte.
    autres: String,
}

impl Index {
    #[must_use]
    pub fn nouveau<'a>(nom: &str, autres: impl IntoIterator<Item = &'a str>) -> Self {
        let autres: Vec<String> = autres.into_iter().map(normaliser).collect();
        Self { nom: normaliser(nom), autres: autres.join(" ") }
    }

    /// Plus c'est haut, mieux ça correspond. `None` : rien à voir.
    /// `requete` doit déjà être passée par [`normaliser`].
    #[must_use]
    pub fn score(&self, requete: &str) -> Option<u32> {
        let requete = requete.trim();
        if requete.is_empty() {
            return Some(0);
        }
        if self.nom == requete {
            return Some(1000);
        }
        if self.nom.starts_with(requete) {
            return Some(800);
        }
        if debut_de_mot(&self.nom, requete) {
            return Some(600);
        }
        if initiales(&self.nom).starts_with(requete) && requete.len() > 1 {
            return Some(500);
        }
        if self.nom.contains(requete) {
            return Some(400);
        }
        // Chaque mot tapé doit se trouver quelque part.
        let partout = requete
            .split_whitespace()
            .all(|m| debut_de_mot(&self.nom, m) || debut_de_mot(&self.autres, m));
        if partout {
            return Some(250);
        }
        // Lettres dans l'ordre, pour les fautes de frappe : « frfx » trouve « firefox ».
        (requete.len() > 2 && dans_l_ordre(&self.nom, requete)).then_some(100)
    }
}

fn mots(texte: &str) -> impl Iterator<Item = (usize, char)> {
    let mut avant = ' ';
    texte.char_indices().filter(move |&(_, c)| {
        let debut = c.is_alphanumeric() && !avant.is_alphanumeric();
        avant = c;
        debut
    })
}

fn debut_de_mot(texte: &str, m: &str) -> bool {
    mots(texte).any(|(i, _)| texte[i..].starts_with(m))
}

fn initiales(texte: &str) -> String {
    mots(texte).map(|(_, c)| c).collect()
}

fn dans_l_ordre(texte: &str, lettres: &str) -> bool {
    let mut t = texte.chars();
    let mut l = lettres.chars();
    // La première lettre doit être la bonne, sinon tout se ressemble.
    l.next() == t.next() && l.all(|c| t.any(|d| d == c))
}

/// Nombre d'ouvertures de chaque appli. Les plus utilisées passent devant.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Habitudes(HashMap<String, u32>);

impl Habitudes {
    fn chemin() -> Option<PathBuf> {
        let base = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|h| h.join(".local/state")))?;
        Some(base.join("seda/lanceur"))
    }

    #[must_use]
    pub fn lire_texte(texte: &str) -> Self {
        Self(
            texte
                .lines()
                .take(2000)
                .filter_map(|l| {
                    let (n, id) = l.split_once(' ')?;
                    Some((id.to_string(), n.parse().ok()?))
                })
                .collect(),
        )
    }

    #[must_use]
    pub fn texte(&self) -> String {
        let mut v: Vec<_> = self.0.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        v.iter().map(|(id, n)| format!("{n} {id}\n")).collect()
    }

    #[must_use]
    pub fn charger() -> Self {
        Self::chemin()
            .and_then(|c| fs::read_to_string(c).ok())
            .map_or_else(Self::default, |t| Self::lire_texte(&t))
    }

    /// Bonus ajouté au score : assez pour départager, jamais pour cacher un meilleur nom.
    #[must_use]
    pub fn bonus(&self, id: &str) -> u32 {
        self.0.get(id).map_or(0, |n| (*n * 4).min(90))
    }

    pub fn ajouter(&mut self, id: &str) {
        if id.contains(['\n', '\r']) {
            return;
        }
        let n = self.0.entry(id.to_string()).or_default();
        *n = n.saturating_add(1);
        // De temps en temps, tout est divisé par deux : les habitudes changent.
        if self.0.values().any(|n| *n > 60) {
            self.0.values_mut().for_each(|n| *n /= 2);
            self.0.retain(|_, n| *n > 0);
        }
    }

    /// # Errors
    /// Si le dossier personnel n'est pas accessible en écriture.
    pub fn enregistrer(&self) -> io::Result<()> {
        let chemin = Self::chemin().ok_or(io::ErrorKind::NotFound)?;
        if let Some(d) = chemin.parent() {
            fs::create_dir_all(d)?;
        }
        let nouveau = chemin.with_extension("nouveau");
        fs::write(&nouveau, self.texte())?;
        fs::rename(nouveau, chemin)
    }
}

/// Fichier trouvé dans le dossier personnel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fichier {
    pub chemin: PathBuf,
    pub nom: String,
    pub dossier: bool,
    normalise: String,
}

impl Fichier {
    fn nouveau(chemin: PathBuf, dossier: bool) -> Option<Self> {
        let nom = chemin.file_name()?.to_string_lossy().into_owned();
        let normalise = normaliser(&nom);
        Some(Self { chemin, nom, dossier, normalise })
    }
}

const PROFONDEUR: usize = 6;
const NOMBRE: usize = 60_000;
/// Des milliers de petits fichiers que personne ne cherche.
const IGNORES: &[&str] = &["node_modules", "target", "__pycache__", "venv"];

/// Liste les fichiers du dossier, sans les cachés et sans suivre les liens.
#[must_use]
pub fn inventaire(racine: &Path) -> Vec<Fichier> {
    let mut trouves = Vec::new();
    // En largeur : si la limite est atteinte, ce sont les plus enfouis qui manquent.
    let mut niveau = vec![racine.to_path_buf()];
    for _ in 0..PROFONDEUR {
        let mut suivant = Vec::new();
        for dossier in &niveau {
            let Ok(lecture) = fs::read_dir(dossier) else { continue };
            for entree in lecture.flatten() {
                let nom = entree.file_name();
                let nom = nom.to_string_lossy();
                if nom.starts_with('.') || IGNORES.contains(&nom.as_ref()) {
                    continue;
                }
                let Ok(genre) = entree.file_type() else { continue };
                if genre.is_dir() {
                    suivant.push(entree.path());
                }
                if genre.is_dir() || genre.is_file() {
                    trouves.extend(Fichier::nouveau(entree.path(), genre.is_dir()));
                }
                if trouves.len() >= NOMBRE {
                    return trouves;
                }
            }
        }
        niveau = suivant;
    }
    trouves
}

/// Les fichiers qui correspondent le mieux, au plus `nombre`.
#[must_use]
pub fn fichiers<'a>(tous: &'a [Fichier], requete: &str, nombre: usize) -> Vec<&'a Fichier> {
    let requete = requete.trim();
    if requete.chars().count() < 2 {
        return Vec::new();
    }
    let mut v: Vec<(u32, &Fichier)> = tous
        .iter()
        .filter_map(|f| {
            let s = if f.normalise.starts_with(requete) {
                3
            } else if debut_de_mot(&f.normalise, requete) {
                2
            } else if requete.len() > 2 && f.normalise.contains(requete) {
                1
            } else {
                return None;
            };
            Some((s, f))
        })
        .collect();
    v.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then(a.chemin.components().count().cmp(&b.chemin.components().count()))
            .then(a.normalise.len().cmp(&b.normalise.len()))
            .then(a.chemin.cmp(&b.chemin))
    });
    v.into_iter().take(nombre).map(|(_, f)| f).collect()
}

/// Résultat d'un calcul tapé dans la recherche, déjà écrit à la française.
/// `None` si ce n'est pas un calcul : « 12 » ou « firefox » n'en sont pas.
#[must_use]
pub fn calculer(texte: &str) -> Option<String> {
    let texte = texte.trim().trim_end_matches('=');
    if texte.len() > 120 || !texte.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut c = Calcul { lettres: texte.chars().filter(|c| !c.is_whitespace()).collect(), i: 0, operations: 0, niveau: 0 };
    let v = c.somme()?;
    (c.i == c.lettres.len() && c.operations > 0 && v.is_finite()).then(|| ecrire(v))
}

fn ecrire(v: f64) -> String {
    let arrondi = format!("{v:.10}");
    let court = arrondi.trim_end_matches('0').trim_end_matches('.');
    let court = if court == "-0" || court.is_empty() { "0" } else { court };
    court.replace('.', ",")
}

struct Calcul {
    lettres: Vec<char>,
    i: usize,
    operations: usize,
    niveau: usize,
}

impl Calcul {
    fn suivant(&self) -> Option<char> {
        self.lettres.get(self.i).copied()
    }

    fn prendre(&mut self, voulus: &[char]) -> Option<char> {
        let c = self.suivant().filter(|c| voulus.contains(c))?;
        self.i += 1;
        Some(c)
    }

    fn somme(&mut self) -> Option<f64> {
        let mut v = self.produit()?;
        while let Some(op) = self.prendre(&['+', '-', '−']) {
            self.operations += 1;
            let b = self.produit()?;
            v = if op == '+' { v + b } else { v - b };
        }
        Some(v)
    }

    fn produit(&mut self) -> Option<f64> {
        let mut v = self.signe()?;
        while let Some(op) = self.prendre(&['*', '×', 'x', '/', '÷', ':']) {
            self.operations += 1;
            let b = self.signe()?;
            v = if matches!(op, '*' | '×' | 'x') { v * b } else { v / b };
        }
        Some(v)
    }

    fn signe(&mut self) -> Option<f64> {
        // Limite la profondeur : « ((((… » ne doit pas épuiser la pile.
        self.niveau += 1;
        if self.niveau > 60 {
            return None;
        }
        let v = match self.prendre(&['-', '−', '+']) {
            Some('+') => self.signe()?,
            Some(_) => -self.signe()?,
            None => {
                let base = self.nombre()?;
                if self.prendre(&['^']).is_some() {
                    self.operations += 1;
                    base.powf(self.signe()?)
                } else {
                    base
                }
            }
        };
        self.niveau -= 1;
        Some(v)
    }

    fn nombre(&mut self) -> Option<f64> {
        let mut v = if self.prendre(&['(']).is_some() {
            let v = self.somme()?;
            self.prendre(&[')'])?;
            v
        } else {
            let debut = self.i;
            while self.suivant().is_some_and(|c| c.is_ascii_digit() || matches!(c, ',' | '.')) {
                self.i += 1;
            }
            let t: String = self.lettres[debut..self.i].iter().collect();
            t.replace(',', ".").parse().ok()?
        };
        if self.prendre(&['%']).is_some() {
            self.operations += 1;
            v /= 100.0;
        }
        Some(v)
    }
}

/// Texte prêt pour une adresse web.
#[must_use]
pub fn pour_adresse(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    for b in texte.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            s.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(nom: &str, autres: &[&str], requete: &str) -> Option<u32> {
        Index::nouveau(nom, autres.iter().copied()).score(&normaliser(requete))
    }

    #[test]
    fn accents_et_casse_ne_comptent_pas() {
        assert_eq!(normaliser("Éditeur Œuvre ÇA"), "editeur oeuvre ca");
        assert!(score("Éditeur de texte", &[], "EDI").is_some());
        assert!(score("Paramètres", &[], "parametres") == Some(1000));
    }

    #[test]
    fn le_meilleur_nom_passe_devant() {
        let exact = score("Musique", &[], "musique");
        let debut = score("Musique en ligne", &[], "musique");
        let mot = score("Ma musique", &[], "musique");
        let cle = score("Lecteur", &["musique"], "musique");
        assert!(exact > debut && debut > mot && mot > cle && cle.is_some());
    }

    #[test]
    fn initiales_fautes_et_plusieurs_mots() {
        assert!(score("Visual Studio Code", &[], "vsc").is_some());
        assert!(score("Firefox", &[], "frfx").is_some());
        assert!(score("Mises à jour", &["sécurité Seda"], "jour seda").is_some());
        assert_eq!(score("Firefox", &["navigateur"], "xyz"), None);
        assert_eq!(score("Firefox", &[], "irx"), None);
    }

    #[test]
    fn une_habitude_departage_sans_ecraser() {
        let mut h = Habitudes::default();
        for _ in 0..500 {
            h.ajouter("a");
        }
        h.ajouter("b\nc");
        assert!(h.bonus("a") > 0 && h.bonus("a") <= 90);
        assert_eq!(h.bonus("inconnue"), 0);
        assert_eq!(Habitudes::lire_texte(&h.texte()), h);
        assert_eq!(Habitudes::lire_texte("n'importe quoi\n-3 x\n"), Habitudes::default());
    }

    #[test]
    fn calculs() {
        for (t, r) in [
            ("2+2", "4"),
            ("2 + 3 * 4", "14"),
            ("(2+3)*4", "20"),
            ("10/4", "2,5"),
            ("1,5 x 2", "3"),
            ("-3 + 1", "-2"),
            ("2^3^2", "512"),
            ("20% * 80", "16"),
            ("0.1+0.2", "0,3"),
            ("12*3=", "36"),
        ] {
            assert_eq!(calculer(t).as_deref(), Some(r), "{t}");
        }
    }

    #[test]
    fn ce_qui_n_est_pas_un_calcul() {
        for t in ["", "12", "firefox", "2+", "(2+3", "1/0", "3 pommes", "2024-", "+", "1..2+1"] {
            assert_eq!(calculer(t), None, "{t}");
        }
        assert_eq!(calculer(&"(".repeat(100)), None);
        assert_eq!(calculer(&format!("1+{}1", "-".repeat(90))), None);
    }

    #[test]
    fn fichiers_du_dossier() {
        let d = tempfile::tempdir().unwrap();
        for f in ["Photos/été.jpg", "Photos/Rapport final.pdf", "rapport.odt", ".cache/rapport", "node_modules/rapport"] {
            let p = d.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "").unwrap();
        }
        std::os::unix::fs::symlink(d.path(), d.path().join("boucle")).unwrap();
        let tous = inventaire(d.path());
        assert_eq!(tous.len(), 4, "{tous:?}");
        let noms = |r: &str| -> Vec<String> {
            fichiers(&tous, &normaliser(r), 10).iter().map(|f| f.nom.clone()).collect()
        };
        assert_eq!(noms("rapport"), ["rapport.odt", "Rapport final.pdf"]);
        assert_eq!(noms("ete"), ["été.jpg"]);
        assert_eq!(noms("final"), ["Rapport final.pdf"]);
        assert!(noms("r").is_empty());
        assert_eq!(fichiers(&tous, "rapport", 1).len(), 1);
    }

    #[test]
    fn adresse_web_sans_caractere_dangereux() {
        assert_eq!(pour_adresse("été & \"x\""), "%C3%A9t%C3%A9%20%26%20%22x%22");
    }
}
