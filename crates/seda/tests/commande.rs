//! Essais de bout en bout : la vraie commande, dans un dossier jetable, avec les
//! réglages livrés dans l'image.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

struct Bureau(TempDir);

impl Bureau {
    fn neuf() -> Self {
        let b = Self(TempDir::new().unwrap());
        for d in ["config", "run", "etat"] {
            fs::create_dir(b.0.path().join(d)).unwrap();
        }
        b
    }

    fn commande(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_seda"));
        c.env_clear()
            .env("HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.0.path().join("config"))
            .env("XDG_STATE_HOME", self.0.path().join("etat"))
            .env("XDG_RUNTIME_DIR", self.0.path().join("run"))
            .env("XDG_DATA_DIRS", racine().join("rootfs/usr/local/share"));
        c
    }

    fn seda(&self, args: &[&str]) -> Output {
        self.commande().args(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) {
        let s = self.seda(args);
        assert!(s.status.success(), "{args:?} : {}", String::from_utf8_lossy(&s.stderr));
    }

    fn etat(&self) -> String {
        String::from_utf8(self.seda(&["etat"]).stdout).unwrap()
    }

    fn cle(&self, id: &str, cle: &str) -> PathBuf {
        self.0.path().join(format!("config/cosmic/com.system76.{id}/v1/{cle}"))
    }

    fn lire(&self, id: &str, cle: &str) -> String {
        fs::read_to_string(self.cle(id, cle)).unwrap()
    }
}

fn racine() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

const DEPART: &str = "mode sombre\ndisposition dock\neffets complets\ncouleur violet\ntransition cube\nalt-tab cartes\nsuper fenetres\nterminal voile\n";
const COULEURS: [&str; 8] =
    ["violet", "nuit", "ciel", "emeraude", "ambre", "rose", "corail", "graphite"];

#[test]
fn reglages_livres_reconnus() {
    assert_eq!(Bureau::neuf().etat(), DEPART);
}

#[test]
fn toutes_les_combinaisons() {
    let b = Bureau::neuf();
    for mode in ["clair", "sombre"] {
        for disposition in ["barre", "toile", "dock"] {
            for effets in ["legers", "complets"] {
                b.ok(&["mode", mode]);
                b.ok(&["disposition", disposition]);
                b.ok(&["effets", effets]);
                assert_eq!(
                    b.etat(),
                    format!("mode {mode}\ndisposition {disposition}\neffets {effets}\ncouleur violet\ntransition cube\nalt-tab cartes\nsuper fenetres\nterminal voile\n")
                );
            }
        }
    }
}

#[test]
fn barre_unique_sans_dock() {
    let b = Bureau::neuf();
    b.ok(&["disposition", "barre"]);
    assert!(!b.lire("CosmicPanel", "entries").contains("Dock"));
    assert_eq!(b.lire("CosmicPanel.Panel", "anchor").trim(), "Bottom");
    let centre = b.lire("CosmicPanel.Panel", "plugins_center");
    assert!(centre.contains("CosmicAppList"), "les applis sont dans la barre");
    b.ok(&["disposition", "dock"]);
    assert!(b.lire("CosmicPanel", "entries").contains("Dock"));
    assert_eq!(b.lire("CosmicPanel.Panel", "anchor").trim(), "Top");
}

#[test]
fn refaire_ne_change_rien() {
    let b = Bureau::neuf();
    b.ok(&["disposition", "barre"]);
    let avant = b.lire("CosmicPanel.Panel", "plugins_wings");
    b.ok(&["disposition", "barre"]);
    assert_eq!(avant, b.lire("CosmicPanel.Panel", "plugins_wings"));
}

#[test]
fn effets_gardent_la_couleur_choisie() {
    let b = Bureau::neuf();
    b.ok(&["effets", "legers"]);
    let rouge = "Some((red: 1.0, green: 0.0, blue: 0.0))";
    let builder = "CosmicTheme.Dark.Builder";
    fs::write(b.cle(builder, "accent"), rouge).unwrap();
    b.ok(&["effets", "complets"]);
    let accent = b.lire(builder, "accent").replace(char::is_whitespace, "");
    assert!(accent.contains("red:1.0") && accent.contains("green:0.0"), "{accent}");
}

#[test]
fn commandes_farfelues_refusees() {
    let b = Bureau::neuf();
    let long = "x".repeat(100_000);
    for args in [
        &["mode"][..],
        &["mode", "SOMBRE"],
        &["mode", "sombre", "clair"],
        &["mode", ""],
        &["disposition", "../../etc/passwd"],
        &["disposition", "barre; rm -rf /"],
        &["effets", "$(id)"],
        &["effets", "legers\n"],
        &["couleur", "Violet"],
        &["couleur", "../rose"],
        &["transition", "cube cube"],
        &["inconnue"],
        &["\u{202e}mode", "clair"],
        &["mode", &long],
    ] {
        let s = b.seda(args);
        assert_eq!(s.status.code(), Some(2), "{args:?}");
        assert!(s.stdout.is_empty());
    }
    assert_eq!(fs::read_dir(b.0.path().join("config")).unwrap().count(), 0, "rien n'est écrit");
    assert_eq!(b.etat(), DEPART);
}

#[test]
fn argument_illisible_sans_plantage() {
    use std::os::unix::ffi::OsStrExt;
    let b = Bureau::neuf();
    let s = b.commande().arg("mode").arg(std::ffi::OsStr::from_bytes(&[0xff, 0xfe])).output();
    assert_eq!(s.unwrap().status.code(), Some(2));
}

#[test]
fn fichiers_corrompus_repares() {
    let b = Bureau::neuf();
    b.ok(&["mode", "clair"]);
    b.ok(&["disposition", "barre"]);
    b.ok(&["effets", "legers"]);
    let dechets: [&[u8]; 4] = [b"", b"((((", &[0, 255, 254, 10], &[b'['; 20_000]];
    for d in dechets {
        for (id, cle) in [
            ("CosmicTheme.Mode", "is_dark"),
            ("CosmicPanel", "entries"),
            ("CosmicPanel.Panel", "anchor"),
            ("CosmicTheme.Dark.Builder", "frosted_windows"),
            ("CosmicTheme.Dark.Builder", "palette"),
        ] {
            fs::write(b.cle(id, cle), d).unwrap();
        }
        assert!(b.seda(&["etat"]).status.success(), "l'état reste lisible");
        b.ok(&["mode", "sombre"]);
        b.ok(&["disposition", "dock"]);
        b.ok(&["effets", "complets"]);
        assert_eq!(b.etat(), DEPART, "tout est réparé");
    }
}

#[test]
fn dossier_interdit_en_ecriture() {
    let b = Bureau::neuf();
    let config = b.0.path().join("config");
    fs::set_permissions(&config, fs::Permissions::from_mode(0o500)).unwrap();
    if fs::write(config.join("essai"), "").is_ok() {
        return; // root ignore les droits : rien à vérifier
    }
    let s = b.seda(&["mode", "clair"]);
    fs::set_permissions(&config, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(s.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&s.stderr).starts_with("Erreur"));
}

#[test]
fn changements_simultanes_jamais_melanges() {
    let b = Bureau::neuf();
    for _ in 0..5 {
        let lances: Vec<_> = (0..12)
            .map(|i| {
                let v = if i % 2 == 0 { "barre" } else { "dock" };
                b.commande().args(["disposition", v]).spawn().unwrap()
            })
            .collect();
        for mut l in lances {
            assert!(l.wait().unwrap().success());
        }
        assert!(!b.etat().contains("personnalisée"), "état mélangé : {}", b.etat());
    }
}

#[test]
fn suite_de_changements_au_hasard() {
    let b = Bureau::neuf();
    let (mut m, mut d, mut e, mut c, mut t) = ("sombre", "dock", "complets", "violet", "cube");
    let (mut a, mut z) = ("cartes", "fenetres");
    let mut graine: u32 = 0x5EDA;
    for _ in 0..120 {
        graine = graine.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let pile = graine >> 20 & 1 == 0;
        match graine >> 24 & 7 {
            0 => m = if pile { "clair" } else { "sombre" },
            1 => d = if pile { "barre" } else { "dock" },
            2 => e = if pile { "legers" } else { "complets" },
            3 | 4 => c = COULEURS[(graine >> 16 & 7) as usize],
            5 => t = ["cube", "vague", "carrousel", "glissement"][(graine >> 16 & 3) as usize],
            6 => {
                a = ["cartes", "carrousel", "grille", "liste"][(graine >> 16 & 3) as usize];
                z = if pile { "fenetres" } else { "recherche" };
            }
            _ => assert_eq!(b.seda(&["rien"]).status.code(), Some(2)),
        }
        b.ok(&["mode", m]);
        b.ok(&["disposition", d]);
        b.ok(&["effets", e]);
        b.ok(&["couleur", c]);
        b.ok(&["transition", t]);
        b.ok(&["alt-tab", a]);
        b.ok(&["super", z]);
        assert_eq!(
            b.etat(),
            format!("mode {m}\ndisposition {d}\neffets {e}\ncouleur {c}\ntransition {t}\nalt-tab {a}\nsuper {z}\nterminal voile\n")
        );
    }
}

#[test]
fn infos_sans_plantage() {
    let s = Bureau::neuf().seda(&["info"]);
    assert!(s.status.success());
    let t = String::from_utf8(s.stdout).unwrap();
    assert!(t.contains("Linux") && !t.contains('\x1b'));
}

#[test]
fn chaque_couleur_change_tout() {
    let b = Bureau::neuf();
    let mut fonds = std::collections::BTreeSet::new();
    for c in COULEURS {
        b.ok(&["couleur", c]);
        for mode in ["clair", "sombre"] {
            b.ok(&["mode", mode]);
            assert!(b.etat().contains(&format!("couleur {c}\n")), "{}", b.etat());
        }
        let icones = b.lire("CosmicTk", "icon_theme");
        let icones = icones.trim().trim_matches('"').to_string();
        assert!(racine().join("rootfs/usr/share/icons").join(&icones).join("index.theme").is_file());
        for id in ["CosmicBackground", "CosmicBackground.Dark", "CosmicBackground.Light"] {
            let texte = b.lire(id, "all");
            let image = texte.split('"').find(|t| t.starts_with("/usr/share")).unwrap();
            assert!(racine().join("rootfs").join(&image[1..]).is_file(), "{image}");
            fonds.insert(image.to_string());
        }
        assert!(b.lire("CosmicTerm", "color_schemes_dark").contains("Seda"));
    }
    assert_eq!(fonds.len(), 16, "deux fonds par couleur");
}

#[test]
fn couleur_garde_les_choix_personnels() {
    let b = Bureau::neuf();
    b.ok(&["couleur", "rose"]);
    let photo = r#"(output: "all", source: Path("/home/moi/photo.jpg"), filter_by_theme: true,
        rotation_frequency: 900, filter_method: Nearest, scaling_mode: Fit((0.0, 0.0, 0.0)),
        sampling_method: Random)"#;
    fs::write(b.cle("CosmicBackground", "all"), photo).unwrap();
    let ansi = r##"black: "#000000", red: "#000000", green: "#000000", yellow: "#000000", blue: "#000000", magenta: "#000000", cyan: "#000000", white: "#000000""##;
    let perso = format!(
        r##"{{4: (name: "Perso", foreground: "#123456", background: "#000000", cursor: "#000000",
        bright_foreground: "#000000", dim_foreground: "#000000", normal: ({ansi}), bright: ({ansi}), dim: ({ansi}))}}"##
    );
    fs::write(b.cle("CosmicTerm", "color_schemes_dark"), perso).unwrap();
    b.ok(&["effets", "legers"]);
    b.ok(&["couleur", "ciel"]);
    assert_eq!(b.lire("CosmicBackground", "all"), photo, "la photo reste");
    let termes = b.lire("CosmicTerm", "color_schemes_dark");
    assert!(termes.contains("Perso") && termes.contains("Seda"), "{termes}");
    assert!(b.etat().contains("effets legers"), "les effets restent coupés");
}

#[test]
fn materiel_sans_plantage() {
    let s = Bureau::neuf().seda(&["materiel"]);
    assert!(s.status.success() && !s.stdout.is_empty());
}

#[test]
fn toile_puis_retour() {
    let b = Bureau::neuf();
    b.ok(&["disposition", "orbe"]);
    assert_eq!(b.lire("CosmicComp", "seda_toile"), "true");
    assert_eq!(b.lire("CosmicPanel.Panel", "opacity"), "0.0");
    assert!(!b.lire("CosmicPanel", "entries").contains("Dock"));
    b.ok(&["disposition", "dock"]);
    assert_eq!(b.lire("CosmicComp", "seda_toile"), "false");
    assert_eq!(b.lire("CosmicPanel.Panel", "opacity"), "0.6");
    // Un fond réglé par la personne est gardé.
    fs::write(b.cle("CosmicPanel.Panel", "opacity"), "0.85").unwrap();
    b.ok(&["disposition", "barre"]);
    assert_eq!(b.lire("CosmicPanel.Panel", "opacity"), "0.85");
}

/// « Rétablir par défaut » dans les Réglages de COSMIC, puis notre réparation.
#[test]
fn retablir_revient_a_seda() {
    let b = Bureau::neuf();
    b.ok(&["mode", "clair"]);
    b.ok(&["disposition", "barre"]);
    b.ok(&["couleur", "corail"]);
    let theme = |id: &str, cle: &str| b.0.path().join(format!("config/cosmic/com.system76.CosmicTheme.{id}/v2/{cle}"));
    assert_eq!(fs::read_to_string(theme("Dark", "name")).unwrap(), "\"Soie noire · Corail\"");
    // Ce que COSMIC laisse derrière lui : plus de couleur, sa police, son fond.
    for (cle, valeur) in [("accent", "None"), ("bg_color", "None"), ("icon_theme", "\"Cosmic\""), ("cursor_theme", "Some(\"Autre\")")] {
        fs::write(theme("Dark.Builder", cle), valeur).unwrap();
    }
    fs::write(b.cle("CosmicBackground.Dark", "all"), "(fond de COSMIC)").unwrap();
    b.ok(&["retablir"]);
    let livre = racine().join("rootfs/usr/local/share/cosmic");
    for id in ["CosmicTheme.Dark/v2", "CosmicTheme.Dark.Builder/v2", "CosmicTheme.Light/v2", "CosmicTheme.Light.Builder/v2",
        "CosmicBackground/v1", "CosmicBackground.Dark/v1", "CosmicBackground.Light/v1", "CosmicTk/v1"] {
        let lire = |d: PathBuf| {
            let mut v: Vec<_> = fs::read_dir(d).unwrap().flatten()
                .map(|f| (f.file_name(), fs::read_to_string(f.path()).unwrap())).collect();
            v.sort();
            v
        };
        let id = format!("com.system76.{id}");
        assert_eq!(lire(b.0.path().join("config/cosmic").join(&id)), lire(livre.join(&id)), "{id}");
    }
    let etat = b.etat();
    assert!(etat.contains("mode clair") && etat.contains("disposition barre") && etat.contains("couleur violet"), "{etat}");
}

#[test]
fn retablir_sans_reglages_livres_ne_casse_rien() {
    let b = Bureau::neuf();
    b.ok(&["couleur", "rose"]);
    let s = b.commande().env("XDG_DATA_DIRS", "/nulle-part").args(["retablir"]).output().unwrap();
    assert!(!s.status.success());
    assert!(b.etat().contains("couleur rose"), "rien n'a bougé");
}

/// Le bouton de COSMIC écrit exactement ceci. On répare sans perdre la couleur choisie.
#[test]
fn reparer_seulement_quand_il_faut() {
    use cosmic_config::{Config, CosmicConfigEntry};
    use cosmic_theme::{DARK_THEME_BUILDER_ID, ThemeBuilder};
    let b = Bureau::neuf();
    let config = || {
        Config::with_custom_path(DARK_THEME_BUILDER_ID, ThemeBuilder::VERSION, b.0.path().join("config")).unwrap()
    };
    let police = |b: &Bureau| fs::read_to_string(b.0.path().join("config/cosmic/com.system76.CosmicTheme.Dark.Builder/v2/font")).unwrap();
    b.ok(&["couleur", "corail"]);

    // Retouché à la main : on n'y touche pas.
    let mut perso = ThemeBuilder::get_entry(&config()).unwrap();
    perso.corner_radii = ThemeBuilder::dark().corner_radii;
    perso.write_entry(&config()).unwrap();
    b.ok(&["reparer"]);
    assert!(ThemeBuilder::get_entry(&config()).unwrap().corner_radii == perso.corner_radii);

    // Remis à zéro par COSMIC.
    ThemeBuilder::dark().write_entry(&config()).unwrap();
    assert!(!police(&b).contains("Figtree"));
    b.ok(&["reparer"]);
    assert!(police(&b).contains("Figtree"));
    assert!(b.etat().contains("couleur violet"));

    // Remis à zéro, puis recoloré par Seda : la police et les arrondis étaient restés.
    ThemeBuilder::dark().write_entry(&config()).unwrap();
    b.ok(&["couleur", "corail"]);
    assert!(!police(&b).contains("Figtree"));
    b.ok(&["reparer"]);
    assert!(police(&b).contains("Figtree"));
    assert!(b.etat().contains("couleur corail"));
}

#[test]
fn style_du_terminal() {
    let b = Bureau::neuf();
    for (choix, forme) in [("fil", "Fil"), ("rideau", "Rideau"), ("voile", "Voile")] {
        b.ok(&["terminal", choix]);
        assert_eq!(b.lire("CosmicTerm", "seda_style").trim(), forme);
        assert!(b.etat().ends_with(&format!("terminal {choix}\n")));
    }
    assert!(!b.commande().args(["terminal", "blocs"]).output().unwrap().status.success());
    // Une valeur abîmée ne bloque rien.
    fs::write(b.cle("CosmicTerm", "seda_style"), "n'importe quoi").unwrap();
    assert!(b.etat().ends_with("terminal voile\n"));
}
