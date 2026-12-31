//! Couleurs du terminal, accordées à celle du bureau, et son style.

use crate::{Config, ConfigGet, ConfigSet, Erreur, StyleTerminal, VERSION};
use seda_theme::Palette;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const TERMINAL: &str = "com.system76.CosmicTerm";
const NOM: &str = "Seda";

/// Forme attendue par le terminal de Seda.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Forme {
    Voile,
    Fil,
    Rideau,
}

pub(crate) fn style() -> StyleTerminal {
    let lu = Config::new(TERMINAL, VERSION).ok().and_then(|c| c.get::<Forme>("seda_style").ok());
    lu.map_or(StyleTerminal::Voile, |f| match f {
        Forme::Voile => StyleTerminal::Voile,
        Forme::Fil => StyleTerminal::Fil,
        Forme::Rideau => StyleTerminal::Rideau,
    })
}

pub(crate) fn choisir(style: StyleTerminal) -> Result<(), Erreur> {
    let forme = match style {
        StyleTerminal::Voile => Forme::Voile,
        StyleTerminal::Fil => Forme::Fil,
        StyleTerminal::Rideau => Forme::Rideau,
    };
    Config::new(TERMINAL, VERSION)?.set("seda_style", forme)?;
    Ok(())
}

/// Huit couleurs « ANSI ». Rouge, vert et jaune gardent leur sens : erreur,
/// réussite et attention. Les autres suivent la couleur choisie.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Huit {
    black: String,
    red: String,
    green: String,
    yellow: String,
    blue: String,
    magenta: String,
    cyan: String,
    white: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Couleurs {
    name: String,
    foreground: String,
    background: String,
    cursor: String,
    bright_foreground: String,
    dim_foreground: String,
    normal: Huit,
    bright: Huit,
    dim: Huit,
}

fn hex(c: u32) -> String {
    format!("#{:06X}", c & 0x00FF_FFFF)
}

/// Mélange deux couleurs. `part` : place de la seconde, sur 100.
fn meler(a: u32, b: u32, part: u32) -> u32 {
    [16, 8, 0].iter().fold(0, |sortie, decalage| {
        let (x, y) = (a >> decalage & 255, b >> decalage & 255);
        sortie | ((x * (100 - part) + y * part) / 100) << decalage
    })
}

fn couleurs(p: &Palette, fond: u32) -> Couleurs {
    const BLANC: u32 = 0x00FF_FFFF;
    let voisin = meler(p.accent_sombre, 0x008F_A8FF, 45);
    let frais = meler(p.accent_sombre, 0x007F_D3E6, 60);
    let normal = [
        meler(fond, p.accent_sombre, 18), 0x00F2_778F, 0x007F_D6A8, 0x00F0_C674,
        voisin, p.accent_sombre, frais, meler(p.texte, p.discret, 18),
    ];
    let huit = |f: &dyn Fn(u32) -> u32| {
        let [black, red, green, yellow, blue, magenta, cyan, white] = normal.map(|c| hex(f(c)));
        Huit { black, red, green, yellow, blue, magenta, cyan, white }
    };
    let mut bright = huit(&|c| meler(c, BLANC, 35));
    // Le « noir vif » sert aux commentaires et aux suggestions : il doit se lire.
    bright.black = hex(p.discret);
    Couleurs {
        name: NOM.into(),
        foreground: hex(p.texte),
        background: hex(fond),
        cursor: hex(p.accent_sombre),
        bright_foreground: hex(BLANC),
        dim_foreground: hex(p.discret),
        normal: huit(&|c| c),
        bright,
        dim: huit(&|c| meler(c, fond, 35)),
    }
}

/// Met à jour le schéma « Seda » et garde ceux que la personne a ajoutés.
pub fn teindre(p: &Palette) -> Result<(), Erreur> {
    let config = Config::new(TERMINAL, VERSION)?;
    for (cle, fond) in [("color_schemes_dark", p.term_sombre), ("color_schemes_light", p.term_clair)] {
        let neuf = couleurs(p, fond);
        match config.get::<BTreeMap<u64, Couleurs>>(cle) {
            Ok(mut tous) => {
                let id = tous
                    .iter()
                    .find(|(_, c)| c.name == NOM)
                    .map_or_else(|| tous.keys().max().map_or(1, |m| m.saturating_add(1)), |(id, _)| *id);
                tous.insert(id, neuf);
                config.set(cle, tous)?;
            }
            // Schémas personnels incomplets ou illisibles : on repart du nôtre,
            // sauf si le fichier contient bien d'autres schémas.
            Err(_) if config.get::<BTreeMap<u64, serde::de::IgnoredAny>>(cle).is_ok_and(|t| t.len() > 1) => {}
            Err(_) => config.set(cle, BTreeMap::from([(1_u64, neuf)]))?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seda_theme::PALETTES;

    #[test]
    fn melange() {
        assert_eq!(meler(0, 0x00FF_FFFF, 0), 0);
        assert_eq!(meler(0, 0x00FF_FFFF, 100), 0x00FF_FFFF);
        assert_eq!(meler(0x0010_2030, 0x0010_2030, 57), 0x0010_2030);
    }

    #[test]
    fn toutes_les_couleurs_sont_valides() {
        for p in PALETTES {
            let c = couleurs(&p, p.term_sombre);
            for h in [&c.normal, &c.bright, &c.dim] {
                for t in [&h.black, &h.red, &h.green, &h.blue, &h.magenta, &h.cyan, &h.white] {
                    assert!(t.len() == 7 && u32::from_str_radix(&t[1..], 16).is_ok(), "{t}");
                }
            }
            assert_eq!(c.normal.magenta, hex(p.accent_sombre));
        }
    }
}
