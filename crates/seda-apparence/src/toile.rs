//! Réglage des huit fils du bureau « Toile » : quelle appli, fixe ou souple.

use cosmic::desktop::{self, fde};
use cosmic::iced::Alignment;
use cosmic::widget::{self, settings};
use cosmic::{Element, theme};
use seda::Erreur;
use seda::toile::{FILS, Place, Places};

const DIRECTIONS: [&str; FILS] = [
    "En haut", "En haut à droite", "À droite", "En bas à droite", "En bas", "En bas à gauche", "À gauche",
    "En haut à gauche",
];
const AUCUNE: &str = "Aucune appli";

#[derive(Clone, Debug)]
pub enum Message {
    /// Identifiant et nom de chaque appli installée.
    Applis(Vec<(String, String)>),
    Appli(usize, usize),
    Fixe(usize, bool),
}

pub struct Toile {
    places: Places,
    lettres: [char; FILS],
    ids: Vec<Option<String>>,
    noms: Vec<String>,
}

/// Lit les applis installées, à part : une centaine de fichiers.
pub fn lire_applis() -> Vec<(String, String)> {
    let langues = fde::get_languages_from_env();
    let bureau = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "COSMIC".into());
    let mut v: Vec<(String, String)> = desktop::load_applications(&langues, false, Some(&bureau))
        .filter(|e| e.exec.is_some() && !e.name.trim().is_empty())
        .map(|e| (e.id, e.name))
        .collect();
    v.sort_by_cached_key(|(_, nom)| seda::recherche::normaliser(nom));
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

impl Toile {
    pub fn nouvelle() -> Self {
        Self {
            places: seda::toile::places(),
            lettres: seda::toile::lettres(),
            ids: vec![None],
            noms: vec![AUCUNE.into()],
        }
    }

    pub fn relire(&mut self) {
        self.places = seda::toile::places();
        self.lettres = seda::toile::lettres();
    }

    pub fn recevoir(&mut self, message: Message) -> Result<(), Erreur> {
        let (fil, place) = match message {
            Message::Applis(v) => {
                self.ids = std::iter::once(None).chain(v.iter().map(|(id, _)| Some(id.clone()))).collect();
                self.noms = std::iter::once(AUCUNE.into()).chain(v.into_iter().map(|(_, nom)| nom)).collect();
                return Ok(());
            }
            Message::Appli(fil, i) => {
                let Some(appli) = self.ids.get(i).cloned() else { return Ok(()) };
                // Choisir une appli, c'est vouloir la garder là. Un fil vidé sert aux applis ouvertes.
                let souple = appli.is_none();
                (fil, Place { appli, souple })
            }
            Message::Fixe(fil, fixe) => {
                let Some(p) = self.places.get(fil) else { return Ok(()) };
                (fil, Place { appli: p.appli.clone(), souple: !fixe })
            }
        };
        self.places = seda::toile::poser(fil, place)?;
        Ok(())
    }

    /// Position dans la liste. `None` : appli qui n'est plus installée.
    fn choix(&self, appli: Option<&str>) -> Option<usize> {
        self.ids.iter().position(|id| match (id.as_deref(), appli) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (None, None) => true,
            _ => false,
        })
    }

    pub fn vue(&self) -> Element<'_, Message> {
        let mut section = settings::section().title("Tes huit applis");
        for (i, p) in self.places.iter().enumerate() {
            let liste = widget::dropdown(self.noms.as_slice(), self.choix(p.appli.as_deref()), move |n| {
                Message::Appli(i, n)
            });
            let controle = widget::row::with_capacity(3)
                .push(liste)
                .push(widget::text::body("Fixe"))
                .push(widget::toggler(!p.souple).on_toggle(move |f| Message::Fixe(i, f)))
                .spacing(12)
                .align_y(Alignment::Center);
            section = section.add(
                settings::item::builder(DIRECTIONS[i])
                    .description(format!("Super + {}", self.lettres[i]))
                    .control(controle),
            );
        }
        widget::column::with_capacity(2)
            .push(section)
            .push(
                widget::text::caption(
                    "Un fil fixe garde toujours son appli. Un fil souple la prête à une appli ouverte qui \
                     n'est pas sur la toile, et la reprend quand tu la fermes. Tu peux aussi faire un clic \
                     droit sur un fil du bureau.",
                )
                .class(theme::Text::Default),
            )
            .spacing(8)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choix_dans_la_liste() {
        let mut t = Toile::nouvelle();
        assert_eq!(t.choix(None), Some(0));
        assert_eq!(t.choix(Some("firefox")), None);
        t.recevoir(Message::Applis(vec![("firefox".into(), "Firefox".into()), ("a.B".into(), "B".into())])).unwrap();
        assert_eq!((t.noms.len(), t.ids.len()), (3, 3));
        assert_eq!(t.choix(Some("a.b")), Some(2));
        assert!(t.recevoir(Message::Appli(99, 99)).is_ok(), "hors de la liste : rien ne change");
        assert!(t.recevoir(Message::Fixe(99, true)).is_ok());
    }
}
