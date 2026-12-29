//! À quelle appli appartient un programme ? systemd range chaque appli lancée depuis le
//! bureau dans son propre groupe : c'est lui que l'on lit, et que l'on coupe.

use std::path::{Component, Path};

/// Longueur largement suffisante pour un identifiant d'appli.
const TAILLE: usize = 128;

/// Identifiant accepté partout : jamais de barre oblique, d'espace ni de guillemet.
#[must_use]
pub fn valable(cle: &str) -> bool {
    !cle.is_empty()
        && cle.len() <= TAILLE
        && !cle.starts_with('.')
        && cle.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
}

/// Forme commune d'un identifiant. COSMIC remplace les tirets par des soulignés dans le nom
/// du groupe : on fait pareil, sinon « mon-appli » ne se retrouverait pas.
#[must_use]
pub fn cle(id: &str) -> String {
    id.replace('-', "_")
}

/// Annule l'échappement de systemd : `\x2d` redevient un tiret.
fn desechapper(texte: &str) -> Option<String> {
    let mut octets = Vec::with_capacity(texte.len());
    let mut reste = texte.as_bytes();
    while let [premier, suite @ ..] = reste {
        if *premier == b'\\' {
            let [b'x', a, b, suite @ ..] = suite else { return None };
            let chiffre = |c: &u8| char::from(*c).to_digit(16).and_then(|d| u8::try_from(d).ok());
            octets.push(chiffre(a)? * 16 + chiffre(b)?);
            reste = suite;
        } else {
            octets.push(*premier);
            reste = suite;
        }
    }
    String::from_utf8(octets).ok()
}

/// Appli d'un groupe rangé dans `app.slice`, d'après son nom.
///
/// - `app-app\x2dfirefox.slice` : lancée par le bureau
/// - `app-flatpak-com.discordapp.Discord-4242.scope` : lancée par Flatpak
#[must_use]
pub fn du_groupe(nom: &str) -> Option<String> {
    let id = if let Some(corps) = nom.strip_suffix(".slice") {
        desechapper(corps.strip_prefix("app-")?)?.strip_prefix("app-")?.to_string()
    } else {
        let corps = nom.strip_suffix(".scope")?.strip_prefix("app-")?;
        let (debut, numero) = corps.rsplit_once('-')?;
        if numero.is_empty() || !numero.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        // Devant l'identifiant, il peut y avoir le nom de ce qui l'a lancée.
        desechapper(debut.rsplit_once('-').map_or(debut, |(_, id)| id))?
    };
    let cle = cle(&id);
    valable(&cle).then_some(cle)
}

/// Dossier des groupes d'applis d'une personne.
#[must_use]
pub fn dossier(uid: u32) -> String {
    format!("user.slice/user-{uid}.slice/user@{uid}.service/app.slice")
}

/// Appli d'un programme, d'après `/proc/<pid>/cgroup`.
#[must_use]
pub fn du_programme(cgroup: &str, uid: u32) -> Option<String> {
    let chemin = cgroup.lines().find_map(|l| l.strip_prefix("0::/"))?;
    let reste = Path::new(chemin).strip_prefix(dossier(uid)).ok()?;
    match reste.components().next()? {
        Component::Normal(n) => du_groupe(n.to_str()?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groupes_de_systemd() {
        for (nom, attendu) in [
            (r"app-app\x2dfirefox.slice", Some("firefox")),
            (r"app-app\x2dcom.system76.CosmicTerm.slice", Some("com.system76.CosmicTerm")),
            (r"app-app\x2dmon_appli.slice", Some("mon_appli")),
            ("app-flatpak-com.discordapp.Discord-4242.scope", Some("com.discordapp.Discord")),
            (r"app-flatpak-io.github.mon\x2dappli-77.scope", Some("io.github.mon_appli")),
            ("app-org.seda.Bulle-812.scope", Some("org.seda.Bulle")),
            ("app-gnome-steam-5.scope", Some("steam")),
            ("pipewire.service", None),
            ("app.slice", None),
            ("app-.slice", None),
            (r"app-app\x2.slice", None),
            (r"app-app\x2d..\x2fetc.slice", None),
            (r#"app-app\x2da\x22b.slice"#, None),
            ("app-x-.scope", None),
        ] {
            assert_eq!(du_groupe(nom).as_deref(), attendu, "{nom}");
        }
    }

    #[test]
    fn programme_dans_son_appli() {
        let c = |s: &str| format!("0::/user.slice/user-1000.slice/{s}\n");
        let f = c(r"user@1000.service/app.slice/app-app\x2dfirefox.slice/app-firefox@Ab12.service");
        assert_eq!(du_programme(&f, 1000).as_deref(), Some("firefox"));
        assert_eq!(du_programme(&f, 1001), None, "une autre personne");
        assert_eq!(du_programme(&c("session-2.scope"), 1000), None);
        assert_eq!(du_programme(&c("user@1000.service/app.slice"), 1000), None);
        assert_eq!(du_programme("", 1000), None);
        assert_eq!(du_programme("0::/../../x", 1000), None);
    }

    #[test]
    fn identifiants_piegeux() {
        for mauvais in ["", ".", "..", "a/b", "a b", "a\"b", "a\nb", "é", "a;b", "a\\b"] {
            assert!(!valable(mauvais), "{mauvais:?}");
        }
        assert!(!valable(&"a".repeat(129)));
        assert!(valable("org.mozilla.firefox"));
        assert_eq!(cle("mon-appli"), "mon_appli");
    }
}
