//! Commande `seda` : informations et apparence, depuis le terminal.

use seda::{Alternance, Couleur, Disposition, Effets, Erreur, Mode, StyleTerminal, ToucheSuper, Transition};
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::process::ExitCode;

const AIDE: &str = "\
Usage : seda <commande>

  info                        résumé de la machine
  mode sombre|clair           couleurs du bureau
  couleur <nom>               violet, nuit, ciel, emeraude, ambre, rose, corail, graphite
  disposition dock|barre|orbe  barre et dock, barre unique, ou applis en cercle
  effets complets|legers      verre dépoli, ou fluidité maximale
  transition <nom>            entre deux bureaux : cube, vague, carrousel, glissement
  alt-tab <nom>               fenêtres : cartes, carrousel, grille, liste
  terminal <nom>              voile, fil, ou rideau qui descend du haut de l'écran
  oled oui|non                protège l'écran : barre assombrie au repos, Orbe qui bouge
  super fenetres|recherche    ce que fait la touche Super, seule
  bulle <lien ou fichier>     ouvre dans un espace jetable (seda bulle --aide)
  labo                        entre dans le Labo
  reseau                      applis coupées d'Internet. Couper : seda reseau couper <appli>
  sauvegarde                  état. Copier tout de suite : seda sauvegarde maintenant
  materiel                    vérifie son, micro, écrans, Wi-Fi et pilotes
  retablir                    remet les couleurs, fonds, icônes et polices d'origine de Seda
  reparer                     la même chose, seulement si un thème de COSMIC a pris la place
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
        // Le nom affiché est « l'Orbe ». Les réglages, eux, gardent celui d'origine.
        ["disposition", "orbe"] => seda::choisir_disposition(Disposition::Toile).map(|()| Resultat::Fait),
        ["disposition", v] => regler(Disposition::lire(v), seda::choisir_disposition),
        ["effets", v] => regler(Effets::lire(v), seda::choisir_effets),
        ["couleur", v] => regler(Couleur::lire(v), seda::choisir_couleur),
        ["transition", v] => regler(Transition::lire(v), seda::choisir_transition),
        ["alt-tab", v] => regler(Alternance::lire(v), seda::choisir_alternance),
        ["terminal", v] => regler(StyleTerminal::lire(v), seda::choisir_terminal),
        ["super", v] => regler(ToucheSuper::lire(v), seda::choisir_touche_super),
        ["oled", v @ ("oui" | "non")] => seda::oled::proteger(*v == "oui").map(|()| Resultat::Fait),
        ["retablir"] => seda::retablir().map(|()| Resultat::Fait),
        ["reparer"] => seda::reparer().map(|()| Resultat::Fait),
        ["materiel"] => Ok(Resultat::Texte(seda::materiel::rapport())),
        ["etat"] => {
            let e = seda::etat();
            Ok(Resultat::Texte(format!(
                "mode {}\ndisposition {}\neffets {}\ncouleur {}\ntransition {}\nalt-tab {}\nsuper {}\nterminal {}\n",
                e.mode.texte(),
                e.disposition.map_or("personnalisée", Disposition::texte),
                e.effets.map_or("inconnus", Effets::texte),
                e.couleur.map_or("personnalisée", Couleur::texte),
                e.transition.texte(),
                e.alternance.texte(),
                e.touche_super.texte(),
                e.terminal.texte(),
            )))
        }
        ["version" | "--version"] => {
            Ok(Resultat::Texte(format!("seda {}\n", env!("CARGO_PKG_VERSION"))))
        }
        [] | ["aide" | "--help" | "-h"] => Ok(Resultat::Texte(AIDE.into())),
        _ => Ok(Resultat::Incompris),
    }
}

/// Applis coupées d'Internet par Sentinelle.
fn reseau(args: &[&str]) -> Option<io::Result<String>> {
    let changer = |cle: &str, coupee| {
        seda_sentinelle::changer(&seda_sentinelle::applis::cle(cle), coupee).map(|()| String::new())
    };
    match args {
        [] => Some(seda_sentinelle::coupees().map(|v| match v.len() {
            0 => "Aucune appli coupée\n".into(),
            _ => v.iter().map(|c| format!("{c}\n")).collect(),
        })),
        ["couper", a] => Some(changer(a, true)),
        ["rendre", a] => Some(changer(a, false)),
        _ => None,
    }
}

/// Sauvegarde des fichiers. `None` : commande inconnue.
fn sauvegarde(args: &[&str]) -> Option<Result<String, String>> {
    use seda::sauvegarde as s;
    match args {
        [] => Some(Ok(match s::etat() {
            s::Etat { choix: None, .. } => "Aucun disque choisi : ouvre l'appli Sauvegarde\n".into(),
            e => format!(
                "disque {} ({})\ndernière sauvegarde {}\nautomatique {}\n{}",
                e.choix.map(|c| c.nom).unwrap_or_default(),
                if e.branche { "branché" } else { "débranché" },
                e.derniere.map_or("jamais".into(), s::il_y_a),
                if e.automatique { "oui" } else { "non" },
                e.erreur.map(|x| format!("dernier problème : {x}\n")).unwrap_or_default(),
            ),
        })),
        ["maintenant"] => Some(s::lancer().map(|()| "Sauvegarde lancée\n".into())),
        // Lancées par systemd.
        ["automatique"] => Some(s::sauvegarder(true).map(|()| String::new())),
        ["travail"] => Some(s::sauvegarder(false).map(|()| String::new())),
        ["versions"] => Some(s::versions().map(|v| v.iter().map(|v| format!("{}\n", v.quand)).collect())),
        _ => None,
    }
}

/// Laisse la place à un autre programme. Ne revient qu'en cas d'échec.
fn ceder(mut c: Command) -> ExitCode {
    let e = c.exec();
    eprintln!("Erreur : {} : {e}", c.get_program().to_string_lossy());
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    // Ces commandes prennent la main sur le terminal, ou gardent un nom de fichier exact.
    let bruts: Vec<OsString> = std::env::args_os().skip(1).collect();
    match bruts.first().and_then(|a| a.to_str()) {
        Some("bulle") => {
            let mut c = Command::new("/usr/local/bin/seda-bulle");
            c.args(&bruts[1..]);
            return ceder(c);
        }
        Some("labo") if bruts.len() == 1 => {
            if !seda::commande::faire(seda::labo::PODMAN, &["start", seda::labo::CONTENEUR]) {
                eprintln!("Le Labo n'est pas installé, ou ne démarre pas. Ouvre l'appli Labo.");
                return ExitCode::FAILURE;
            }
            let mut c = Command::new(seda::labo::PODMAN);
            c.args(seda::labo::entrer());
            return ceder(c);
        }
        // Lancé par l'icône d'un site.
        Some("site") if bruts.len() == 2 => {
            let id = bruts[1].to_string_lossy();
            if seda::sites::montrer(&id) {
                return ExitCode::SUCCESS;
            }
            return match seda::sites::ouvrir(&id) {
                Ok(c) => ceder(c),
                Err(e) => {
                    // Lancé d'une icône, personne ne lit le terminal.
                    let _ = Command::new("/usr/bin/notify-send")
                        .args(["--app-name=Sites en applis", "--icon=org.seda.Sites", "--", "Ce site ne s'ouvre pas", &e])
                        .status();
                    eprintln!("Erreur : {e}");
                    ExitCode::FAILURE
                }
            };
        }
        _ => {}
    }
    // `args_os` : un argument qui n'est pas de l'UTF-8 ne fait pas planter.
    let args: Vec<String> = bruts.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let ["reseau", suite @ ..] = args.as_slice()
        && let Some(r) = reseau(suite)
    {
        return match r {
            Ok(t) => {
                let _ = io::stdout().write_all(t.as_bytes());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Erreur : Sentinelle : {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let ["sauvegarde", suite @ ..] = args.as_slice()
        && let Some(r) = sauvegarde(suite)
    {
        return match r {
            Ok(t) => {
                let _ = io::stdout().write_all(t.as_bytes());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Erreur : {e}");
                ExitCode::FAILURE
            }
        };
    }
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
