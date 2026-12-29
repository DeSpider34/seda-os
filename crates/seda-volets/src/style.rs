//! Apparence commune aux deux volets : grands arrondis et verre dépoli de la DA A.

use cosmic::Theme;
use cosmic::iced::border::Radius;
use cosmic::iced::widget::slider::{self, HandleShape, Rail};
use cosmic::iced::{Background, Border, Color, Shadow};
use cosmic::theme;
use cosmic::widget::{button, container, icon};
use std::rc::Rc;

/// Arrondi des volets et de leur flou.
pub const ARRONDI: u32 = 28;

fn avec_alpha(mut c: Color, a: f32) -> Color {
    c.a = a;
    c
}

pub fn accent(t: &Theme) -> Color {
    t.cosmic().accent_color().into()
}

pub fn encre(t: &Theme) -> Color {
    t.cosmic().on_accent_color().into()
}

pub fn texte(t: &Theme) -> Color {
    t.cosmic().background(t.transparent).on.into()
}

pub fn doux(t: &Theme) -> Color {
    avec_alpha(texte(t), 0.72)
}

pub fn fond() -> theme::Container<'static> {
    theme::Container::custom(|t| {
        let fond = t.cosmic().background(t.transparent);
        container::Style {
            text_color: Some(fond.on.into()),
            icon_color: Some(fond.on.into()),
            background: Some(Color::from(fond.base).into()),
            #[allow(clippy::cast_precision_loss)]
            border: Border { radius: (ARRONDI as f32).into(), width: 1.0, color: fond.divider.into() },
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// Petit carré arrondi : clair, ou de la couleur d'accent quand il est visé.
pub fn pastille(visee: bool, rayon: f32) -> theme::Container<'static> {
    theme::Container::custom(move |t| {
        let (fond, encre) = if visee { (accent(t), encre(t)) } else { (Color::from_rgb8(236, 228, 255), Color::from_rgb8(59, 37, 133)) };
        container::Style {
            text_color: Some(encre),
            icon_color: Some(encre),
            background: Some(fond.into()),
            border: Border { radius: rayon.into(), ..Border::default() },
            ..container::Style::default()
        }
    })
}

/// Texte secondaire, moins marqué.
pub const DOUX: theme::Text = theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
    color: Some(doux(t)),
    ..Default::default()
});

/// Bouton plein, à la forme de la maquette. `actif` : rempli de la couleur d'accent.
pub fn tuile(actif: bool, rayon: f32) -> theme::Button {
    let style = move |t: &Theme, survol: f32| {
        let (fond, encre) = if actif {
            (accent(t), encre(t))
        } else {
            (avec_alpha(texte(t), 0.08 + survol), texte(t))
        };
        let mut s = button::Style::new();
        s.background = Some(Background::Color(fond));
        if actif && survol > 0.0 {
            s.overlay = Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, survol)));
        }
        s.border_radius = rayon.into();
        s.text_color = Some(encre);
        s.icon_color = Some(encre);
        s
    };
    let contour = move |t: &Theme, focus: bool, survol: f32| {
        let mut s = style(t, survol);
        if focus {
            s.outline_width = 2.0;
            s.outline_color = accent(t);
        }
        s
    };
    theme::Button::Custom {
        active: Box::new(move |focus, t| contour(t, focus, 0.0)),
        disabled: Box::new(move |t| style(t, 0.0)),
        hovered: Box::new(move |focus, t| contour(t, focus, 0.06)),
        pressed: Box::new(move |focus, t| contour(t, focus, 0.12)),
    }
}

/// Petit bouton posé sur une tuile : prend la couleur du texte de la tuile.
pub fn discret(actif: bool) -> theme::Button {
    let style = move |t: &Theme, survol: f32| {
        let encre = if actif { encre(t) } else { texte(t) };
        let mut s = button::Style::new();
        s.background = Some(Background::Color(avec_alpha(encre, survol)));
        s.border_radius = 12.0.into();
        s.text_color = Some(encre);
        s.icon_color = Some(encre);
        s
    };
    theme::Button::Custom {
        active: Box::new(move |_, t| style(t, 0.0)),
        disabled: Box::new(move |t| style(t, 0.0)),
        hovered: Box::new(move |_, t| style(t, 0.14)),
        pressed: Box::new(move |_, t| style(t, 0.22)),
    }
}

/// Ligne ou appli : transparente, teintée quand elle est choisie.
pub fn ligne(choisie: bool, rayon: f32) -> theme::Button {
    let style = move |t: &Theme, survol: f32| {
        let mut s = button::Style::new();
        let fond = if choisie { avec_alpha(accent(t), 0.20 + survol) } else { avec_alpha(texte(t), survol) };
        s.background = Some(Background::Color(fond));
        s.border_radius = rayon.into();
        s.text_color = Some(texte(t));
        s.icon_color = Some(texte(t));
        s
    };
    theme::Button::Custom {
        active: Box::new(move |_, t| style(t, 0.0)),
        disabled: Box::new(move |t| style(t, 0.0)),
        hovered: Box::new(move |_, t| style(t, 0.07)),
        pressed: Box::new(move |_, t| style(t, 0.12)),
    }
}

/// Glissière épaisse : la partie pleine est la couleur d'accent, sans poignée.
pub fn glissiere(valeur: f32) -> theme::iced::Slider {
    // La poignée prolonge la partie pleine : son côté gauche est droit, sauf tout au bout.
    let gauche = if valeur < 0.05 { 17.0 } else { 0.0 };
    let poignee = Radius { top_left: gauche, top_right: 17.0, bottom_right: 17.0, bottom_left: gauche };
    let style = move |t: &Theme| slider::Style {
        rail: Rail {
            backgrounds: (Background::Color(accent(t)), Background::Color(avec_alpha(texte(t), 0.10))),
            border: Border { radius: 17.0.into(), width: 0.0, color: Color::TRANSPARENT },
            width: 34.0,
        },
        handle: slider::Handle {
            shape: HandleShape::Rectangle { height: 34, width: 34, border_radius: poignee },
            background: Background::Color(accent(t)),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
        breakpoint: slider::Breakpoint { color: Color::TRANSPARENT },
    };
    theme::iced::Slider::Custom { active: Rc::new(style), hovered: Rc::new(style), dragging: Rc::new(style) }
}

/// Dessins de la maquette, au trait, qui prennent la couleur du texte.
pub fn dessin(trace: &str) -> icon::Handle {
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"{trace}\" fill=\"none\" \
         stroke=\"#000\" stroke-width=\"1.9\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>"
    );
    let mut h = icon::from_svg_bytes(svg.into_bytes());
    h.symbolic = true;
    h
}

pub mod traces {
    pub const LOUPE: &str = "M11 4a7 7 0 1 0 0 14a7 7 0 0 0 0-14M16 16l4 4";
    pub const WIFI: &str = "M3 9c5-5 13-5 18 0M6.5 12.8c3-3 8-3 11 0M10 16.5c1-1 3-1 4 0";
    pub const BLUETOOTH: &str = "M7 8l10 8-5 4V4l5 4L7 16";
    pub const BOUCLIER: &str = "M12 3l7 3v5c0 5-3 8-7 10c-4-2-7-5-7-10V6z";
    pub const MICRO: &str = "M12 4a2.5 2.5 0 0 0-2.5 2.5v5a2.5 2.5 0 0 0 5 0v-5A2.5 2.5 0 0 0 12 4M6 11a6 6 0 0 0 12 0M12 17v3";
    pub const MICRO_COUPE: &str = "M12 4a2.5 2.5 0 0 0-2.5 2.5v5a2.5 2.5 0 0 0 5 0v-5A2.5 2.5 0 0 0 12 4M6 11a6 6 0 0 0 12 0M12 17v3M4 4l16 16";
    pub const LUNE: &str = "M19 14a8 8 0 1 1-9-10a6.5 6.5 0 0 0 9 10z";
    pub const CLOCHE: &str = "M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5h4";
    pub const CAPTURE: &str = "M4 9V5h4M16 5h4v4M20 15v4h-4M8 19H4v-4";
    pub const SON: &str = "M4 10v4h4l5 4V6L8 10zM16.5 9c1.6 1.6 1.6 4.4 0 6";
    pub const MUET: &str = "M4 10v4h4l5 4V6L8 10zM17 10l4 4M21 10l-4 4";
    pub const SOLEIL: &str = "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8M12 3v1.5M12 19.5V21M3 12h1.5M19.5 12H21M5.6 5.6l1 1M17.4 17.4l1 1M18.4 5.6l-1 1M6.6 17.4l-1 1";
    pub const CADENAS: &str = "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3";
    pub const REGLAGES: &str = "M4 8h9M17 8h3M4 16h3M11 16h9M15 5.5v5M9 13.5v5";
    pub const ARRET: &str = "M12 4v8M7.5 6.5a7.5 7.5 0 1 0 9 0";
    pub const REDEMARRER: &str = "M19 12a7 7 0 1 1-2-5M17 3v4h-4";
    pub const SORTIE: &str = "M10 5H5v14h5M14 8l4 4-4 4M18 12H9";
    pub const SUITE: &str = "M10 7l5 5-5 5";
    pub const BULLE: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M7.500 11.500a5 5 0 0 1 4-4.500";
    pub const WEB: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c4 4 4 14 0 18M12 3c-4 4-4 14 0 18";
    pub const PRESSE: &str = "M9 5H7a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-2M9 3.500h6v3H9zM9.500 11.500h5M9.500 15h5";
    pub const EPINGLE: &str = "M9 4h6M10 4v5l-3 4h10l-3-4V4M12 13v7";
    pub const CORBEILLE: &str = "M5 7h14M10 7V4.500h4V7M7 7l1 12.500h8L17 7";
    pub const DOSSIER: &str = "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
    pub const IMAGE: &str = "M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1M4 16l5-5 4 4 3-3 4 4";
    pub const TELECHARGER: &str = "M12 4v11M7 11l5 5 5-5M5 20h14";
    pub const PLUS: &str = "M12 5v14M5 12h14";
    pub const DOCUMENT: &str = "M6 3h8l4 4v14H6zM14 3v4h4";
    pub const CALCUL: &str = "M7 4h10a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1M9 8h6M9 12h.01M12 12h.01M15 12h.01M9 16h.01M12 16h.01M15 16h.01";
}
