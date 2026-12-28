//! Commande `seda` : informations et apparence, depuis le terminal.

use seda::{Alternance, Couleur, Disposition, Effets, Erreur, Mode, ToucheSuper, Transition};
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

const AIDE: &str = "\
Usage : seda <commande>

  info                        résumé de la machine
  mode sombre|clair           couleurs du bureau
  couleur <nom>               violet, nuit, ciel, emeraude, ambre, rose, corail, graphite
  disposition dock|barre      barre fine et dock, ou barre unique en bas
  effets complets|legers      verre dépoli, ou fluidité maximale
  transition <nom>            entre deux bureaux : cube, vague, carrousel, glissement
  alt-tab <nom>               fenêtres : cartes, carrousel, grille, liste
  super fenetres|recherche    ce que fait la touche Super, seule
  materiel                    vérifie son, micro, écrans, Wi-Fi et pilotes
  etat                        réglages actuels
  version                     version de Seda
";

enum Resultat {
    Texte(String),
    Fait,
    Incompris,
}

fn executer(args: &[&str]) -> Result<Resultat, Erreur> {
    /// Applique le réglage si la valeur est connue.
    fn regler<T>(
        valeur: Option<T>,
        appliquer: impl Fn(T) -> Result<(), Erreur>,
    ) -> Result<Resultat, Erreur> {
        match valeur {
            Some(v) => appliquer(v).map(|()| Resultat::Fait),
            None => Ok(Resultat::Incompris),
        }
    }
    match args {
        ["info"] => {
            let couleurs = io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
            Ok(Resultat::Texte(seda::infos::afficher(couleurs)))
        }
        ["mode", v] => regler(Mode::lire(v), seda::choisir_mode),
        ["disposition", v] => regler(Disposition::lire(v), seda::choisir_disposition),
        ["effets", v] => regler(Effets::lire(v), seda::choisir_effets),
        ["couleur", v] => regler(Couleur::lire(v), seda::choisir_couleur),
        ["transition", v] => regler(Transition::lire(v), seda::choisir_transition),
        ["alt-tab", v] => regler(Alternance::lire(v), seda::choisir_alternance),
        ["super", v] => regler(ToucheSuper::lire(v), seda::choisir_touche_super),
        ["materiel"] => Ok(Resultat::Texte(seda::materiel::rapport())),
        ["etat"] => {
            let e = seda::etat();
            Ok(Resultat::Texte(format!(
                "mode {}\ndisposition {}\neffets {}\ncouleur {}\ntransition {}\nalt-tab {}\nsuper {}\n",
                e.mode.texte(),
                e.disposition.map_or("personnalisée", Disposition::texte),
                e.effets.map_or("inconnus", Effets::texte),
                e.couleur.map_or("personnalisée", Couleur::texte),
                e.transition.texte(),
                e.alternance.texte(),
                e.touche_super.texte(),
            )))
        }
        ["version" | "--version"] => {
            Ok(Resultat::Texte(format!("seda {}\n", env!("CARGO_PKG_VERSION"))))
        }
        [] | ["aide" | "--help" | "-h"] => Ok(Resultat::Texte(AIDE.into())),
        _ => Ok(Resultat::Incompris),
    }
}

fn main() -> ExitCode {
    // `args_os` : un argument qui n'est pas de l'UTF-8 ne fait pas planter.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match executer(&args) {
        Ok(Resultat::Fait) => ExitCode::SUCCESS,
        // Une sortie fermée (`seda info | head -1`) n'est pas une erreur.
        Ok(Resultat::Texte(t)) => {
            let _ = io::stdout().write_all(t.as_bytes());
            ExitCode::SUCCESS
        }
        Ok(Resultat::Incompris) => {
            eprint!("{AIDE}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("Erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
