//! Morceaux partagés par les fenêtres : pastilles, pages et tailles.

use cosmic::app::{Settings, Task};
use cosmic::iced::{Alignment, Border, Length, Limits, Size};
use cosmic::widget;
use cosmic::{Application, Element};
use std::ffi::OsStr;
use std::process::{Command, Stdio};

/// Rond teinté de la couleur d'accent, autour d'une icône d'appli ou d'un symbole.
pub fn pastille<'a, M: 'a>(nom: &'static str, taille: f32) -> Element<'a, M> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let dessin = widget::icon::from_name(nom).size((taille * 0.5) as u16).icon();
    widget::container(dessin)
        .center(Length::Fixed(taille))
        .class(cosmic::theme::Container::custom(move |t| {
            let c: cosmic::iced::Color = t.cosmic().accent_color().into();
            widget::container::Style {
                icon_color: Some(c),
                background: Some(c.scale_alpha(0.18).into()),
                border: Border { radius: (taille * 0.34).into(), ..Default::default() },
                ..Default::default()
            }
        }))
        .into()
}

/// Titre et explication, l'un sous l'autre.
pub fn textes<'a, M: 'a>(titre: impl Into<std::borrow::Cow<'a, str>>, detail: impl Into<std::borrow::Cow<'a, str>>) -> Element<'a, M> {
    widget::column::with_capacity(2)
        .push(widget::text::heading(titre.into()))
        .push(widget::text::caption(detail.into()))
        .spacing(2)
        .width(Length::Fill)
        .into()
}

/// En-tête d'une page : pastille, titre et phrase.
pub fn entete<'a, M: 'a>(icone: &'static str, titre: impl Into<std::borrow::Cow<'a, str>>, detail: impl Into<std::borrow::Cow<'a, str>>) -> Element<'a, M> {
    let mots = widget::column::with_capacity(2)
        .push(widget::text::title3(titre.into()))
        .push(widget::text::body(detail.into()))
        .spacing(4)
        .width(Length::Fill);
    widget::row::with_capacity(2).push(pastille(icone, 64.0)).push(mots).spacing(18).align_y(Alignment::Center).into()
}

/// Page qui défile, centrée, à la largeur commune des fenêtres.
pub fn page<'a, M: 'a>(contenu: widget::Column<'a, M, cosmic::Theme>) -> Element<'a, M> {
    let contenu = contenu.spacing(20).max_width(640);
    widget::scrollable(widget::container(contenu).padding([8, 24, 24, 24]).center_x(Length::Fill)).into()
}

pub fn lancer<A: Application<Flags = ()>>(hauteur: f32) -> cosmic::iced::Result {
    let reglages = Settings::default()
        .size(Size::new(720.0, hauteur))
        .size_limits(Limits::NONE.min_width(420.0).min_height(360.0));
    cosmic::app::run::<A>(reglages, ())
}

/// Travail qui attend le disque ou un service, sans figer la fenêtre.
pub fn a_part<T: Send + 'static, M: Send + 'static>(
    travail: impl FnOnce() -> T + Send + 'static,
    message: impl FnOnce(T) -> M + Send + 'static,
    rate: M,
) -> Task<M> {
    cosmic::task::future(async move { tokio::task::spawn_blocking(travail).await.map_or(rate, message) })
}

/// Lance un programme qui vit sa vie. Fermer la fenêtre ne l'arrête pas.
///
/// # Errors
/// Message prêt à afficher.
pub fn detacher<S: AsRef<OsStr>>(programme: &str, arguments: impl IntoIterator<Item = S>) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let mut enfant = Command::new(programme)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("{programme} : {e}"))?;
    std::thread::spawn(move || enfant.wait());
    Ok(())
}

/// Première lettre en majuscule, pour un message affiché seul.
pub fn majuscule(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
}
