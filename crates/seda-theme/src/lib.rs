//! Générateur du thème de Seda OS.
//!
//! On passe par la bibliothèque officielle `cosmic-theme` plutôt que d'écrire
//! les fichiers à la main : le format produit est donc celui attendu par COSMIC.
//!
//! Le programme `seda-theme <dossier>` écrit `<dossier>/cosmic/com.system76.CosmicTheme.*`

use cosmic_config::{Config, CosmicConfigEntry};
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
) -> Result<(), Box<dyn Error>> {
    let cfg = Config::with_custom_path(id_builder, ThemeBuilder::VERSION, dossier.to_path_buf())?;
    builder.write_entry(&cfg)?;
    let cfg = Config::with_custom_path(id, Theme::VERSION, dossier.to_path_buf())?;
    builder.build().write_entry(&cfg)?;
    Ok(())
}

/// Écrit les deux thèmes, sombre et clair, dans `dossier/cosmic`.
///
/// # Errors
/// Si le dossier ne peut pas être écrit.
pub fn generer(dossier: &Path) -> Result<(), Box<dyn Error>> {
    ecrire(dossier, DARK_THEME_ID, DARK_THEME_BUILDER_ID, sombre())?;
    ecrire(dossier, LIGHT_THEME_ID, LIGHT_THEME_BUILDER_ID, clair())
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
        std::fs::remove_dir_all(d).unwrap();
    }
}
