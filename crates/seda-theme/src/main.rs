//! Écrit le thème Seda dans un dossier. Voir la bibliothèque du même nom.

use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let Some(dossier) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage : seda-theme <dossier de sortie>");
        return ExitCode::from(2);
    };
    match seda_theme::generer(&dossier) {
        Ok(()) => {
            println!("Thème Seda écrit dans {}", dossier.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
