//! Lanceur : une grille d'applis, et une recherche instantanée dans les applis, les
//! fichiers, les actions du système et les calculs.

use cosmic::desktop::{self, DesktopEntryData, IconSourceExt, fde};
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, icon, scrollable, text_input};
use cosmic::{Element, theme};
use seda::Mode;
use seda::recherche::{self, Fichier, Habitudes, Index};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use crate::style::{self, traces};

pub const LARGEUR: u32 = 740;
pub const HAUTEUR: u32 = 560;
const COLONNES: usize = 6;
const HAUT_LIGNE: f32 = 58.0;
const HAUT_APPLI: f32 = 120.0;

pub static CHAMP: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("seda-recherche"));
pub static LISTE: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("seda-liste"));

/// Une appli installée, prête à être cherchée.
#[derive(Debug)]
pub struct Appli {
    pub entree: DesktopEntryData,
    pub icone: icon::Handle,
    index: Index,
}

/// Actions du système proposées dans la recherche.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Commande(&'static str, &'static [&'static str]),
    Mode(Mode),
    Verrouiller,
}

struct Proposition {
    nom: &'static str,
    mots: &'static str,
    trace: &'static str,
    action: Action,
}

const fn commande(p: &'static str, a: &'static [&'static str]) -> Action {
    Action::Commande(p, a)
}

const PROPOSITIONS: &[Proposition] = &[
    Proposition { nom: "Verrouiller l'écran", mots: "lock veille cadenas", trace: traces::CADENAS, action: Action::Verrouiller },
    Proposition { nom: "Éteindre", mots: "arrêter shutdown extinction", trace: traces::ARRET, action: commande("cosmic-osd", &["shutdown"]) },
    Proposition { nom: "Redémarrer", mots: "reboot relancer", trace: traces::REDEMARRER, action: commande("cosmic-osd", &["restart"]) },
    Proposition { nom: "Fermer la session", mots: "déconnexion logout quitter", trace: traces::SORTIE, action: commande("cosmic-osd", &["log-out"]) },
    Proposition { nom: "Capture d'écran", mots: "screenshot image photo", trace: traces::CAPTURE, action: commande("cosmic-screenshot", &[]) },
    Proposition { nom: "Passer en mode sombre", mots: "thème nuit noir", trace: traces::LUNE, action: Action::Mode(Mode::Sombre) },
    Proposition { nom: "Passer en mode clair", mots: "thème jour blanc", trace: traces::SOLEIL, action: Action::Mode(Mode::Clair) },
    Proposition { nom: "Réglages Wi-Fi", mots: "réseau internet connexion", trace: traces::WIFI, action: commande("cosmic-settings", &["wireless"]) },
    Proposition { nom: "Réglages Bluetooth", mots: "casque souris appareil", trace: traces::BLUETOOTH, action: commande("cosmic-settings", &["bluetooth"]) },
    Proposition { nom: "Réglages du son", mots: "volume audio micro casque", trace: traces::SON, action: commande("cosmic-settings", &["sound"]) },
    Proposition { nom: "Réglages des écrans", mots: "résolution moniteur affichage", trace: traces::REGLAGES, action: commande("cosmic-settings", &["displays"]) },
    Proposition { nom: "Réglages du clavier", mots: "raccourcis disposition azerty", trace: traces::REGLAGES, action: commande("cosmic-settings", &["keyboard"]) },
];

/// Ce que l'on ouvre.
#[derive(Clone, Debug)]
pub enum Cible {
    Appli(Arc<Appli>),
    /// Raccourci déclaré par l'appli elle-même, comme « Nouvelle fenêtre privée ».
    DansAppli(Arc<Appli>, usize),
    Fichier(Arc<Path>),
    Action(Action),
    Web(String),
    /// Lien douteux, ouvert dans un espace jetable.
    Bulle(String),
    Copier(String),
}

struct Resultat {
    nom: String,
    genre: String,
    icone: icon::Handle,
    /// Une icône d'appli garde ses couleurs. Un dessin prend celle du texte.
    dessin: bool,
    cible: Cible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sens {
    Haut,
    Bas,
    Gauche,
    Droite,
}

#[derive(Clone, Debug)]
pub enum Message {
    Chercher(String),
    Choisir,
    Ouvrir(usize),
    Bouger(Sens),
    Applis(Arc<Vec<Arc<Appli>>>),
    Fichiers(Arc<Vec<Fichier>>),
}

#[derive(Default)]
pub struct Lanceur {
    pub requete: String,
    /// Fil du bureau « Toile » pour lequel on choisit une appli.
    pub pour_fil: Option<usize>,
    /// Déplacé au clavier dans la grille : `None` tant que rien n'est choisi.
    choix: Option<usize>,
    applis: Vec<Arc<Appli>>,
    /// Applis les plus ouvertes, en tête de grille.
    habituelles: usize,
    grille: Vec<Arc<Appli>>,
    fichiers: Arc<Vec<Fichier>>,
    inventaire: Option<Instant>,
    resultats: Vec<Resultat>,
    habitudes: Habitudes,
}

/// Langues de la session, la plus précise d'abord.
fn langues() -> Vec<String> {
    fde::get_languages_from_env()
}

/// Lit toutes les applis installées. À faire à part : une centaine de fichiers.
pub fn lire_applis() -> Vec<Arc<Appli>> {
    let langues = langues();
    let mut mots: HashMap<String, Vec<String>> = HashMap::new();
    for chemin in fde::Iter::new(fde::default_paths()) {
        let Ok(e) = fde::DesktopEntry::from_path(chemin, Some(&langues)) else { continue };
        let mut v: Vec<String> = Vec::new();
        v.extend(e.generic_name(&langues).map(|t| t.into_owned()));
        v.extend(e.comment(&langues).map(|t| t.into_owned()));
        v.extend(e.keywords(&langues).into_iter().flatten().map(|t| t.into_owned()));
        mots.entry(e.appid.to_string()).or_insert(v);
    }
    let bureau = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "COSMIC".into());
    let mut applis: Vec<Arc<Appli>> = desktop::load_applications(&langues, false, Some(&bureau))
        .filter(|e| e.exec.is_some() && !e.name.trim().is_empty())
        .map(|entree| {
            let autres = mots.get(&entree.id).map(Vec::as_slice).unwrap_or_default();
            // L'identifiant aide aussi : « nautilus » trouve « Fichiers ».
            let index = Index::nouveau(&entree.name, autres.iter().map(String::as_str).chain([entree.id.as_str()]));
            let icone = entree.icon.as_cosmic_icon();
            Arc::new(Appli { icone, index, entree })
        })
        .collect();
    applis.sort_by_cached_key(|a| recherche::normaliser(&a.entree.name));
    applis.dedup_by(|a, b| a.entree.id == b.entree.id);
    applis
}

impl Lanceur {
    pub fn nouveau() -> Self {
        Self { habitudes: Habitudes::charger(), ..Self::default() }
    }

    /// Remet le lanceur à neuf à chaque ouverture.
    pub fn ouvrir(&mut self) {
        self.requete.clear();
        self.pour_fil = None;
        self.resultats.clear();
        self.choix = None;
        self.ranger();
    }

    pub fn applis(&self) -> &[Arc<Appli>] {
        &self.applis
    }

    /// Les fichiers changent moins vite que l'on n'ouvre le lanceur.
    pub fn inventaire_perime(&self) -> bool {
        self.inventaire.is_none_or(|i| i.elapsed() > Duration::from_secs(90))
    }

    /// Range la grille : une ligne d'habituées, puis tout par ordre alphabétique.
    fn ranger(&mut self) {
        let mut v: Vec<&Arc<Appli>> = self.applis.iter().filter(|a| self.habitudes.bonus(&a.entree.id) > 0).collect();
        v.sort_by_key(|a| std::cmp::Reverse(self.habitudes.bonus(&a.entree.id)));
        v.truncate(COLONNES);
        // Une ligne à moitié vide ferait brouillon.
        if v.len() < COLONNES || self.applis.len() < 2 * COLONNES {
            v.clear();
        }
        self.habituelles = v.len();
        self.grille = v.into_iter().chain(self.applis.iter()).cloned().collect();
    }

    fn chercher(&mut self) {
        self.resultats.clear();
        let requete = recherche::normaliser(self.requete.trim());
        if requete.is_empty() {
            self.choix = None;
            return;
        }
        self.choix = Some(0);
        if let Some(v) = recherche::calculer(&self.requete) {
            self.resultats.push(Resultat {
                nom: format!("= {v}"),
                genre: "Copier le résultat".into(),
                icone: style::dessin(traces::CALCUL),
                dessin: true,
                cible: Cible::Copier(v),
            });
        }
        let mut applis: Vec<(u32, &Arc<Appli>)> = self
            .applis
            .iter()
            .filter_map(|a| Some((a.index.score(&requete)? + self.habitudes.bonus(&a.entree.id), a)))
            .collect();
        applis.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        self.resultats.extend(applis.iter().take(6).map(|(_, a)| Resultat {
            nom: a.entree.name.clone(),
            genre: "Application".into(),
            icone: a.icone.clone(),
            dessin: false,
            cible: Cible::Appli(Arc::clone(a)),
        }));
        let mut actions: Vec<(u32, &Proposition)> = PROPOSITIONS
            .iter()
            .filter_map(|p| Some((Index::nouveau(p.nom, [p.mots]).score(&requete).filter(|s| *s >= 250)?, p)))
            .collect();
        actions.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        self.resultats.extend(actions.iter().take(3).map(|(_, p)| Resultat {
            nom: p.nom.into(),
            genre: "Action".into(),
            icone: style::dessin(p.trace),
            dessin: true,
            cible: Cible::Action(p.action),
        }));
        let maison = std::env::home_dir().unwrap_or_default();
        self.resultats.extend(recherche::fichiers(&self.fichiers, &requete, 6).into_iter().map(|f| {
            let parent = f.chemin.parent().unwrap_or(&f.chemin);
            let genre = match parent.strip_prefix(&maison) {
                Ok(p) if p.as_os_str().is_empty() => "Dossier personnel".into(),
                Ok(p) => p.to_string_lossy().into_owned(),
                Err(_) => parent.to_string_lossy().into_owned(),
            };
            Resultat {
                nom: f.nom.clone(),
                genre,
                icone: style::dessin(if f.dossier { traces::DOSSIER } else { traces::DOCUMENT }),
                dessin: true,
                cible: Cible::Fichier(f.chemin.as_path().into()),
            }
        }));
        let tape = self.requete.trim();
        if let Some(lien) = seda_bulle::demande::lien(tape) {
            let vers = lien.split_once("://").map_or(lien.as_str(), |(_, l)| l).to_string();
            self.resultats.push(Resultat {
                nom: format!("Ouvrir {vers}"),
                genre: "Web".into(),
                icone: style::dessin(traces::WEB),
                dessin: true,
                cible: Cible::Web(lien.clone()),
            });
            self.resultats.push(Resultat {
                nom: format!("Ouvrir {vers} dans une bulle"),
                genre: "Sans risque".into(),
                icone: style::dessin(traces::BULLE),
                dessin: true,
                cible: Cible::Bulle(lien),
            });
        }
        self.resultats.push(Resultat {
            nom: format!("Rechercher « {tape} » sur le web"),
            genre: "Web".into(),
            icone: style::dessin(traces::WEB),
            dessin: true,
            cible: Cible::Web(format!("https://duckduckgo.com/?q={}", recherche::pour_adresse(tape))),
        });
    }

    fn nombre(&self) -> usize {
        if self.requete.trim().is_empty() { self.grille.len() } else { self.resultats.len() }
    }

    /// Case suivante. Les habituées remplissent toujours une ligne entière, donc la
    /// grille reste alignée.
    fn bouger(&mut self, sens: Sens) {
        let n = self.nombre();
        if n == 0 {
            return;
        }
        let en_grille = self.requete.trim().is_empty();
        let pas = if en_grille { COLONNES } else { 1 };
        let Some(i) = self.choix else {
            self.choix = Some(0);
            return;
        };
        let i = i.min(n - 1);
        self.choix = Some(match sens {
            Sens::Bas if i + pas < n => i + pas,
            Sens::Haut if i >= pas => i - pas,
            Sens::Droite if en_grille && i + 1 < n => i + 1,
            Sens::Gauche if en_grille && i > 0 => i - 1,
            // En bout de liste, on reste sur place.
            _ => i,
        });
    }

    /// Position de défilement qui montre l'élément choisi.
    pub fn defilement(&self) -> Option<f32> {
        let i = self.choix?;
        #[allow(clippy::cast_precision_loss)]
        let (y, h) = if self.requete.trim().is_empty() {
            ((i / COLONNES) as f32 * HAUT_APPLI, HAUT_APPLI)
        } else {
            (i as f32 * (HAUT_LIGNE + 4.0), HAUT_LIGNE)
        };
        #[allow(clippy::cast_precision_loss)]
        let visible = HAUTEUR as f32 - 100.0;
        Some((y - (visible - h) / 2.0).max(0.0))
    }

    /// Applique un message. Renvoie ce qu'il faut ouvrir, s'il y a lieu.
    pub fn recevoir(&mut self, message: Message) -> Option<Cible> {
        match message {
            Message::Chercher(t) => {
                self.requete = t.chars().filter(|c| !c.is_control()).take(120).collect();
                self.chercher();
                None
            }
            Message::Bouger(s) => {
                self.bouger(s);
                None
            }
            Message::Applis(v) => {
                self.applis = v.to_vec();
                self.ranger();
                self.chercher_encore();
                None
            }
            Message::Fichiers(f) => {
                self.fichiers = f;
                self.inventaire = Some(Instant::now());
                self.chercher_encore();
                None
            }
            Message::Choisir => self.cible(self.choix?),
            Message::Ouvrir(i) => self.cible(i),
        }
    }

    /// Des données arrivent pendant que l'on tape : la sélection ne doit pas sauter.
    fn chercher_encore(&mut self) {
        let choix = self.choix;
        self.chercher();
        if choix.is_some_and(|c| c < self.nombre()) {
            self.choix = choix;
        }
    }

    fn cible(&mut self, i: usize) -> Option<Cible> {
        let cible = if self.requete.trim().is_empty() {
            Cible::Appli(Arc::clone(self.grille.get(i)?))
        } else {
            self.resultats.get(i)?.cible.clone()
        };
        if let Cible::Appli(a) = &cible
            && self.pour_fil.is_none()
        {
            self.habitudes.ajouter(&a.entree.id);
            if let Err(e) = self.habitudes.enregistrer() {
                eprintln!("seda-volets : habitudes : {e}");
            }
        }
        Some(cible)
    }

    fn case<'a>(&self, i: usize, a: &'a Appli) -> Element<'a, Message> {
        let nom = widget::text::body(a.entree.name.as_str())
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .wrapping(Wrapping::WordOrGlyph)
            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2)));
        let contenu = widget::column::with_capacity(2)
            .push(widget::icon(a.icone.clone()).size(56))
            .push(nom)
            .spacing(8)
            .align_x(Alignment::Center)
            .width(Length::Fill);
        widget::button::custom(contenu)
            .class(style::ligne(self.choix == Some(i), 20.0))
            .padding([10, 6])
            .width(Length::FillPortion(1))
            .height(Length::Fixed(HAUT_APPLI))
            .on_press(Message::Ouvrir(i))
            .into()
    }

    fn grille(&self) -> Element<'_, Message> {
        let mut lignes = widget::column::with_capacity(self.grille.len() / COLONNES + 2);
        for (n, ligne) in self.grille.chunks(COLONNES).enumerate() {
            let mut rangee = widget::row::with_capacity(COLONNES);
            for (j, a) in ligne.iter().enumerate() {
                rangee = rangee.push(self.case(n * COLONNES + j, a));
            }
            for _ in ligne.len()..COLONNES {
                rangee = rangee.push(widget::space::horizontal().width(Length::FillPortion(1)));
            }
            lignes = lignes.push(rangee);
            if n == 0 && self.habituelles > 0 {
                lignes = lignes.push(widget::divider::horizontal::light());
            }
        }
        lignes.into()
    }

    fn liste(&self) -> Element<'_, Message> {
        let mut lignes = widget::column::with_capacity(self.resultats.len()).spacing(4);
        for (i, r) in self.resultats.iter().enumerate() {
            let image: Element<'_, Message> = if r.dessin {
                widget::container(widget::icon(r.icone.clone()).size(20))
                    .center(Length::Fixed(38.0))
                    .class(theme::Container::custom(|t| widget::container::Style {
                        background: Some(style::accent(t).scale_alpha(0.22).into()),
                        border: cosmic::iced::Border { radius: 12.0.into(), ..Default::default() },
                        ..Default::default()
                    }))
                    .into()
            } else {
                widget::icon(r.icone.clone()).size(38).into()
            };
            let court = || Ellipsize::End(EllipsizeHeightLimit::Lines(1));
            let contenu = widget::row::with_capacity(3)
                .push(image)
                .push(
                    widget::text(r.nom.as_str())
                        .size(16)
                        .font(cosmic::font::semibold())
                        .width(Length::Fill)
                        .wrapping(Wrapping::None)
                        .ellipsize(court()),
                )
                .push(
                    widget::container(
                        widget::text::body(r.genre.as_str())
                            .class(style::DOUX)
                            .wrapping(Wrapping::None)
                            .ellipsize(court()),
                    )
                    .max_width(240),
                )
                .spacing(16)
                .align_y(Alignment::Center)
                .height(Length::Fill);
            lignes = lignes.push(
                widget::button::custom(contenu)
                    .class(style::ligne(self.choix == Some(i), 18.0))
                    .padding([0, 14])
                    .width(Length::Fill)
                    .height(Length::Fixed(HAUT_LIGNE))
                    .on_press(Message::Ouvrir(i)),
            );
        }
        lignes.into()
    }

    pub fn vue(&self) -> Element<'_, Message> {
        let invite = if self.pour_fil.is_some() {
            "Choisis l'appli à poser sur ce fil…"
        } else {
            "Rechercher une appli, un fichier, un calcul…"
        };
        let champ = text_input(invite, self.requete.as_str())
            .id(CHAMP.clone())
            .on_input(Message::Chercher)
            .on_submit(|_| Message::Choisir)
            .style(theme::TextInput::Inline)
            .size(22)
            .width(Length::Fill);
        let haut = widget::row::with_capacity(2)
            .push(widget::icon(style::dessin(traces::LOUPE)).size(24).class(theme::Svg::Custom(
                std::rc::Rc::new(|t| cosmic::iced::widget::svg::Style { color: Some(style::accent(t)) }),
            )))
            .push(champ)
            .spacing(14)
            .align_y(Alignment::Center)
            .height(Length::Fixed(72.0))
            .padding([0, 26]);
        let contenu = if self.requete.trim().is_empty() { self.grille() } else { self.liste() };
        let corps = scrollable(widget::container(contenu).padding([0, 14, 14, 14]))
            .id(LISTE.clone())
            .height(Length::Fill);
        widget::container(widget::column::with_capacity(2).push(haut).push(corps))
            .class(style::fond())
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn appli(nom: &str) -> Arc<Appli> {
        Arc::new(Appli {
            entree: DesktopEntryData {
                id: nom.to_lowercase(),
                name: nom.into(),
                wm_class: None,
                exec: Some("vrai".into()),
                icon: fde::IconSource::Name("x".into()),
                path: None,
                categories: Vec::new(),
                desktop_actions: Vec::new(),
                mime_types: Vec::new(),
                prefers_dgpu: false,
                working_directory: None,
                terminal: false,
            },
            icone: style::dessin(traces::LOUPE),
            index: Index::nouveau(nom, []),
        })
    }

    fn plein(n: usize) -> Lanceur {
        let mut l = Lanceur { applis: (0..n).map(|i| appli(&format!("Appli{i:02}"))).collect(), ..Default::default() };
        l.ouvrir();
        l
    }

    #[test]
    fn deplacement_dans_la_grille() {
        let mut l = plein(14);
        l.bouger(Sens::Droite);
        assert_eq!(l.choix, Some(0));
        for (sens, attendu) in [
            (Sens::Gauche, 0),
            (Sens::Haut, 0),
            (Sens::Droite, 1),
            (Sens::Bas, 7),
            (Sens::Bas, 13),
            (Sens::Bas, 13),
            (Sens::Droite, 13),
            (Sens::Haut, 7),
        ] {
            l.bouger(sens);
            assert_eq!(l.choix, Some(attendu), "{sens:?}");
        }
        plein(0).bouger(Sens::Bas);
    }

    #[test]
    fn la_recherche_finit_toujours_par_le_web() {
        let mut l = plein(3);
        l.recevoir(Message::Chercher("zzz&?".into()));
        assert_eq!(l.resultats.len(), 1);
        assert_eq!(l.choix, Some(0));
        assert!(matches!(&l.resultats[0].cible, Cible::Web(a) if a.ends_with("?q=zzz%26%3F")));
        assert!(l.recevoir(Message::Ouvrir(99)).is_none());
        l.recevoir(Message::Chercher("   ".into()));
        assert!(l.resultats.is_empty());
        assert_eq!(l.choix, None);
    }

    #[test]
    fn calcul_actions_et_texte_nettoye() {
        let mut l = plein(3);
        l.recevoir(Message::Chercher("12*3".into()));
        assert!(matches!(&l.resultats[0].cible, Cible::Copier(v) if v == "36"));
        l.recevoir(Message::Chercher("eteindre".into()));
        assert_eq!(l.resultats[0].nom, "Éteindre");
        l.recevoir(Message::Chercher(format!("a\n{}", "b".repeat(500))));
        assert!(l.requete.len() <= 120 && !l.requete.contains('\n'));
    }

    #[test]
    fn la_selection_ne_saute_pas_quand_les_fichiers_arrivent() {
        let mut l = plein(9);
        l.recevoir(Message::Chercher("appli".into()));
        l.bouger(Sens::Bas);
        l.bouger(Sens::Bas);
        l.recevoir(Message::Fichiers(Arc::default()));
        assert_eq!(l.choix, Some(2));
        assert!(!l.inventaire_perime());
    }
}
