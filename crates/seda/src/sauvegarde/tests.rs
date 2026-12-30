use super::*;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;

#[test]
fn code_assez_long_et_facile_a_recopier() {
    let (a, b) = (nouveau_code().unwrap(), nouveau_code().unwrap());
    assert_ne!(a, b);
    assert_eq!(a.len(), GROUPES * PAR_GROUPE + GROUPES - 1);
    assert_eq!(lire_code(&a).as_deref(), Some(a.as_str()));
    let brouillon = format!("  {} ", a.to_lowercase().replace('-', " "));
    assert_eq!(lire_code(&brouillon).as_deref(), Some(a.as_str()));
    assert_eq!(lire_code(""), None);
    assert_eq!(lire_code(&a[1..]), None);
    assert_eq!(lire_code(&a.replace(|_: char| true, "0")), None);
    assert_eq!(lire_code("éééééééééééééééééééé"), None);
}

#[test]
fn le_choix_se_relit_et_un_chemin_est_refuse() {
    let c = Choix { uuid: "6A1B-22C3".into(), nom: "Mon disque".into(), dossier: "seda 2".into() };
    assert_eq!(Choix::lire(&c.texte()), Some(c));
    for t in ["", "6A1B-22C3\n", "6A1B-22C3\n../ailleurs\nx\n", "../x\nseda\nx\n", "6A1B-22C3\n.cache\nx\n"] {
        assert_eq!(Choix::lire(t), None, "{t}");
    }
}

#[test]
fn un_ordinateur_ne_prend_pas_le_dossier_d_un_autre() {
    let deja = ["seda".to_string(), "seda 2".to_string()];
    assert_eq!(dossier_libre(&[], "seda"), "seda");
    assert_eq!(dossier_libre(&deja, "seda"), "seda 3");
}

#[test]
fn avancement_lu_et_borne() {
    let a = suivre(r#"{"message_type":"status","seconds_remaining":600,"percent_done":0.5,"total_files":10,"files_done":4}"#).unwrap();
    assert_eq!(a, Avancement { part: 0.5, detail: "4 fichiers sur 10, environ 10 min".into() });
    assert!(suivre(r#"{"message_type":"summary","files_new":2}"#).is_none());
    assert!(suivre("n'importe quoi").is_none());
    assert_eq!(lire_avancement("NaN\nx"), Avancement { part: 0.0, detail: "x".into() });
    assert_eq!(lire_avancement("7").part.to_bits(), 1.0f32.to_bits());
}

#[test]
fn reponse_de_systemd() {
    let r = "Id=seda-sauvegarde.service\nActiveState=activating\nUnitFileState=static\n\nId=seda-sauvegarde.timer\nActiveState=active\nUnitFileState=enabled\n";
    assert_eq!(propriete(r, SERVICE, "ActiveState"), Some("activating"));
    assert_eq!(propriete(r, MINUTERIE, "UnitFileState"), Some("enabled"));
    assert_eq!(propriete(r, VERSIONS, "ActiveState"), None);
    assert_eq!(propriete("", SERVICE, "ActiveState"), None);
}

#[test]
fn les_disques_montes_dans_le_dossier_sont_ecartes() {
    let m = "36 35 98:0 / / rw - ext4 /dev/a rw\n37 36 0:9 / /home/moi rw - btrfs x rw\n38 37 0:50 / /home/moi/Mon\\040NAS rw - fuse x rw\n39 37 0:51 / /home/moi/a[1] rw - cifs x rw\n40 36 0:52 / /home/moindre rw - ext4 x rw\nabîmé\n";
    assert_eq!(montages_dedans(m, Path::new("/home/moi")), ["/home/moi/Mon NAS", "/home/moi/a\\[1]"]);
}

#[test]
fn messages_en_francais() {
    assert_eq!(traduire("Fatal: wrong password or no key found"), "ce code n'ouvre pas la sauvegarde");
    assert_eq!(traduire("Save(<data/1>) failed: write: no space left on device"), "le disque est plein");
    assert_eq!(traduire("Fatal: autre chose\n\n"), "autre chose");
    assert_eq!(traduire(""), "restic n'a pas répondu");
}

#[test]
fn dates_et_durees() {
    assert_eq!(en_francais("2026-12-29T22:31:27.014697352+01:00").as_deref(), Some("29/12/2026 à 22h31"));
    assert_eq!(en_francais("hier"), None);
    assert_eq!(en_francais("2026-12-29T2"), None);
    let il_y = |m: u64| il_y_a(SystemTime::now() - Duration::from_secs(m * 60 + 1));
    assert_eq!((il_y(0).as_str(), il_y(1).as_str(), il_y(200).as_str(), il_y(3000).as_str()), ("à l'instant", "il y a 1 minute", "il y a 3 heures", "il y a 2 jours"));
    assert!(plus_vieux_que(None, RECENTE));
    assert!(!plus_vieux_que(Some(SystemTime::now()), RECENTE));
    assert!(plus_vieux_que(Some(SystemTime::now() + Duration::from_secs(9999)), RECENTE));
}

#[test]
fn un_lien_piege_sur_le_disque_est_refuse() {
    let d = tempfile::tempdir().unwrap();
    assert!(racine(d.path()).is_ok());
    std::os::unix::fs::symlink("/etc", d.path().join(DOSSIER)).unwrap();
    assert!(racine(d.path()).is_err());
    assert!(existantes(d.path()).is_empty());
}

#[test]
fn la_cle_n_est_lisible_que_par_son_proprietaire() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("a/b/cle");
    ecrire(&f, "x").unwrap();
    ecrire(&f, "secret").unwrap();
    assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(relire(&f).as_deref(), Some("secret"));
    assert_eq!(fs::read_dir(f.parent().unwrap()).unwrap().count(), 1);
}

/// De bout en bout avec le vrai restic, s'il est installé.
#[test]
fn copier_modifier_retrouver() {
    if !Path::new(RESTIC).exists() {
        eprintln!("restic absent : essai sauté");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (depot, cle, maison) = (d.path().join("Sauvegarde Seda/pc"), d.path().join("cle"), d.path().join("maison"));
    fs::create_dir_all(maison.join(".cache")).unwrap();
    fs::create_dir_all(maison.join("Cours")).unwrap();
    fs::create_dir_all(depot.parent().unwrap()).unwrap();
    fs::write(maison.join(".cache/inutile"), "x").unwrap();
    fs::write(maison.join("Cours/note.txt"), "première version").unwrap();
    ecrire(&cle, &nouveau_code().unwrap()).unwrap();
    faire(restic(&depot, &cle).args(["init", "--quiet"])).unwrap();
    assert_eq!(existantes(d.path()), ["pc"]);

    assert!(!copier(&depot, &cle, &maison, |_| ()).unwrap());
    let vide = d.path().join("vide");
    fs::create_dir(&vide).unwrap();
    assert!(copier(&depot, &cle, &vide, |_| ()).is_err(), "une copie vide n'est pas une réussite");
    fs::write(maison.join("Cours/note.txt"), "abîmé").unwrap();
    // Un fichier illisible ne fait pas échouer le reste. « root », lui, lit tout.
    let ferme = maison.join("ferme");
    fs::write(&ferme, "x").unwrap();
    fs::set_permissions(&ferme, Permissions::from_mode(0o000)).unwrap();
    copier(&depot, &cle, &maison, |_| ()).unwrap();
    ranger(&depot, &cle, true).unwrap();

    let v = lire_versions(&faire(restic(&depot, &cle).args(["snapshots", "--json", "--no-lock"])).unwrap());
    assert!(!v.is_empty());
    // Deux copies dans la même heure : le rangement n'en garde qu'une, la dernière.
    let vers = d.path().join("rendu");
    let source = format!("{}:{}", v[0].id, v[0].chemin.display());
    faire(restic(&depot, &cle).args(["restore", "--quiet", &source, "--target"]).arg(&vers)).unwrap();
    assert_eq!(fs::read_to_string(vers.join("Cours/note.txt")).unwrap(), "abîmé");
    assert!(!vers.join(".cache").exists());

    // Rien ne se lit sur le disque, ni les noms ni le contenu, et un autre code n'ouvre rien.
    ecrire(&cle, &nouveau_code().unwrap()).unwrap();
    assert_eq!(faire(restic(&depot, &cle).args(["cat", "config"])).unwrap_err(), "ce code n'ouvre pas la sauvegarde");
    let mut tout = Vec::new();
    let mut a_voir = vec![depot];
    while let Some(p) = a_voir.pop() {
        for e in fs::read_dir(p).unwrap().flatten() {
            assert!(!e.file_name().to_string_lossy().contains("note"));
            if e.path().is_dir() { a_voir.push(e.path()) } else { tout.extend(fs::read(e.path()).unwrap()) }
        }
    }
    assert!(!tout.windows(5).any(|f| f == "abîm".as_bytes()));
}
