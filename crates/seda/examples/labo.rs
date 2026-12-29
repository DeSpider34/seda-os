//! Montre les commandes du Labo sans les lancer, pour les relire ou les essayer à la main :
//! `cargo run -p seda --example labo -- /home/moi`

use seda::labo::{CIBLES, Etape, FAMILLES, effacer, entrer, installer, internet};
use std::path::Path;

fn montrer(titre: &str, etapes: &[Etape]) {
    println!("# {titre}");
    for e in etapes {
        let mots: Vec<String> = e.arguments.iter().map(|a| format!("'{}'", a.replace('\'', "'\\''"))).collect();
        println!("podman {}  # {}", mots.join(" "), e.titre);
    }
}

fn main() {
    let maison = std::env::args().nth(1).unwrap_or_else(|| "/home/moi".into());
    montrer("Installer", &installer(Path::new(&maison)));
    for f in &FAMILLES {
        montrer(f.titre, &f.installer());
    }
    for c in &CIBLES {
        montrer(c.titre, &c.demarrer());
    }
    montrer("Sans Internet", &internet(false));
    montrer("Avec Internet", &internet(true));
    println!("# Terminal\npodman {}", entrer().join(" "));
    montrer("Effacer", &effacer());
}
