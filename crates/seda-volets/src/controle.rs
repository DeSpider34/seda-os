//! Centre de contrôle : tuiles, volume, luminosité et énergie, comme sur la maquette.

use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, slider};
use cosmic::{Element, theme};
use seda::Mode;
use seda::controle::{Etat, Profil, Reglage};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::style::{self, traces};

const LARGEUR: f32 = 372.0;
static VOLET: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("seda-controle"));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lien {
    Wifi,
    Bluetooth,
    Son,
    Securite,
    Reglages,
    Capture,
    Verrouiller,
    Eteindre,
}

impl Lien {
    /// Programme à ouvrir. `None` : traité par la bibliothèque.
    pub const fn commande(self) -> Option<(&'static str, &'static [&'static str])> {
        Some(match self {
            Self::Wifi => ("cosmic-settings", &["wireless"]),
            Self::Bluetooth => ("cosmic-settings", &["bluetooth"]),
            Self::Son => ("cosmic-settings", &["sound"]),
            Self::Reglages => ("cosmic-settings", &[]),
            Self::Securite => ("seda-apparence", &["securite"]),
            Self::Capture => ("cosmic-screenshot", &[]),
            Self::Eteindre => ("cosmic-osd", &["shutdown"]),
            Self::Verrouiller => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Lu(Etat),
    Regler(Reglage),
    /// Un réglage est terminé.
    Fait(Result<(), String>),
    Mode(Mode),
    Ouvrir(Lien),
}

/// Ce que le programme principal doit faire ensuite.
pub enum Suite {
    Rien,
    Appliquer(Reglage),
    Relire,
    Ouvrir(Lien),
}

#[derive(Default)]
pub struct Controle {
    etat: Etat,
    sombre: bool,
    erreur: Option<String>,
    /// Un seul réglage part à la fois. En glissant le doigt, seul le dernier compte.
    en_cours: bool,
    attente: Option<Reglage>,
    dernier: Option<Instant>,
}

impl Controle {
    pub fn ouvrir(&mut self) {
        self.erreur = None;
        self.sombre = seda::etat().mode == Mode::Sombre;
    }

    /// Montre tout de suite l'effet attendu, sans attendre le service.
    fn anticiper(&mut self, r: Reglage) {
        let e = &mut self.etat;
        match r {
            Reglage::Wifi(v) => {
                if let Some(w) = &mut e.wifi {
                    w.actif = v;
                    w.reseau = w.reseau.take().filter(|_| v);
                }
            }
            Reglage::Bluetooth(v) => {
                if let Some(b) = &mut e.bluetooth {
                    b.actif = v;
                    if !v {
                        b.appareils.clear();
                    }
                }
            }
            Reglage::Volume(v) => {
                if let Some(s) = &mut e.son {
                    s.volume = v;
                }
            }
            Reglage::Muet(v) => {
                if let Some(s) = &mut e.son {
                    s.muet = v;
                }
            }
            Reglage::MicroCoupe(v) => {
                if let Some(s) = &mut e.micro {
                    s.muet = v;
                }
            }
            Reglage::Luminosite(v) => e.luminosite = Some(v),
            Reglage::Profil(p) => e.profil = Some(p),
            Reglage::Silence(v) => e.silence = v,
        }
    }

    pub fn recevoir(&mut self, message: Message) -> Suite {
        match message {
            Message::Lu(e) => {
                // Une lecture partie avant le dernier geste ferait reculer la glissière.
                let recent = self.dernier.is_some_and(|d| d.elapsed() < Duration::from_millis(1200));
                if !self.en_cours && !recent {
                    self.etat = e;
                }
                Suite::Rien
            }
            Message::Regler(r) => {
                self.erreur = None;
                self.dernier = Some(Instant::now());
                self.anticiper(r);
                if self.en_cours {
                    self.attente = Some(r);
                    return Suite::Rien;
                }
                self.en_cours = true;
                Suite::Appliquer(r)
            }
            Message::Fait(r) => {
                if let Some(r) = self.attente.take() {
                    return Suite::Appliquer(r);
                }
                self.en_cours = false;
                if let Err(e) = r {
                    self.erreur = Some(e);
                    self.dernier = None;
                    return Suite::Relire;
                }
                Suite::Rien
            }
            Message::Mode(m) => {
                match seda::choisir_mode(m) {
                    Ok(()) => self.sombre = m == Mode::Sombre,
                    Err(e) => self.erreur = Some(e.to_string()),
                }
                Suite::Rien
            }
            Message::Ouvrir(l) => Suite::Ouvrir(l),
        }
    }

    fn tuile<'a>(
        trace: &str,
        nom: &'a str,
        info: String,
        actif: bool,
        message: Message,
        suite: Option<Lien>,
    ) -> Element<'a, Message> {
        let court = || Ellipsize::End(EllipsizeHeightLimit::Lines(1));
        let textes = widget::column::with_capacity(2)
            .push(widget::text::heading(nom).wrapping(Wrapping::None))
            .push(widget::text::caption(info).wrapping(Wrapping::None).ellipsize(court()))
            .width(Length::Fill);
        let contenu = widget::row::with_capacity(3)
            .push(widget::icon(style::dessin(trace)).size(20))
            .push(textes)
            .push_maybe(suite.map(|l| {
                widget::button::custom(widget::icon(style::dessin(traces::SUITE)).size(16))
                    .class(style::discret(actif))
                    .padding(4)
                    .on_press(Message::Ouvrir(l))
            }))
            .spacing(10)
            .align_y(Alignment::Center)
            .height(Length::Fill);
        widget::button::custom(contenu)
            .class(style::tuile(actif, 20.0))
            .padding([0, if suite.is_some() { 4 } else { 12 }, 0, 14])
            .width(Length::FillPortion(1))
            .height(Length::Fixed(66.0))
            .on_press(message)
            .into()
    }

    fn glissiere<'a>(
        nom: &'a str,
        valeur: f32,
        trace: &str,
        icone: Message,
        reglage: fn(f32) -> Reglage,
        lien: Option<Lien>,
    ) -> Element<'a, Message> {
        let v = valeur.clamp(0.0, 1.0);
        let titre = widget::row::with_capacity(4)
            .push(widget::text::heading(nom))
            .push(widget::space::horizontal())
            .push(widget::text::body(format!("{:.0} %", valeur * 100.0)).class(style::DOUX))
            .push_maybe(lien.map(|l| {
                widget::button::custom(widget::icon(style::dessin(traces::SUITE)).size(16))
                    .class(style::discret(false))
                    .padding(3)
                    .on_press(Message::Ouvrir(l))
            }))
            .spacing(8)
            .align_y(Alignment::Center);
        let barre = widget::row::with_capacity(2)
            .push(
                widget::button::custom(widget::icon(style::dessin(trace)).size(18))
                    .class(style::tuile(false, 17.0))
                    .padding(8)
                    .on_press(icone),
            )
            .push(
                slider(0.0..=1.0, v, move |v| Message::Regler(reglage(v)))
                    .step(0.01_f32)
                    .height(34.0)
                    .handle_width(34.0)
                    .handle_height(34.0)
                    .class(style::glissiere(v)),
            )
            .spacing(10)
            .align_y(Alignment::Center);
        widget::column::with_capacity(2).push(titre).push(barre).spacing(8).into()
    }

    pub fn vue(&self) -> Element<'_, Message> {
        let e = &self.etat;
        let oui = |v: bool| String::from(if v { "Activé" } else { "Désactivé" });
        let mut tuiles: Vec<Element<'_, Message>> = Vec::with_capacity(6);
        if let Some(w) = &e.wifi {
            let info = match (&w.reseau, w.actif) {
                (Some(r), true) => r.clone(),
                (None, true) => "Non connecté".into(),
                (_, false) => "Coupé".into(),
            };
            let m = Message::Regler(Reglage::Wifi(!w.actif));
            tuiles.push(Self::tuile(traces::WIFI, "Wi-Fi", info, w.actif, m, Some(Lien::Wifi)));
        }
        if let Some(b) = &e.bluetooth {
            let info = match (b.actif, b.appareils.as_slice()) {
                (false, _) => "Coupé".into(),
                (true, []) => "Activé".into(),
                (true, [seul]) => seul.clone(),
                (true, v) => format!("{} appareils", v.len()),
            };
            let m = Message::Regler(Reglage::Bluetooth(!b.actif));
            tuiles.push(Self::tuile(traces::BLUETOOTH, "Bluetooth", info, b.actif, m, Some(Lien::Bluetooth)));
        }
        let autre = if self.sombre { Mode::Clair } else { Mode::Sombre };
        tuiles.push(Self::tuile(traces::LUNE, "Mode sombre", oui(self.sombre), self.sombre, Message::Mode(autre), None));
        let m = Message::Regler(Reglage::Silence(!e.silence));
        let info = if e.silence { "Rien ne s'affiche" } else { "Notifications" };
        tuiles.push(Self::tuile(traces::CLOCHE, "Silence", info.into(), e.silence, m, None));
        if let Some(micro) = e.micro {
            let (trace, info) =
                if micro.muet { (traces::MICRO_COUPE, "Coupé") } else { (traces::MICRO, "Ouvert") };
            let m = Message::Regler(Reglage::MicroCoupe(!micro.muet));
            tuiles.push(Self::tuile(trace, "Micro", info.into(), !micro.muet, m, None));
        }
        tuiles.push(Self::tuile(
            traces::CAPTURE,
            "Capture",
            "Zone ou écran".into(),
            false,
            Message::Ouvrir(Lien::Capture),
            None,
        ));

        let mut page = widget::column::with_capacity(8).spacing(18).padding(18);
        let mut grille = widget::column::with_capacity(3).spacing(10);
        let mut tuiles = tuiles.into_iter();
        while let Some(a) = tuiles.next() {
            let b = tuiles.next().unwrap_or_else(|| {
                widget::space::horizontal().width(Length::FillPortion(1)).into()
            });
            grille = grille.push(widget::row::with_capacity(2).push(a).push(b).spacing(10));
        }
        page = page.push(grille);
        if let Some(s) = e.son {
            let trace = if s.muet { traces::MUET } else { traces::SON };
            let icone = Message::Regler(Reglage::Muet(!s.muet));
            page = page.push(Self::glissiere("Volume", s.volume, trace, icone, Reglage::Volume, Some(Lien::Son)));
        }
        if let Some(l) = e.luminosite {
            let icone = Message::Regler(Reglage::Luminosite(if l < 0.5 { 1.0 } else { 0.3 }));
            page = page.push(Self::glissiere("Luminosité", l, traces::SOLEIL, icone, Reglage::Luminosite, None));
        }
        if let Some(actuel) = e.profil {
            let mut rangee = widget::row::with_capacity(3).spacing(8);
            for p in Profil::TOUS {
                rangee = rangee.push(
                    widget::button::custom(
                        widget::container(widget::text::body(p.titre())).center(Length::Fill),
                    )
                    .class(style::tuile(p == actuel, 15.0))
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(34.0))
                    .on_press(Message::Regler(Reglage::Profil(p))),
                );
            }
            page = page.push(rangee);
        }
        if let Some(erreur) = &self.erreur {
            page = page.push(widget::text::caption(erreur.as_str()).class(theme::Text::Accent));
        }
        let rond = |trace: &str, lien, bulle: &'static str| {
            widget::tooltip(
                widget::button::custom(widget::icon(style::dessin(trace)).size(18))
                    .class(style::tuile(false, 17.0))
                    .padding(8)
                    .on_press(Message::Ouvrir(lien)),
                widget::text::caption(bulle),
                widget::tooltip::Position::Top,
            )
        };
        let batterie = e.batterie.map(|b| {
            let suite = if b.branchee { ", branché" } else { "" };
            widget::text::body(format!("Batterie {} %{suite}", b.charge)).class(style::DOUX)
        });
        page = page.push(
            widget::row::with_capacity(6)
                .push_maybe(batterie)
                .push(widget::space::horizontal())
                .push(rond(traces::BOUCLIER, Lien::Securite, "Sécurité"))
                .push(rond(traces::REGLAGES, Lien::Reglages, "Paramètres"))
                .push(rond(traces::CADENAS, Lien::Verrouiller, "Verrouiller"))
                .push(rond(traces::ARRET, Lien::Eteindre, "Éteindre"))
                .spacing(8)
                .align_y(Alignment::Center),
        );
        let volet = widget::container(page).class(style::fond()).width(Length::Fixed(LARGEUR));
        widget::autosize::autosize(volet, VOLET.clone()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seda::controle::{Son, Wifi};

    fn plein() -> Controle {
        Controle {
            etat: Etat {
                son: Some(Son { volume: 0.4, muet: false }),
                wifi: Some(Wifi { actif: true, reseau: Some("Maison".into()) }),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn un_seul_reglage_a_la_fois_et_le_dernier_gagne() {
        let mut c = plein();
        assert!(matches!(c.recevoir(Message::Regler(Reglage::Volume(0.5))), Suite::Appliquer(_)));
        for v in [0.6, 0.7, 0.8] {
            assert!(matches!(c.recevoir(Message::Regler(Reglage::Volume(v))), Suite::Rien));
        }
        assert!(matches!(c.recevoir(Message::Fait(Ok(()))), Suite::Appliquer(Reglage::Volume(v)) if v == 0.8));
        assert!(matches!(c.recevoir(Message::Fait(Ok(()))), Suite::Rien));
        assert!(!c.en_cours);
    }

    #[test]
    fn une_vieille_lecture_ne_fait_pas_reculer_la_glissiere() {
        let mut c = plein();
        let ancien = c.etat.clone();
        c.recevoir(Message::Regler(Reglage::Volume(0.9)));
        c.recevoir(Message::Lu(ancien.clone()));
        assert_eq!(c.etat.son.unwrap().volume, 0.9);
        c.recevoir(Message::Fait(Ok(())));
        c.dernier = None;
        c.recevoir(Message::Lu(ancien));
        assert_eq!(c.etat.son.unwrap().volume, 0.4);
    }

    #[test]
    fn un_refus_s_affiche_et_relit() {
        let mut c = plein();
        c.recevoir(Message::Regler(Reglage::Wifi(false)));
        assert_eq!(c.etat.wifi, Some(Wifi { actif: false, reseau: None }));
        assert!(matches!(c.recevoir(Message::Fait(Err("refus".into()))), Suite::Relire));
        assert!(c.erreur.is_some());
    }
}
