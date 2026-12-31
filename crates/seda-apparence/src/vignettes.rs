//! Petits aperçus du bureau, dessinés en SVG selon les choix en cours.

use seda::{Alternance, Disposition, Mode, Palette, StyleTerminal, Transition};

const TOILE: &str = "M0-7V7M-7 0H7M-5-5 5 5M5-5-5 5";

fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

/// Aperçu de 208 × 130. Le texte ne contient que des constantes.
pub fn bureau(mode: Mode, disposition: Disposition, palette: &Palette) -> String {
    let p = palette;
    let accent = &hex(if mode == Mode::Sombre { p.accent_sombre } else { p.accent_clair });
    let trait_ = &hex(p.discret);
    let (fond, pli, force, eclat, verre, fenetre) = match mode {
        Mode::Sombre => (
            hex(p.term_sombre), hex(p.dos), 0.8, hex(p.accent_sombre), hex(p.surface_sombre), hex(p.nuit),
        ),
        Mode::Clair => (
            hex(p.fond_clair), hex(p.accent_sombre), 0.55, hex(p.surface_claire), hex(p.surface_claire),
            hex(p.surface_claire),
        ),
    };
    // Sur la toile, pas de fenêtre : on voit le bureau lui-même.
    let sans_fenetre = disposition == Disposition::Toile;
    let barres = match disposition {
        Disposition::Dock => format!(
            r#"<rect x="6" y="5" width="196" height="8" rx="4" fill="{verre}"/>
<circle cx="13" cy="9" r="2" fill="{accent}"/><rect x="92" y="7.5" width="24" height="3" rx="1.5" fill="{trait_}"/>
<rect x="178" y="7.5" width="16" height="3" rx="1.5" fill="{trait_}"/>
<rect x="64" y="108" width="80" height="16" rx="6" fill="{verre}"/>{}"#,
            applis(70.0, 111.0, accent, trait_)
        ),
        Disposition::Toile => roue(accent, trait_, &verre),
        Disposition::Barre => format!(
            r#"<rect x="6" y="108" width="196" height="16" rx="6" fill="{verre}"/>
<rect x="10" y="111" width="10" height="10" rx="3" fill="{accent}"/>{}
<rect x="176" y="112.5" width="20" height="3" rx="1.5" fill="{trait_}"/><rect x="182" y="117.5" width="14" height="2.5" rx="1.2" fill="{trait_}"/>"#,
            applis(70.0, 111.0, accent, trait_)
        ),
    };
    let fenetres = if sans_fenetre { String::new() } else { format!(
        r#"<rect x="38" y="26" width="92" height="66" rx="7" fill="{fenetre}"/><rect x="38" y="26" width="24" height="66" rx="7" fill="{verre}"/>
<rect x="43" y="33" width="14" height="4" rx="2" fill="{accent}"/><rect x="43" y="41" width="12" height="3" rx="1.5" fill="{trait_}"/><rect x="43" y="48" width="13" height="3" rx="1.5" fill="{trait_}"/>
<g fill="{accent}"><rect x="70" y="40" width="14" height="10" rx="2.5"/><rect x="90" y="40" width="14" height="10" rx="2.5"/><rect x="110" y="40" width="14" height="10" rx="2.5"/><rect x="70" y="60" width="14" height="10" rx="2.5"/></g>
<rect x="106" y="58" width="66" height="42" rx="7" fill="{t}"/><path transform="translate(121 79)" d="{TOILE}" stroke="{a}" stroke-width="1.4" stroke-linecap="round"/>
<g fill="{a}"><rect x="135" y="72" width="26" height="2.6" rx="1.3"/><rect x="135" y="78" width="20" height="2.6" rx="1.3"/><rect x="135" y="84" width="23" height="2.6" rx="1.3"/></g>"#,
        t = hex(if mode == Mode::Sombre { p.term_sombre } else { p.term_clair }),
        a = hex(p.accent_sombre),
    ) };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 208 130"><defs><clipPath id="c"><rect width="208" height="130" rx="12"/></clipPath></defs><g clip-path="url(#c)"><rect width="208" height="130" fill="{fond}"/>
<path d="M-10 140C40 130 70 90 90 50S140-10 220-12V20C160 20 135 50 118 80S60 150-10 170Z" fill="{pli}" opacity="{force}"/>
<path d="M-10 140C40 130 70 90 90 50S140-10 220-12" fill="none" stroke="{eclat}" stroke-width="2" opacity=".75"/>
{fenetres}{barres}</g></svg>"#
    )
}

/// Petite toile : huit applis en cercle autour du centre.
fn roue(accent: &str, autre: &str, centre: &str) -> String {
    let point = |r: f32, i: u8| {
        let a = f32::from(i) * std::f32::consts::FRAC_PI_4;
        (104.0 + r * a.sin(), 65.0 - r * a.cos())
    };
    let mut s = String::new();
    for r in [22.0_f32, 40.0, 56.0] {
        s.push_str(&format!(r#"<path d="M104 {:.1}"#, 65.0 - r));
        for i in 0..8 {
            let a = (f32::from(i) + 0.5) * std::f32::consts::FRAC_PI_4;
            let (x, y) = point(r, i + 1);
            s.push_str(&format!("Q{:.1} {:.1} {x:.1} {y:.1}", 104.0 + r * 0.8 * a.sin(), 65.0 - r * 0.8 * a.cos()));
        }
        s.push_str(&format!(r#"" fill="none" stroke="{accent}" stroke-width=".8" opacity=".6"/>"#));
    }
    for i in 0..8 {
        let ((x, y), (a, b)) = (point(62.0, i), point(40.0, i));
        let couleur = if i % 2 == 0 { accent } else { autre };
        s.push_str(&format!(
            r#"<path d="M104 65L{x:.1} {y:.1}" stroke="{accent}" stroke-width=".8" opacity=".5"/><rect x="{:.1}" y="{:.1}" width="12" height="12" rx="3.6" fill="{couleur}"/>"#,
            a - 6.0, b - 6.0
        ));
    }
    s.push_str(&format!(r#"<circle cx="104" cy="65" r="14" fill="{centre}" stroke="{accent}" stroke-width=".9"/>"#));
    s
}

fn applis(x: f32, y: f32, accent: &str, autre: &str) -> String {
    (0_u8..5)
        .map(|i| {
            let couleur = if i % 2 == 0 { accent } else { autre };
            let x = x + f32::from(i) * 14.4;
            format!(r#"<rect x="{x:.1}" y="{y}" width="10" height="10" rx="3" fill="{couleur}"/>"#)
        })
        .collect()
}

/// Petit dessin de 96 × 60 qui montre l'animation.
pub fn transition(t: Transition, palette: &Palette) -> String {
    let (vif, sombre, clair) = (hex(palette.dos), hex(palette.nuit), hex(palette.accent_sombre));
    let dessin = match t {
        Transition::Cube => format!(
            r#"<path d="M20 14L52 8V52L20 46Z" fill="{vif}"/><path d="M52 8L78 15V45L52 52Z" fill="{sombre}"/><path d="M52 8V52" stroke="{clair}" stroke-width="1.5"/>"#
        ),
        Transition::Vague => format!(
            r#"<rect x="14" y="10" width="68" height="40" rx="4" fill="{sombre}"/><path d="M18 10H48C36 22 60 36 46 50H18A4 4 0 0 1 14 46V14A4 4 0 0 1 18 10Z" fill="{vif}"/><path d="M48 10C36 22 60 36 46 50" fill="none" stroke="{clair}" stroke-width="1.8"/>"#
        ),
        Transition::Carrousel => format!(
            r#"<path d="M8 18L28 21V39L8 42Z" fill="{sombre}"/><path d="M88 18L68 21V39L88 42Z" fill="{sombre}"/><rect x="32" y="16" width="32" height="28" rx="4" fill="{vif}" stroke="{clair}" stroke-width="1.2"/>"#
        ),
        Transition::Glissement => format!(
            r#"<rect x="14" y="10" width="32" height="40" rx="3" fill="{vif}"/><rect x="50" y="10" width="32" height="40" rx="3" fill="{sombre}"/><path d="M58 30H74M68 24L74 30L68 36" fill="none" stroke="{clair}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#
        ),
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 60">{dessin}</svg>"#)
}

/// Petit dessin de 96 × 60 qui montre Alt+Tab.
pub fn alternance(a: Alternance, palette: &Palette) -> String {
    let (vif, sombre, clair) = (hex(palette.dos), hex(palette.nuit), hex(palette.accent_sombre));
    let dessin = match a {
        Alternance::Cartes => format!(
            r#"<rect x="6" y="19" width="24" height="17" rx="3" fill="{sombre}"/><rect x="34" y="15" width="30" height="22" rx="3" fill="{vif}" stroke="{clair}" stroke-width="2"/><rect x="68" y="19" width="24" height="17" rx="3" fill="{sombre}"/><g fill="{clair}"><circle cx="18" cy="42" r="2.4"/><circle cx="49" cy="44" r="3.2"/><circle cx="80" cy="42" r="2.4"/></g>"#
        ),
        Alternance::Carrousel => format!(
            r#"<path d="M6 16L22 19V41L6 44Z" fill="{sombre}"/><path d="M20 17L34 20V40L20 43Z" fill="{sombre}" stroke="{vif}"/><path d="M90 16L74 19V41L90 44Z" fill="{sombre}"/><path d="M76 17L62 20V40L76 43Z" fill="{sombre}" stroke="{vif}"/><rect x="30" y="14" width="36" height="32" rx="4" fill="{vif}" stroke="{clair}" stroke-width="2"/>"#
        ),
        Alternance::Grille => format!(
            r#"<g fill="{sombre}"><rect x="10" y="8" width="22" height="19" rx="3"/><rect x="64" y="8" width="22" height="19" rx="3"/><rect x="10" y="33" width="22" height="19" rx="3"/><rect x="37" y="33" width="22" height="19" rx="3"/><rect x="64" y="33" width="22" height="19" rx="3"/></g><rect x="37" y="8" width="22" height="19" rx="3" fill="{vif}" stroke="{clair}" stroke-width="2"/>"#
        ),
        Alternance::Liste => format!(
            r#"<rect x="22" y="6" width="52" height="48" rx="6" fill="{sombre}"/><rect x="26" y="10" width="44" height="12" rx="4" fill="{vif}"/><g fill="{clair}"><circle cx="33" cy="16" r="3"/><circle cx="33" cy="30" r="3"/><circle cx="33" cy="44" r="3"/><rect x="40" y="14.5" width="24" height="3" rx="1.5"/><rect x="40" y="28.5" width="20" height="3" rx="1.5"/><rect x="40" y="42.5" width="22" height="3" rx="1.5"/></g>"#
        ),
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 60">{dessin}</svg>"#)
}

/// Le terminal dans ses trois styles.
pub fn terminal(s: StyleTerminal, palette: &Palette) -> String {
    let (fond, clair, pli, texte) =
        (hex(palette.term_sombre), hex(palette.accent_sombre), hex(palette.dos), hex(palette.discret));
    let ligne = |x: f32, y: f32, l: f32, c: &str, o: f32| {
        format!(r#"<rect x="{x}" y="{y}" width="{l}" height="2.4" rx="1.2" fill="{c}" opacity="{o}"/>"#)
    };
    let cadre = |y: f32, h: f32| {
        format!(r#"<rect x="12" y="{y}" width="72" height="{h}" rx="6" fill="{fond}" opacity=".88"/>"#)
    };
    let dessin = match s {
        StyleTerminal::Voile => [
            cadre(6.0, 48.0),
            ligne(19.0, 14.0, 24.0, &clair, 0.45),
            ligne(19.0, 19.5, 34.0, &texte, 0.45),
            ligne(19.0, 27.0, 30.0, &clair, 1.0),
            ligne(19.0, 32.5, 42.0, &texte, 1.0),
            format!(r#"<rect x="34" y="43" width="28" height="6" rx="3" fill="{texte}" opacity=".4"/>"#),
        ]
        .concat(),
        StyleTerminal::Fil => [
            cadre(6.0, 48.0),
            format!(
                r##"<path d="M20 6C22 14 18 20 20 28S22 40 20 45" fill="none" stroke="{clair}" stroke-width="1.2"/><g fill="{clair}"><circle cx="20.4" cy="15" r="2.2"/><circle cx="20" cy="45" r="4" opacity=".3"/></g><circle cx="20" cy="29" r="2.4" fill="{fond}" stroke="#F2778F" stroke-width="1.4"/><circle cx="20" cy="45" r="2.2" fill="#FFF"/>"##
            ),
            ligne(27.0, 13.8, 22.0, &clair, 1.0),
            ligne(27.0, 19.3, 38.0, &texte, 1.0),
            ligne(27.0, 27.8, 26.0, &clair, 1.0),
            ligne(27.0, 33.3, 44.0, &texte, 1.0),
            ligne(27.0, 43.8, 14.0, &clair, 1.0),
        ]
        .concat(),
        StyleTerminal::Rideau => [
            format!(r#"<path d="M0 0H96V28Q96 35 89 35H7Q0 35 0 28Z" fill="{fond}" opacity=".9"/>"#),
            ligne(7.0, 7.0, 24.0, &clair, 1.0),
            ligne(7.0, 12.5, 38.0, &texte, 1.0),
            ligne(7.0, 19.5, 18.0, &clair, 1.0),
            format!(r#"<rect x="7" y="26" width="16" height="5" rx="2.5" fill="{clair}" opacity=".5"/>"#),
            ligne(64.0, 7.0, 25.0, &texte, 0.6),
            ligne(64.0, 12.5, 18.0, &clair, 1.0),
            ligne(64.0, 27.0, 25.0, &clair, 0.8),
            format!(r#"<path d="M48 40V50M44 46L48 50L52 46" fill="none" stroke="{clair}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#),
        ]
        .concat(),
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 60"><defs><clipPath id="c"><rect width="96" height="60" rx="7"/></clipPath></defs><g clip-path="url(#c)"><rect width="96" height="60" fill="{}"/><path d="M-6 62C24 56 30 34 46 20S78-6 104-6V14C76 16 66 30 56 42S30 64-6 74Z" fill="{pli}" opacity=".8"/>{dessin}</g></svg>"#,
        hex(palette.nuit)
    )
}

/// Pastille de couleur, avec un anneau si elle est choisie.
pub fn pastille(palette: &Palette, sombre: bool, choisie: bool) -> String {
    let c = hex(if sombre { palette.accent_sombre } else { palette.accent_clair });
    let r = if choisie { 13 } else { 17 };
    let anneau = if choisie {
        format!(r#"<circle cx="20" cy="20" r="18" fill="none" stroke="{c}" stroke-width="2.5"/>"#)
    } else {
        String::new()
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><circle cx="20" cy="20" r="{r}" fill="{c}"/>{anneau}</svg>"#
    )
}

/// Toile de Seda dans son rond, comme sur l'écran de connexion.
pub fn toile(palette: &Palette) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 188 188"><circle cx="94" cy="94" r="92" fill="#17122A"/><path transform="translate(38 38) scale(.4375)" d="{GRANDE_TOILE}" fill="none" stroke="{}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        hex(palette.accent_sombre)
    )
}

const GRANDE_TOILE: &str = "M128 128V12M128 128L210 46M128 128H244M128 128L210 210M128 128V244M128 128L46 210M128 128H12M128 128L46 46M128 78.6Q143 91.8 162.9 93.1Q164.2 113 177.4 128Q164.2 143 162.9 162.9Q143 164.2 128 177.4Q113 164.2 93.1 162.9Q91.8 143 78.6 128Q91.8 113 93.1 93.1Q113 91.8 128 78.6ZM128 29.3Q158 55.5 197.8 58.2Q200.5 98 226.7 128Q200.5 158 197.8 197.8Q158 200.5 128 226.7Q98 200.5 58.2 197.8Q55.5 158 29.3 128Q55.5 98 58.2 58.2Q98 55.5 128 29.3Z";
