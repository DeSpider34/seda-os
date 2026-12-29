//! Fluidité, mesurée sans écran : la même suite d'images que sur un vrai bureau, souris
//! en mouvement, avec le compte de ce qui est repeint à chacune.
//!
//! `cargo test --release -p seda-volets mesure -- --ignored --nocapture` donne les durées.

use super::peintre::Reserve;
use super::vie::{Moment, Vie};
use super::{ANNEAU, Couleurs, Roue, Scene, Toile, angle, polaire, repere, zone_bureau};
use cosmic::iced::{Point, Size};
use std::time::{Duration, Instant};

struct Image {
    duree: Duration,
    /// Part de l'écran repeinte, de 0 à 1.
    part: f32,
}

struct Ecran {
    vie: Vie,
    reserve: Reserve,
    scene: Scene,
    taille: (u32, u32, f32),
    tampon: Vec<u8>,
}

impl Ecran {
    fn nouveau(l: u32, h: u32, echelle: f32) -> Self {
        let mut t = Toile::nouvelle();
        t.poser(&seda::toile::depart(), &crate::lanceur::lire_applis(), &["com.system76.CosmicFiles".into()]);
        t.heure = ("16:26".into(), "mardi 29 décembre".into());
        Self {
            vie: Vie::default(),
            reserve: Reserve::default(),
            scene: t.scene(Couleurs::de(&cosmic::theme::Theme::dark())),
            taille: (l, h, echelle),
            tampon: vec![0; l as usize * h as usize * 4],
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn logique(&self) -> Size {
        Size::new(self.taille.0 as f32 / self.taille.2, self.taille.1 as f32 / self.taille.2)
    }

    fn image(&mut self, roue: Option<Roue>, souris: Option<Point>, quand: Instant) -> (Image, bool) {
        let survol = souris.and_then(|p| zone_bureau(self.logique(), p));
        let m = Moment { scene: &self.scene, roue, souris, survol };
        let cle = m.cle(self.taille.0, self.taille.1, self.taille.2);
        let debut = Instant::now();
        let (refaits, bouge) = self.vie.image(&m, &self.reserve, &cle, quand);
        for i in &refaits {
            self.vie.peintre.livrer(&cle, *i, &mut self.tampon);
        }
        #[allow(clippy::cast_precision_loss)]
        let part = refaits.len() as f32 / cle.nombre() as f32;
        (Image { duree: debut.elapsed(), part }, bouge)
    }

    /// Dernière image, posée sur un fond violet sombre.
    fn photo(&self, nom: &str) {
        let Some(d) = std::env::var_os("SEDA_PHOTOS") else { return };
        let mut v = Vec::with_capacity(self.tampon.len() / 4 * 3);
        for p in self.tampon.as_chunks::<4>().0 {
            for (c, f) in [(p[2], 40u16), (p[1], 28), (p[0], 70)] {
                v.push(u8::try_from((u16::from(c) + f * (255 - u16::from(p[3])) / 255).min(255)).unwrap());
            }
        }
        image::save_buffer(std::path::Path::new(&d).join(nom), &v, self.taille.0, self.taille.1, image::ColorType::Rgb8).unwrap();
    }
}

fn resume(nom: &str, images: &[Image]) {
    let mut d: Vec<f32> = images.iter().map(|i| i.duree.as_secs_f32() * 1000.0).collect();
    d.sort_by(f32::total_cmp);
    #[allow(clippy::cast_precision_loss)]
    let n = d.len() as f32;
    println!(
        "{nom:<28} {:>4} images   moyenne {:>5.1} ms   95 % sous {:>5.1} ms   pire {:>5.1} ms   repeint {:>4.1} %",
        d.len(),
        d.iter().sum::<f32>() / n,
        d[d.len() * 95 / 100],
        d[d.len() - 1],
        images.iter().map(|i| i.part).sum::<f32>() / n * 100.0
    );
}

const PAS: Duration = Duration::from_millis(16);

/// La souris fait le tour des icônes du bureau, sans s'arrêter.
fn tour_du_bureau(l: u32, h: u32, echelle: f32) -> (Ecran, Vec<Image>) {
    let mut e = Ecran::nouveau(l, h, echelle);
    let t0 = Instant::now();
    e.image(None, None, t0);
    let (u, c) = repere(e.logique());
    let images = (0..160u16)
        .map(|i| e.image(None, Some(polaire(c, ANNEAU * u, angle(0) + f32::from(i) * 0.04)), t0 + PAS * u32::from(i)).0)
        .collect();
    (e, images)
}

/// Une direction après l'autre sur la roue, douze images chacune.
fn tour_de_roue(l: u32, h: u32, echelle: f32) -> (Ecran, Vec<Image>) {
    let mut e = Ecran::nouveau(l, h, echelle);
    let t0 = Instant::now();
    let mut n = 0;
    let mut images = Vec::new();
    for choix in [None, Some(0), Some(1), Some(2), Some(1), Some(6), Some(5), None] {
        for _ in 0..12 {
            n += 1;
            let i = e.image(Some(Roue { choix, branche: None, tenue: true }), None, t0 + PAS * n).0;
            // L'ouverture peint forcément tout une fois.
            if n > 1 {
                images.push(i);
            }
        }
        e.photo(&format!("roue-{}.png", choix.map_or("vide".into(), |c| c.to_string())));
    }
    (e, images)
}

#[test]
#[ignore = "durées, à lancer à la main"]
fn mesure() {
    for (l, h, s) in [(1920, 1200, 1.0), (1920, 1080, 1.25), (2880, 1800, 1.5), (3840, 2160, 1.5)] {
        let (e, i) = tour_du_bureau(l, h, s);
        e.photo(&format!("bureau-{l}x{h}.png"));
        resume(&format!("bureau {l}x{h} à {s}"), &i);
        resume(&format!("roue {l}x{h} à {s}"), &tour_de_roue(l, h, s).1);
        let mut e = Ecran::nouveau(l, h, s);
        let froid = e.image(Some(Roue::default()), None, Instant::now()).0;
        e.vie = Vie::default();
        let chaud = e.image(Some(Roue::default()), None, Instant::now()).0;
        println!("{:<28} première {:.0} ms, suivantes {:.0} ms", "ouverture", froid.duree.as_secs_f32() * 1e3, chaud.duree.as_secs_f32() * 1e3);
    }
}

/// Ce qui a rendu la 0.5.1 lente : tout l'écran refait pour un seul halo.
#[test]
fn seul_ce_qui_bouge_est_repeint() {
    let (mut e, images) = tour_du_bureau(1920, 1200, 1.0);
    let pire = images.iter().map(|i| i.part).fold(0.0, f32::max);
    assert!(pire < 0.35, "bureau : {pire}");
    assert!(images.iter().any(|i| i.part > 0.0), "les halos ne bougent pas");
    let t = Instant::now() + Duration::from_secs(60);
    let ici = Some(polaire(Point::new(960.0, 600.0), ANNEAU, angle(2)));
    // La souris s'arrête : le mouvement finit, puis plus rien n'est repeint.
    let mut n = 0;
    while e.image(None, ici, t + PAS * n).1 {
        n += 1;
        assert!(n < 60, "ne s'arrête jamais");
    }
    let (i, bouge) = e.image(None, ici, t + PAS * (n + 1));
    assert!(!bouge && i.part == 0.0, "repeint {} au repos", i.part);
    let (_, images) = tour_de_roue(1920, 1200, 1.0);
    let pire = images.iter().map(|i| i.part).fold(0.0, f32::max);
    assert!(pire < 0.35, "roue : {pire}");
}

/// Repeindre par petits bouts doit donner exactement la même chose que tout d'un coup.
#[test]
fn aucune_trace_laissee_derriere() {
    for (l, h, echelle) in [(1920, 1200, 1.0), (1707, 960, 1.25)] {
        let (mut e, _) = tour_du_bureau(l, h, echelle);
        let t = Instant::now() + Duration::from_secs(60);
        for n in 0..60 {
            e.image(None, None, t + PAS * n);
        }
        let mut neuf = Ecran::nouveau(l, h, echelle);
        for n in 0..60 {
            neuf.image(None, None, t + PAS * n);
        }
        let ecarts: Vec<usize> = (0..e.tampon.len()).filter(|i| e.tampon[*i] != neuf.tampon[*i]).collect();
        let ou = ecarts.first().map(|i| (i / 4 % l as usize, i / 4 / l as usize, e.tampon[*i], neuf.tampon[*i]));
        assert!(ecarts.is_empty(), "le bureau garde {} octets du passage de la souris, d'abord en {ou:?}", ecarts.len());
        let (mut e, _) = tour_de_roue(l, h, echelle);
        for n in 0..60 {
            e.image(Some(Roue { tenue: true, ..Roue::default() }), None, t + PAS * n);
        }
        let mut neuf = Ecran::nouveau(l, h, echelle);
        for n in 0..60 {
            neuf.image(Some(Roue { tenue: true, ..Roue::default() }), None, t + PAS * n);
        }
        assert!(e.tampon == neuf.tampon, "la roue garde une trace de l'ancien choix");
    }
}
