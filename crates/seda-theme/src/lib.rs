//! Générateur du thème de Seda OS.
//!
//! On passe par la bibliothèque officielle `cosmic-theme` plutôt que d'écrire
//! les fichiers à la main : le format produit est donc celui attendu par COSMIC.
//!
//! Le programme `seda-theme <dossier>` écrit `<dossier>/cosmic/com.system76.CosmicTheme.*`

use cosmic_config::{Config, ConfigSet, CosmicConfigEntry};
use cosmic_theme::{
    BlurStrength, CornerRadii, DARK_THEME_BUILDER_ID, DARK_THEME_ID, FontConfig,
    LIGHT_THEME_BUILDER_ID, LIGHT_THEME_ID,
    Theme, ThemeBuilder,
};
use palette::{Srgb, Srgba, WithAlpha};
use std::{error::Error, path::Path};

mod palettes;
pub use palettes::PALETTES;

/// Une couleur de Seda, en sombre et en clair. Les valeurs viennent de
/// `branding/couleurs.py`, qui sert aussi aux fonds d'écran et aux icônes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Palette {
    pub nom: &'static str,
    pub titre: &'static str,
    pub accent_sombre: u32,
    pub fond_sombre: u32,
    pub surface_sombre: u32,
    pub accent_clair: u32,
    pub fond_clair: u32,
    pub surface_claire: u32,
    /// Texte du terminal, normal puis discret
    pub texte: u32,
    pub discret: u32,
    /// Fond du terminal, selon le mode
    pub term_sombre: u32,
    pub term_clair: u32,
    pub dos: u32,
    pub nuit: u32,
}

impl Palette {
    /// Suffixe des fichiers de cette couleur. Le violet, d'origine, n'en a pas.
    #[must_use]
    pub fn suffixe(&self) -> String {
        if self.nom == PALETTES[0].nom { String::new() } else { format!("-{}", self.nom) }
    }

    #[must_use]
    pub fn icones(&self) -> String {
        format!("Seda{}", self.suffixe())
    }

    const fn soie(&self, sombre: bool) -> Soie {
        if sombre {
            Soie { accent: self.accent_sombre, fond: self.fond_sombre, surface: self.surface_sombre }
        } else {
            Soie { accent: self.accent_clair, fond: self.fond_clair, surface: self.surface_claire }
        }
    }
}

struct Soie {
    accent: u32,
    fond: u32,
    surface: u32,
}

/// Composantes rouge, vert et bleu, de 0 à 1.
#[must_use]
pub fn composantes(hex: u32) -> [f32; 3] {
    let c = rgb(hex);
    [c.red, c.green, c.blue]
}

/// Donne la couleur choisie à un thème, sans toucher à ses autres réglages.
pub fn teindre(base: &mut ThemeBuilder, palette: &Palette, sombre: bool) {
    let soie = palette.soie(sombre);
    base.accent = Some(rgb(soie.accent));
    base.bg_color = Some(opaque(soie.fond));
    base.primary_container_bg = Some(opaque(soie.surface));
    // Teinte aussi les gris, pour une interface d'un seul tenant.
    base.neutral_tint = Some(rgb(soie.accent));
    base.icon_theme = palette.icones();
}

fn rgb(hex: u32) -> Srgb {
    Srgb::<u8>::from(hex).into_format()
}

fn opaque(hex: u32) -> Srgba {
    rgb(hex).with_alpha(1.0)
}

fn habiller(mut base: ThemeBuilder, sombre: bool) -> ThemeBuilder {
    teindre(&mut base, &PALETTES[0], sombre);
    base.corner_radii = CornerRadii {
        radius_0: [0.0; 4],
        radius_xs: [6.0; 4],
        radius_s: [12.0; 4],
        radius_m: [18.0; 4],
        radius_l: [28.0; 4],
        radius_xl: [160.0; 4],
    };
    // Contour discret autour de la fenêtre active.
    base.active_hint = 1;
    base.gaps = (0, 10);
    base.font = FontConfig::new("Figtree");
    base.mono_font = FontConfig::new("JetBrains Mono");
    regler_effets(&mut base, true);
    base
}

/// Active ou coupe le verre dépoli. Le flou est l'effet le plus coûteux pour la
/// carte graphique : sans lui, le bureau reste fluide partout.
pub fn regler_effets(base: &mut ThemeBuilder, actifs: bool) {
    base.frosted = if actifs { BlurStrength::Medium } else { BlurStrength::ExtremelyLow };
    base.frosted_panel = actifs;
    base.frosted_applets = actifs;
    base.frosted_system_interface = actifs;
    base.frosted_windows = actifs;
    // Une fenêtre agrandie cache tout : flouter derrière ne servirait à rien.
    base.frosted_maximized_apps = false;
}

/// Nom d'un thème Seda dans les réglages de COSMIC. « Rétablir par défaut » cherche le
/// modèle installé qui porte ce nom : sans lui, il remettrait le thème de COSMIC.
#[must_use]
pub fn nom(palette: &Palette, sombre: bool) -> String {
    format!("{} · {}", if sombre { "Soie noire" } else { "Aube" }, palette.titre)
}

/// Calcule le thème complet et lui donne le nom de sa couleur Seda. Un accent choisi
/// par la personne garde le nom du violet, notre couleur d'origine.
pub fn batir(base: ThemeBuilder, sombre: bool) -> Theme {
    let accent = base.accent;
    let palette = PALETTES
        .iter()
        .find(|p| {
            let voulu = rgb(p.soie(sombre).accent);
            accent.is_some_and(|a| {
                [(a.red, voulu.red), (a.green, voulu.green), (a.blue, voulu.blue)]
                    .iter()
                    .all(|(x, y)| (x - y).abs() < 0.004)
            })
        })
        .unwrap_or(&PALETTES[0]);
    let mut theme = base.build();
    theme.name = nom(palette, sombre);
    theme
}

fn sombre() -> ThemeBuilder {
    habiller(ThemeBuilder::dark(), true)
}

fn clair() -> ThemeBuilder {
    habiller(ThemeBuilder::light(), false)
}

fn ecrire(
    dossier: &Path,
    id: &str,
    id_builder: &str,
    builder: ThemeBuilder,
    sombre: bool,
) -> Result<(), Box<dyn Error>> {
    let cfg = Config::with_custom_path(id_builder, ThemeBuilder::VERSION, dossier.to_path_buf())?;
    builder.write_entry(&cfg)?;
    let cfg = Config::with_custom_path(id, Theme::VERSION, dossier.to_path_buf())?;
    batir(builder, sombre).write_entry(&cfg)?;
    Ok(())
}

/// Un modèle par couleur et par mode. Rangés avant ceux de COSMIC, ils les remplacent
/// dans ses réglages, et « Rétablir par défaut » revient donc à Seda.
fn ecrire_modeles(dossier: &Path) -> Result<(), Box<dyn Error>> {
    for p in &PALETTES {
        for sombre in [true, false] {
            let mode = if sombre { "sombre" } else { "clair" };
            let id = format!("com.system76.CosmicThemeBundle.seda-{}-{mode}", p.nom);
            let config = |partie: &str, version| Config::with_custom_path(&format!("{id}.{partie}"), version, dossier.to_path_buf());
            let mut base = habiller(if sombre { ThemeBuilder::dark() } else { ThemeBuilder::light() }, sombre);
            teindre(&mut base, p, sombre);
            config("Builder", ThemeBuilder::VERSION)?.set("base", &base)?;
            config("Theme", Theme::VERSION)?.set("base", batir(base, sombre))?;
            config("Background", 1)?;
            let fond = format!(
                "(\n    output: \"all\",\n    source: Path(\"/usr/share/backgrounds/seda/seda-{mode}{}.jpg\"),\n    \
                 filter_by_theme: false,\n    rotation_frequency: 3600,\n    transition_duration: 500,\n    \
                 filter_method: Lanczos,\n    scaling_mode: Zoom,\n    sampling_method: Alphanumeric,\n)\n",
                p.suffixe()
            );
            std::fs::write(dossier.join(format!("cosmic/{id}.Background/v1/all")), fond)?;
        }
    }
    Ok(())
}

/// Écrit les deux thèmes, sombre et clair, dans `dossier/cosmic`.
///
/// # Errors
/// Si le dossier ne peut pas être écrit.
pub fn generer(dossier: &Path) -> Result<(), Box<dyn Error>> {
    ecrire(dossier, DARK_THEME_ID, DARK_THEME_BUILDER_ID, sombre(), true)?;
    ecrire(dossier, LIGHT_THEME_ID, LIGHT_THEME_BUILDER_ID, clair(), false)?;
    ecrire_modeles(dossier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use palette::color_difference::Wcag21RelativeContrast;

    /// WCAG AA : accent lisible sur le fond, dans les deux modes et toutes les couleurs.
    #[test]
    fn accents_lisibles() {
        for p in PALETTES {
            for sombre in [true, false] {
                let s = p.soie(sombre);
                for fond in [s.fond, s.surface] {
                    let c = rgb(s.accent).relative_contrast(rgb(fond));
                    assert!(c >= 4.5, "{} (sombre : {sombre}) : contraste {c:.2}", p.nom);
                }
            }
        }
    }

    /// Terminal : texte très lisible, texte discret encore lisible.
    #[test]
    fn terminal_lisible() {
        for p in PALETTES {
            for fond in [p.term_sombre, p.term_clair] {
                assert!(rgb(p.texte).relative_contrast(rgb(fond)) >= 10.0, "{}", p.nom);
                assert!(rgb(p.discret).relative_contrast(rgb(fond)) >= 4.5, "{}", p.nom);
                assert!(rgb(p.accent_sombre).relative_contrast(rgb(fond)) >= 7.0, "{}", p.nom);
            }
        }
    }

    /// Texte posé sur un bouton coloré, calculé par COSMIC.
    #[test]
    fn boutons_lisibles() {
        for p in PALETTES {
            for sombre in [true, false] {
                let mut b = if sombre { ThemeBuilder::dark() } else { ThemeBuilder::light() };
                teindre(&mut b, &p, sombre);
                let t = b.build();
                let c = t.accent.on.color.relative_contrast(t.accent.base.color);
                assert!(c >= 4.0, "{} (sombre : {sombre}) : {c:.2}", p.nom);
            }
        }
    }

    #[test]
    fn couleurs_toutes_differentes() {
        for (i, a) in PALETTES.iter().enumerate() {
            for b in &PALETTES[i + 1..] {
                assert!(a.nom != b.nom && a.accent_sombre != b.accent_sombre && a.accent_clair != b.accent_clair);
            }
        }
    }

    #[test]
    fn modes_corrects() {
        assert!(sombre().build().is_dark);
        assert!(!clair().build().is_dark);
    }

    #[test]
    fn relecture_identique() {
        let d = std::env::temp_dir().join(format!("seda-theme-{}", std::process::id()));
        generer(&d).expect("écriture");
        let cfg = Config::with_custom_path(DARK_THEME_ID, Theme::VERSION, d.clone()).unwrap();
        let lu = Theme::get_entry(&cfg).expect("relecture sans erreur");
        assert!(lu.accent.base == sombre().build().accent.base);
        assert_eq!(lu.name, "Soie noire · Violet");
        // Un modèle par couleur et par mode, lisible, et nommé comme le thème posé par `seda`.
        for p in &PALETTES {
            for (mode, sombre) in [("sombre", true), ("clair", false)] {
                let id = format!("com.system76.CosmicThemeBundle.seda-{}-{mode}.Theme", p.nom);
                let cfg = Config::with_custom_path(&id, Theme::VERSION, d.clone()).unwrap();
                let t: Theme = cosmic_config::ConfigGet::get(&cfg, "base").expect("modèle lisible");
                assert_eq!((t.name.as_str(), t.is_dark), (nom(p, sombre).as_str(), sombre));
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
