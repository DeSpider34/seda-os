//! Volets de Seda OS : le lanceur d'applis, le centre de contrôle, l'historique du
//! presse-papiers, et le bureau « Toile » avec sa roue.
//!
//! Un seul programme reste prêt en arrière-plan, sans rien faire, pour que tout
//! s'ouvre tout de suite. `seda-volets lanceur` lui demande de s'afficher.

mod app;
mod canal;
mod controle;
mod copies;
mod fenetres;
mod lanceur;
mod presse;
mod style;
mod toile;

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Volet {
    Lanceur,
    Controle,
    Roue,
    Copies,
}

/// Ce que l'on peut demander au programme resté ouvert.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Demande {
    /// Ouvre ce volet, ou le ferme s'il est déjà là.
    Volet(Volet),
    /// La touche Super est gardée appuyée : la relâcher validera.
    RoueTenue,
    /// Lance l'appli de ce fil, sans rien afficher.
    Fil(u8),
    /// Ouvre la recherche avec cette lettre, ou l'ajoute.
    Chercher(char),
}

impl Demande {
    /// Lecture stricte : tout autre texte est refusé.
    fn lire(texte: &str) -> Option<Self> {
        let mut mots = texte.split_whitespace();
        let demande = match (mots.next()?, mots.next()) {
            ("lanceur", None) => Self::Volet(Volet::Lanceur),
            ("controle", None) => Self::Volet(Volet::Controle),
            ("roue", None) => Self::Volet(Volet::Roue),
            ("copies", None) => Self::Volet(Volet::Copies),
            ("roue-tenue", None) => Self::RoueTenue,
            ("fil", Some(n)) => Self::Fil(n.parse().ok().filter(|n| usize::from(*n) < seda::toile::FILS)?),
            ("chercher", Some(t)) => {
                let mut c = t.chars();
                let lettre = c.next().filter(|l| l.is_alphanumeric())?;
                if c.next().is_some() {
                    return None;
                }
                Self::Chercher(lettre)
            }
            _ => return None,
        };
        mots.next().is_none().then_some(demande)
    }

    fn texte(self) -> String {
        match self {
            Self::Volet(Volet::Lanceur) => "lanceur".into(),
            Self::Volet(Volet::Controle) => "controle".into(),
            Self::Volet(Volet::Roue) => "roue".into(),
            Self::Volet(Volet::Copies) => "copies".into(),
            Self::RoueTenue => "roue-tenue".into(),
            Self::Fil(n) => format!("fil {n}"),
            Self::Chercher(c) => format!("chercher {c}"),
        }
    }

    /// Programme COSMIC équivalent, si le nôtre ne répond pas.
    const fn secours(self) -> Option<&'static str> {
        match self {
            Self::Volet(Volet::Controle) => Some("cosmic-settings"),
            Self::Volet(Volet::Copies) => None,
            _ => Some("cosmic-app-library"),
        }
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.is_empty() {
        return match app::lancer() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("seda-volets : {e}");
                ExitCode::FAILURE
            }
        };
    }
    // Sans passer par le programme resté ouvert : `seda site` s'en sert avant d'ouvrir.
    if let [commande, appli] = arguments.as_slice()
        && commande == "montrer"
    {
        return if fenetres::montrer(appli) { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let Some(demande) = Demande::lire(&arguments.join(" ")) else {
        eprintln!("Utilisation : seda-volets [lanceur|controle|copies|roue|fil 0-7|montrer APPLI]");
        return ExitCode::from(2);
    };
    // Le jeton du bureau permet à l'appli ouverte de passer devant.
    let jeton = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    if canal::demander(demande, jeton.as_deref()) {
        return ExitCode::SUCCESS;
    }
    // Un raccourci clavier doit toujours ouvrir quelque chose.
    let Some(programme) = demande.secours() else {
        eprintln!("seda-volets : pas de réponse");
        return ExitCode::FAILURE;
    };
    let e = Command::new(programme).exec();
    eprintln!("seda-volets : {programme} : {e}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::{Demande, Volet};

    #[test]
    fn aller_et_retour() {
        for d in [
            Demande::Volet(Volet::Lanceur),
            Demande::Volet(Volet::Controle),
            Demande::Volet(Volet::Roue),
            Demande::Volet(Volet::Copies),
            Demande::RoueTenue,
            Demande::Fil(7),
            Demande::Chercher('é'),
        ] {
            assert_eq!(Demande::lire(&d.texte()), Some(d));
        }
        assert_eq!(Demande::lire("lanceur\n"), Some(Demande::Volet(Volet::Lanceur)));
    }

    #[test]
    fn le_reste_est_refuse() {
        for t in ["", "lanceur; rm", "fil", "fil 8", "fil -1", "fil 1 2", "chercher", "chercher ab", "chercher ;", "roue 1"] {
            assert_eq!(Demande::lire(t), None, "{t}");
        }
    }
}
