//! Réglages d'apparence de Seda OS, partagés par la commande `seda` et la
//! fenêtre « Apparence Seda ».
//!
//! Tout passe par `cosmic-config` : écriture atomique dans le dossier de la
//! personne, et prise en compte immédiate par le bureau, sans se reconnecter.
//! Rien n'est écrit ailleurs, et aucun programme externe n'est lancé.

use cosmic_config::{Config, ConfigGet, ConfigSet, CosmicConfigEntry};
use cosmic_theme::{
    DARK_THEME_BUILDER_ID, DARK_THEME_ID, LIGHT_THEME_BUILDER_ID, LIGHT_THEME_ID, Theme, ThemeBuilder, ThemeMode,
};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::PathBuf;
use std::{env, fmt, io};

use seda_theme::PALETTES;
pub use seda_theme::Palette;

mod terminal;

pub mod commande;
pub mod controle;
pub mod empreinte;
pub mod infos;
pub mod labo;
pub mod maj;
pub mod materiel;
pub mod navigateurs;
pub mod oled;
pub mod recherche;
pub mod sauvegarde;
pub mod securite;
pub mod sites;
pub mod toile;

const PANNEAUX: &str = "com.system76.CosmicPanel";
const BARRE: &str = "com.system76.CosmicPanel.Panel";
const COMPOSITEUR: &str = "com.system76.CosmicComp";
const BOITE_A_OUTILS: &str = "com.system76.CosmicTk";
const VERSION: u64 = 1;
const FONDS: &str = "/usr/share/backgrounds/seda/";
/// Lue par notre compositeur : la roue s'ouvre quand on garde Super appuyée.
const CLE_TOILE: &str = "seda_toile";
/// Fond de la barre tel qu'il est livré.
const OPACITE_BARRE: f32 = 0.6;


#[derive(Debug)]
pub enum Erreur {
    Config(cosmic_config::Error),
    Verrou(io::Error),
    /// Les réglages livrés avec Seda sont introuvables.
    Absent(&'static str),
    /// Le service concerné a refusé, ou ne répond pas.
    Refus,
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(e) => write!(f, "réglage impossible à enregistrer : {e}"),
            Self::Verrou(e) => write!(f, "un autre réglage est peut-être en cours : {e}"),
            Self::Absent(id) => write!(f, "réglages d'origine introuvables : {id}"),
            Self::Refus => f.write_str("le système n'a pas répondu, réessaie"),
        }
    }
}

impl std::error::Error for Erreur {}

impl From<cosmic_config::Error> for Erreur {
    fn from(e: cosmic_config::Error) -> Self {
        Self::Config(e)
    }
}

/// Déclare un choix parmi quelques valeurs et sa forme écrite.
macro_rules! choix {
    ($(#[$doc:meta])* $nom:ident { $($var:ident = $texte:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $nom { $($var),+ }

        impl $nom {
            pub const TOUS: &[Self] = &[$(Self::$var),+];

            #[must_use]
            pub const fn texte(self) -> &'static str {
                match self { $(Self::$var => $texte),+ }
            }

            /// Lecture stricte : tout autre texte est refusé.
            #[must_use]
            pub fn lire(texte: &str) -> Option<Self> {
                Self::TOUS.iter().copied().find(|v| v.texte() == texte)
            }
        }
    };
}

choix!(
    /// Couleurs du bureau.
    Mode { Sombre = "sombre", Clair = "clair" }
);
choix!(
    /// Place de la barre et des applis.
    Disposition { Dock = "dock", Barre = "barre", Toile = "toile" }
);
choix!(
    /// Verre dépoli, ou fluidité maximale.
    Effets { Complets = "complets", Legers = "legers" }
);

choix!(
    /// Animation jouée quand on change de bureau.
    Transition { Cube = "cube", Vague = "vague", Carrousel = "carrousel", Glissement = "glissement" }
);

choix!(
    /// Ce que montre Alt+Tab.
    Alternance { Cartes = "cartes", Carrousel = "carrousel", Grille = "grille", Liste = "liste" }
);
choix!(
    /// Allure du terminal.
    StyleTerminal { Voile = "voile", Fil = "fil", Rideau = "rideau" }
);
choix!(
    /// Ce que fait la touche Super, seule.
    ToucheSuper { Fenetres = "fenetres", Recherche = "recherche" }
);

/// Formes attendues par le compositeur de Seda.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum AlternanceFenetres {
    Cartes,
    Carrousel,
    Grille,
    Liste,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum ActionSuper {
    Fenetres,
    Recherche,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum TransitionBureaux {
    Glissement,
    Cube,
    Vague,
    Carrousel,
}

/// Couleur de tout le bureau, choisie parmi celles de Seda.
#[derive(Clone, Copy, Debug)]
pub struct Couleur(&'static Palette);

impl PartialEq for Couleur {
    fn eq(&self, autre: &Self) -> bool {
        self.0.nom == autre.0.nom
    }
}
impl Eq for Couleur {}

impl Couleur {
    pub fn toutes() -> impl Iterator<Item = Self> {
        PALETTES.iter().map(Self)
    }

    /// Lecture stricte : tout autre texte est refusé.
    #[must_use]
    pub fn lire(texte: &str) -> Option<Self> {
        Self::toutes().find(|c| c.0.nom == texte)
    }

    #[must_use]
    pub const fn texte(self) -> &'static str {
        self.0.nom
    }

    #[must_use]
    pub const fn palette(self) -> &'static Palette {
        self.0
    }
}

/// État actuel. `None` : réglage personnalisé autrement, ou illisible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Etat {
    pub mode: Mode,
    pub disposition: Option<Disposition>,
    pub effets: Option<Effets>,
    pub couleur: Option<Couleur>,
    pub transition: Transition,
    pub alternance: Alternance,
    pub touche_super: ToucheSuper,
    pub terminal: StyleTerminal,
}

// Formes attendues par cosmic-panel, réduites à ce dont Seda se sert.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Ancre {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Serialize)]
enum Taille {
    XS,
    M,
}

fn applets(noms: &[&str]) -> Vec<String> {
    noms.iter().map(|n| if n.contains('.') { (*n).into() } else { format!("com.system76.{n}") }).collect()
}

const BOUTON_LANCEUR: &str = "org.seda.BoutonLanceur";
const BOUTON_CONTROLE: &str = "org.seda.BoutonControle";
const ANCIEN_BOUTON: &str = "com.system76.CosmicPanelAppButton";

const ETAT_SYSTEME: &[&str] = &[
    "CosmicAppletInputSources",
    "CosmicAppletA11y",
    "CosmicAppletStatusArea",
    "CosmicAppletAudio",
    "CosmicAppletNetwork",
    "CosmicAppletBattery",
    BOUTON_CONTROLE,
    "CosmicAppletNotifications",
    "CosmicAppletPower",
];

/// Empêche deux réglages simultanés de se mélanger. Libéré à la fin du bloc.
fn verrou() -> Result<File, Erreur> {
    let dossier = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute() && d.is_dir())
        .or_else(|| env::home_dir().map(|h| h.join(".cache")))
        .ok_or_else(|| Erreur::Verrou(io::ErrorKind::NotFound.into()))?;
    fs::create_dir_all(&dossier).map_err(Erreur::Verrou)?;
    let fichier = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dossier.join("seda-apparence.lock"))
        .map_err(Erreur::Verrou)?;
    fichier.lock().map_err(Erreur::Verrou)?;
    Ok(fichier)
}

/// Lit l'état actuel. Ne modifie rien et n'échoue jamais.
#[must_use]
pub fn etat() -> Etat {
    let sombre = ThemeMode::config()
        .ok()
        .and_then(|c| c.get::<bool>("is_dark").ok())
        .unwrap_or(true);
    let disposition = (|| {
        let entrees: Vec<String> = Config::new(PANNEAUX, VERSION).ok()?.get("entries").ok()?;
        let ancre: Ancre = Config::new(BARRE, VERSION).ok()?.get("anchor").ok()?;
        let dock = entrees.iter().any(|e| e == "Dock");
        match (ancre, dock) {
            (Ancre::Top, true) => Some(Disposition::Dock),
            (Ancre::Top, false) => Some(Disposition::Toile),
            (Ancre::Bottom, false) => Some(Disposition::Barre),
            _ => None,
        }
    })();
    let theme = if sombre { ThemeBuilder::dark_config() } else { ThemeBuilder::light_config() }.ok();
    let effets = theme
        .as_ref()
        .and_then(|c| c.get::<bool>("frosted_windows").ok())
        .map(|v| if v { Effets::Complets } else { Effets::Legers });
    let couleur = theme.as_ref().and_then(|c| match ThemeBuilder::get_entry(c) {
        Ok(t) | Err((_, t)) => t.accent,
    });
    let couleur = couleur.and_then(|a| {
        Couleur::toutes().find(|c| {
            let voulu = if sombre { c.0.accent_sombre } else { c.0.accent_clair };
            let proche = |x: f32, y: f32| (x - y).abs() < 0.004;
            let [r, v, b] = seda_theme::composantes(voulu);
            proche(r, a.red) && proche(v, a.green) && proche(b, a.blue)
        })
    });
    let compositeur = Config::new(COMPOSITEUR, VERSION).ok();
    let alternance = compositeur
        .as_ref()
        .and_then(|c| c.get::<AlternanceFenetres>("seda_alternance").ok())
        .map_or(Alternance::Cartes, |a| match a {
            AlternanceFenetres::Cartes => Alternance::Cartes,
            AlternanceFenetres::Carrousel => Alternance::Carrousel,
            AlternanceFenetres::Grille => Alternance::Grille,
            AlternanceFenetres::Liste => Alternance::Liste,
        });
    let touche_super = compositeur
        .as_ref()
        .and_then(|c| c.get::<ActionSuper>("seda_super").ok())
        .map_or(ToucheSuper::Fenetres, |a| match a {
            ActionSuper::Fenetres => ToucheSuper::Fenetres,
            ActionSuper::Recherche => ToucheSuper::Recherche,
        });
    let transition = compositeur
        .and_then(|c| c.get::<TransitionBureaux>("seda_transition").ok())
        .map_or(Transition::Cube, |t| match t {
            TransitionBureaux::Cube => Transition::Cube,
            TransitionBureaux::Vague => Transition::Vague,
            TransitionBureaux::Carrousel => Transition::Carrousel,
            TransitionBureaux::Glissement => Transition::Glissement,
        });
    Etat {
        mode: if sombre { Mode::Sombre } else { Mode::Clair },
        disposition,
        effets,
        couleur,
        transition,
        alternance,
        touche_super,
        terminal: terminal::style(),
    }
}

/// Passe en sombre ou en clair. Le fond d'écran suit tout seul.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_mode(mode: Mode) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let config = ThemeMode::config()?;
    config.set("auto_switch", false)?;
    config.set("is_dark", mode == Mode::Sombre)?;
    Ok(())
}

/// Change la disposition de la barre et des applis.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_disposition(disposition: Disposition) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let barre = Config::new(BARRE, VERSION)?;
    let (ancre, taille, gauche, centre, droite) = match disposition {
        Disposition::Dock => (
            Ancre::Top,
            Taille::XS,
            applets(&[BOUTON_LANCEUR]),
            applets(&["CosmicAppletTime"]),
            applets(ETAT_SYSTEME),
        ),
        // Ni fond ni dock : la barre se fond dans le bureau, les applis sont sur la toile.
        Disposition::Toile => (
            Ancre::Top,
            Taille::XS,
            applets(&["CosmicAppletTime"]),
            applets(&[]),
            applets(ETAT_SYSTEME),
        ),
        Disposition::Barre => {
            let mut droite = applets(ETAT_SYSTEME);
            droite.extend(applets(&["CosmicAppletTime"]));
            (
                Ancre::Bottom,
                Taille::M,
                applets(&[BOUTON_LANCEUR, "CosmicAppletWorkspaces"]),
                applets(&["CosmicAppList", "CosmicAppletMinimize"]),
                droite,
            )
        }
    };
    barre.set("anchor", ancre)?;
    barre.set("size", taille)?;
    barre.set("anchor_gap", true)?;
    barre.set("margin", 8_u16)?;
    barre.set("expand_to_edges", true)?;
    barre.set("plugins_wings", Some((gauche, droite)))?;
    barre.set("plugins_center", Some(centre))?;
    if disposition == Disposition::Toile {
        barre.set("opacity", 0.0_f32)?;
    } else if barre.get::<f32>("opacity").is_ok_and(|o| o < 0.01) {
        // On quitte la toile : la barre retrouve son fond.
        barre.set("opacity", OPACITE_BARRE)?;
    }
    Config::new(COMPOSITEUR, VERSION)?.set(CLE_TOILE, disposition == Disposition::Toile)?;
    // En dernier : c'est ce qui montre ou retire le dock.
    let entrees: &[&str] = match disposition {
        Disposition::Dock => &["Panel", "Dock"],
        Disposition::Barre | Disposition::Toile => &["Panel"],
    };
    Config::new(PANNEAUX, VERSION)?.set("entries", entrees)?;
    Ok(())
}

type Ailes = Option<(Vec<String>, Vec<String>)>;

/// Appelle `quand_change` à chaque fois que le bureau « Toile » est choisi ou quitté.
/// S'arrête quand la valeur rendue est abandonnée.
///
/// # Errors
/// Si le dossier de réglages ne peut pas être surveillé.
pub fn surveiller_toile(quand_change: impl Fn(bool) + Send + Sync + 'static) -> Result<impl Send, Erreur> {
    Ok(Config::new(COMPOSITEUR, VERSION)?.watch(move |c, cles| {
        if cles.iter().any(|k| k == CLE_TOILE) {
            quand_change(c.get(CLE_TOILE).unwrap_or(false));
        }
    })?)
}

/// Vrai si le bureau « Toile » est choisi.
#[must_use]
pub fn toile_active() -> bool {
    Config::new(COMPOSITEUR, VERSION).ok().and_then(|c| c.get(CLE_TOILE).ok()).unwrap_or(false)
}

/// Met nos deux boutons à la place des anciens dans une barre déjà réglée.
fn placer_boutons(ailes: Ailes) -> Ailes {
    let (mut gauche, mut droite) = ailes?;
    for b in gauche.iter_mut().chain(droite.iter_mut()).filter(|b| *b == ANCIEN_BOUTON) {
        *b = BOUTON_LANCEUR.into();
    }
    if !gauche.iter().chain(&droite).any(|b| b == BOUTON_CONTROLE) {
        // Après la batterie, donc juste avant les notifications.
        let place = droite
            .iter()
            .position(|b| b.ends_with("CosmicAppletNotifications") || b.ends_with("CosmicAppletPower"))
            .unwrap_or(droite.len());
        droite.insert(place, BOUTON_CONTROLE.into());
    }
    Some((gauche, droite))
}

/// Une barre réglée avant la version 0.5 garde les réglages de la personne : elle
/// n'aurait jamais les nouveaux boutons. Fait une seule fois, pour respecter ensuite
/// son choix si elle les retire.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn mettre_a_niveau() -> Result<(), Erreur> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|h| h.join(".config")))
        .ok_or_else(|| Erreur::Verrou(io::ErrorKind::NotFound.into()))?;
    let temoin = config.join("seda/barre-0.5");
    if temoin.exists() {
        return Ok(());
    }
    let _verrou = verrou()?;
    let barre = Config::new(BARRE, VERSION)?;
    if let Ok(avant) = barre.get::<Ailes>("plugins_wings") {
        let apres = placer_boutons(avant.clone());
        if apres != avant {
            barre.set("plugins_wings", apres)?;
        }
    }
    if let Some(d) = temoin.parent() {
        fs::create_dir_all(d).map_err(Erreur::Verrou)?;
    }
    fs::write(temoin, "").map_err(Erreur::Verrou)
}

/// Tout ce qui fait l'allure de Seda, avec la version du dossier de réglages.
const ALLURE: [(&str, u64); 8] = [
    (DARK_THEME_BUILDER_ID, ThemeBuilder::VERSION),
    (LIGHT_THEME_BUILDER_ID, ThemeBuilder::VERSION),
    (DARK_THEME_ID, Theme::VERSION),
    (LIGHT_THEME_ID, Theme::VERSION),
    ("com.system76.CosmicBackground", VERSION),
    ("com.system76.CosmicBackground.Dark", VERSION),
    ("com.system76.CosmicBackground.Light", VERSION),
    (BOITE_A_OUTILS, VERSION),
];

/// Remet l'allure d'origine de Seda : couleurs, fonds d'écran, icônes et polices. Le mode
/// sombre ou clair, la disposition et les raccourcis ne changent pas.
///
/// # Errors
/// Si les réglages livrés manquent, ou ne peuvent pas être recopiés.
pub fn retablir() -> Result<(), Erreur> {
    let _verrou = verrou()?;
    // On lit tout avant d'écrire : un fichier manquant ne laisse pas un mélange.
    let mut copies = Vec::new();
    for (id, version) in ALLURE {
        let origine = Config::system(id, version)?;
        let origine = origine.system_path().ok_or(Erreur::Absent(id))?.to_path_buf();
        let config = Config::new(id, version)?;
        let cible = config.user_path().ok_or(Erreur::Absent(id))?.to_path_buf();
        let mut cles = Vec::new();
        for f in fs::read_dir(&origine).map_err(Erreur::Verrou)?.flatten() {
            if f.path().is_file() {
                cles.push((f.file_name(), fs::read(f.path()).map_err(Erreur::Verrou)?));
            }
        }
        if cles.is_empty() {
            return Err(Erreur::Absent(id));
        }
        copies.push((cible, cles));
    }
    for (cible, cles) in copies {
        // Une clé que Seda ne règle pas revient à la valeur de COSMIC.
        for f in fs::read_dir(&cible).map_err(Erreur::Verrou)?.flatten() {
            if f.path().is_file() && !cles.iter().any(|(nom, _)| *nom == f.file_name()) {
                fs::remove_file(f.path()).map_err(Erreur::Verrou)?;
            }
        }
        for (nom, contenu) in cles {
            let provisoire = cible.join(format!(".seda-{}", std::process::id()));
            fs::write(&provisoire, contenu).map_err(Erreur::Verrou)?;
            fs::rename(&provisoire, cible.join(nom)).map_err(Erreur::Verrou)?;
        }
    }
    terminal::teindre(&seda_theme::PALETTES[0])?;
    Ok(())
}

/// Vrai si l'un des deux thèmes est celui de COSMIC, tel que le remet son bouton
/// « Rétablir par défaut ». Un thème retouché à la main n'en est pas un.
#[must_use]
pub fn theme_de_cosmic() -> bool {
    [
        (ThemeBuilder::dark_config(), ThemeBuilder::dark()),
        (ThemeBuilder::light_config(), ThemeBuilder::light()),
    ]
    .into_iter()
    .any(|(config, cosmic)| {
        config.is_ok_and(|c| {
            ThemeBuilder::get_entry(&c).is_ok_and(|t| {
                // Seda pose toujours ces deux couleurs. COSMIC n'en pose aucune.
                let sans_couleur = t.bg_color.is_none() && t.accent.is_none();
                // Une couleur de Seda choisie après coup : la police et les arrondis de
                // COSMIC sont restés, tous les deux.
                sans_couleur || (t.font == cosmic.font && t.corner_radii == cosmic.corner_radii)
            })
        })
    })
}

/// Remet Seda si un thème de COSMIC a pris sa place, en gardant la couleur choisie.
///
/// # Errors
/// Si les réglages ne peuvent pas être recopiés.
pub fn reparer() -> Result<(), Erreur> {
    if !theme_de_cosmic() {
        return Ok(());
    }
    let couleur = etat().couleur;
    retablir()?;
    couleur.map_or(Ok(()), choisir_couleur)
}

/// Appelle `quand_change` dès que l'un des deux thèmes change.
///
/// # Errors
/// Si le dossier de réglages ne peut pas être surveillé.
pub fn surveiller_theme(quand_change: impl Fn() + Clone + Send + Sync + 'static) -> Result<impl Send, Erreur> {
    let mut gardes = Vec::new();
    for c in [ThemeBuilder::dark_config()?, ThemeBuilder::light_config()?] {
        let prevenir = quand_change.clone();
        gardes.push(c.watch(move |_, _| prevenir())?);
    }
    Ok(gardes)
}

/// Active ou coupe le verre dépoli, dans les deux modes. Les couleurs que la
/// personne a changées elle-même sont gardées.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_effets(effets: Effets) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let actifs = effets == Effets::Complets;
    for (sombre, source, resultat) in [
        (true, ThemeBuilder::dark_config()?, Theme::dark_config()?),
        (false, ThemeBuilder::light_config()?, Theme::light_config()?),
    ] {
        // Une valeur illisible est remplacée par sa valeur par défaut.
        let mut theme = match ThemeBuilder::get_entry(&source) {
            Ok(t) | Err((_, t)) => t,
        };
        seda_theme::regler_effets(&mut theme, actifs);
        theme.write_entry(&source)?;
        seda_theme::batir(theme, sombre).write_entry(&resultat)?;
    }
    Ok(())
}

/// Change l'animation entre deux bureaux.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_transition(transition: Transition) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let valeur = match transition {
        Transition::Cube => TransitionBureaux::Cube,
        Transition::Vague => TransitionBureaux::Vague,
        Transition::Carrousel => TransitionBureaux::Carrousel,
        Transition::Glissement => TransitionBureaux::Glissement,
    };
    Config::new(COMPOSITEUR, VERSION)?.set("seda_transition", valeur)?;
    Ok(())
}

/// Change ce que montre Alt+Tab.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_alternance(alternance: Alternance) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let valeur = match alternance {
        Alternance::Cartes => AlternanceFenetres::Cartes,
        Alternance::Carrousel => AlternanceFenetres::Carrousel,
        Alternance::Grille => AlternanceFenetres::Grille,
        Alternance::Liste => AlternanceFenetres::Liste,
    };
    Config::new(COMPOSITEUR, VERSION)?.set("seda_alternance", valeur)?;
    Ok(())
}

/// Change l'allure du terminal. Les fenêtres ouvertes suivent aussitôt.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_terminal(style: StyleTerminal) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    terminal::choisir(style)
}

/// Change ce que fait la touche Super, seule.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_touche_super(action: ToucheSuper) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let valeur = match action {
        ToucheSuper::Fenetres => ActionSuper::Fenetres,
        ToucheSuper::Recherche => ActionSuper::Recherche,
    };
    Config::new(COMPOSITEUR, VERSION)?.set("seda_super", valeur)?;
    Ok(())
}

/// Change la couleur de tout le bureau, dans les deux modes : boutons, dossiers,
/// logo, terminal et fond d'écran.
///
/// # Errors
/// Si le réglage ne peut pas être enregistré.
pub fn choisir_couleur(couleur: Couleur) -> Result<(), Erreur> {
    let _verrou = verrou()?;
    let p = couleur.palette();
    for (sombre, source, resultat) in [
        (true, ThemeBuilder::dark_config()?, Theme::dark_config()?),
        (false, ThemeBuilder::light_config()?, Theme::light_config()?),
    ] {
        let mut theme = match ThemeBuilder::get_entry(&source) {
            Ok(t) | Err((_, t)) => t,
        };
        seda_theme::teindre(&mut theme, p, sombre);
        theme.write_entry(&source)?;
        seda_theme::batir(theme, sombre).write_entry(&resultat)?;
    }
    Config::new(BOITE_A_OUTILS, VERSION)?.set("icon_theme", p.icones())?;
    terminal::teindre(p)?;
    // Une photo choisie par la personne reste en place.
    for (id, mode) in [
        ("com.system76.CosmicBackground", "sombre"),
        ("com.system76.CosmicBackground.Dark", "sombre"),
        ("com.system76.CosmicBackground.Light", "clair"),
    ] {
        let config = Config::new(id, VERSION)?;
        if fond_de_seda(config.get::<FondLu>("all").ok().as_ref()) {
            config.set("all", Fond::seda(&format!("{FONDS}seda-{mode}{}.jpg", p.suffixe())))?;
        }
    }
    Ok(())
}

// Fond d'écran, tel que cosmic-bg l'enregistre.
/// Seule l'image compte à la lecture.
#[derive(Deserialize)]
struct FondLu {
    source: Source,
}

#[derive(Clone, Debug, Serialize)]
struct Fond {
    output: String,
    source: Source,
    filter_by_theme: bool,
    rotation_frequency: u64,
    transition_duration: u64,
    filter_method: Filtre,
    scaling_mode: Cadrage,
    sampling_method: Ordre,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
enum Source {
    Path(PathBuf),
}

#[derive(Clone, Debug, Serialize)]
enum Filtre {
    Lanczos,
}

#[derive(Clone, Debug, Serialize)]
enum Cadrage {
    Zoom,
}

#[derive(Clone, Debug, Serialize)]
enum Ordre {
    Alphanumeric,
}

impl Fond {
    fn seda(chemin: &str) -> Self {
        Self {
            output: "all".into(),
            source: Source::Path(chemin.into()),
            filter_by_theme: false,
            rotation_frequency: 3600,
            transition_duration: 500,
            filter_method: Filtre::Lanczos,
            scaling_mode: Cadrage::Zoom,
            sampling_method: Ordre::Alphanumeric,
        }
    }
}

/// Un réglage que nous ne savons pas relire vient de la personne : on n'y touche pas.
fn fond_de_seda(fond: Option<&FondLu>) -> bool {
    fond.is_some_and(|f| match &f.source {
        Source::Path(p) => p.starts_with(FONDS),
    })
}

#[cfg(test)]
mod tests_barre {
    use super::*;

    fn v(noms: &[&str]) -> Vec<String> {
        noms.iter().map(|n| (*n).to_string()).collect()
    }

    #[test]
    fn boutons_places_une_fois() {
        let avant = Some((
            v(&[ANCIEN_BOUTON]),
            v(&["com.system76.CosmicAppletBattery", "com.system76.CosmicAppletNotifications"]),
        ));
        let apres = placer_boutons(avant);
        assert_eq!(
            apres,
            Some((
                v(&[BOUTON_LANCEUR]),
                v(&["com.system76.CosmicAppletBattery", BOUTON_CONTROLE, "com.system76.CosmicAppletNotifications"]),
            ))
        );
        assert_eq!(placer_boutons(apres.clone()), apres);
    }

    #[test]
    fn barre_personnelle_ou_vide() {
        assert_eq!(placer_boutons(None), None);
        let seule = placer_boutons(Some((v(&["autre"]), v(&[])))).unwrap();
        assert_eq!(seule, (v(&["autre"]), v(&[BOUTON_CONTROLE])));
    }
}
