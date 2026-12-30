//! Surfaces du bureau « Toile » et de la roue, dans leur propre fil d'exécution.
//!
//! La bibliothèque graphique redessine et renvoie toute la fenêtre à chaque image : trop
//! lourd pour une surface plein écran qui suit la souris. Ici, on ne peint et on n'envoie
//! que les carreaux qui ont changé. Sans mouvement, ce fil dort.

use super::peintre::Reserve;
use super::vie::{Moment, Vie};
use super::{Message, Roue, Scene, Zone, glisser, zone_bureau, zone_roue};
use cosmic::cctk::sctk;
use cosmic::cctk::wayland_client::globals::{GlobalList, registry_queue_init};
use cosmic::cctk::wayland_client::protocol::{
    wl_keyboard::WlKeyboard, wl_output::{Transform, WlOutput}, wl_pointer::WlPointer, wl_seat::WlSeat, wl_shm::Format,
    wl_surface::WlSurface,
};
use cosmic::cctk::wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use cosmic::cctk::wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use cosmic::cctk::wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use cosmic::cctk::wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use cosmic::cctk::wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use cosmic::iced::keyboard::{Key, key::Named};
use cosmic::iced::{Point, Size};
use futures::channel::mpsc::UnboundedSender;
use sctk::compositor::{CompositorHandler, CompositorState, Region};
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::calloop::{EventLoop, channel};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use sctk::seat::pointer::cursor_shape::CursorShapeManager;
use sctk::seat::pointer::{BTN_LEFT, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler};
use sctk::seat::{Capability, SeatHandler, SeatState};
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use sctk::shm::slot::{Buffer, SlotPool};
use sctk::shm::{Shm, ShmHandler};
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

type Erreur = Box<dyn std::error::Error>;

/// Le bureau dit quand préparer l'image suivante. S'il se tait plus longtemps, on dessine
/// quand même : un oubli ne doit jamais figer la toile.
const PATIENCE: Duration = Duration::from_millis(200);
/// La roue s'ouvre souvent avec la souris déjà dessus. Il faut la bouger pour choisir.
const FREMISSEMENT: f32 = 6.0;

pub enum Ordre {
    /// Montrer ou retirer la toile de tous les écrans.
    Bureau(bool),
    Scene(Arc<Scene>),
    /// Montrer la roue ainsi, ou la fermer.
    Roue(Option<Roue>),
}

#[derive(Clone, Debug)]
pub enum Evenement {
    Pret(Envoi),
    Bureau(Message),
    Roue(Message),
    Touche(Key),
    Super(bool),
    /// La roue a perdu le clavier.
    Quittee,
}

#[derive(Clone)]
pub struct Envoi(channel::Sender<Ordre>);

impl fmt::Debug for Envoi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Envoi")
    }
}

impl Envoi {
    pub fn donner(&self, o: Ordre) {
        let _ = self.0.send(o);
    }
}

/// Lance le fil d'exécution. S'il s'arrête, le service redémarre en entier : un bureau
/// sans toile ne doit pas durer.
pub fn demarrer(vers: UnboundedSender<Evenement>) {
    let (envoi, ordres) = channel::channel();
    let _ = vers.unbounded_send(Evenement::Pret(Envoi(envoi)));
    std::thread::spawn(move || {
        if let Err(e) = boucle(vers, ordres) {
            eprintln!("seda-volets : toile : {e}");
            std::process::exit(1);
        }
    });
}

/// Mémoire partagée avec le bureau, et ce qui n'y est pas encore à jour.
struct Tampon {
    memoire: Buffer,
    vieux: Vec<bool>,
}

struct Surface {
    calque: LayerSurface,
    /// `None` : la roue, sur l'écran où l'on travaille.
    ecran: Option<WlOutput>,
    vie: Vie,
    souris: Option<Point>,
    survol: Option<Zone>,
    /// Où était la souris à l'ouverture de la roue, tant qu'elle n'a pas bougé.
    entree: Option<Point>,
    taille: (u32, u32),
    echelle: f32,
    cadrage: Option<(WpViewport, WpFractionalScaleV1)>,
    effet: Option<ExtBackgroundEffectSurfaceV1>,
    reserve: Option<(SlotPool, (u32, u32))>,
    tampons: Vec<Tampon>,
    /// Carreaux peints mais pas encore montrés.
    dus: Vec<u32>,
    /// Une image est partie, le bureau n'a pas encore demandé la suivante.
    attente: Option<Instant>,
    a_faire: bool,
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(e) = self.effet.take() {
            e.destroy();
        }
        if let Some((v, f)) = self.cadrage.take() {
            f.destroy();
            v.destroy();
        }
    }
}

struct Affichage {
    vers: UnboundedSender<Evenement>,
    q: QueueHandle<Self>,
    registre: RegistryState,
    ecrans: OutputState,
    sieges: SeatState,
    compositeur: CompositorState,
    calques: LayerShell,
    memoire: Shm,
    fractions: Option<(WpViewporter, WpFractionalScaleManagerV1)>,
    effets: Option<ExtBackgroundEffectManagerV1>,
    formes: Option<CursorShapeManager>,
    souris: Option<(WlPointer, Option<WpCursorShapeDeviceV1>)>,
    clavier: Option<WlKeyboard>,
    peintures: Arc<Reserve>,
    scene: Option<Arc<Scene>>,
    bureau_actif: bool,
    bureaux: Vec<Surface>,
    roue: Option<(Surface, Roue)>,
}

fn boucle(vers: UnboundedSender<Evenement>, ordres: channel::Channel<Ordre>) -> Result<(), Erreur> {
    let lien = Connection::connect_to_env()?;
    let (globales, file) = registry_queue_init::<Affichage>(&lien)?;
    let q = file.handle();
    let mut boucle: EventLoop<'_, Affichage> = EventLoop::try_new()?;
    let poignee = boucle.handle();
    WaylandSource::new(lien, file).insert(poignee.clone()).map_err(|e| e.to_string())?;
    poignee
        .insert_source(ordres, |e, (), a: &mut Affichage| {
            if let channel::Event::Msg(o) = e {
                a.obeir(o);
            }
        })
        .map_err(|e| e.to_string())?;
    let mut affichage = Affichage::nouveau(vers, &globales, q)?;
    loop {
        boucle.dispatch(None, &mut affichage)?;
    }
}

impl Affichage {
    fn nouveau(vers: UnboundedSender<Evenement>, g: &GlobalList, q: QueueHandle<Self>) -> Result<Self, Erreur> {
        let fractions = g.bind(&q, 1..=1, ()).ok().zip(g.bind(&q, 1..=1, ()).ok());
        Ok(Self {
            vers,
            registre: RegistryState::new(g),
            ecrans: OutputState::new(g, &q),
            sieges: SeatState::new(g, &q),
            compositeur: CompositorState::bind(g, &q)?,
            calques: LayerShell::bind(g, &q)?,
            memoire: Shm::bind(g, &q)?,
            fractions,
            effets: g.bind(&q, 1..=1, ()).ok(),
            formes: CursorShapeManager::bind(g, &q).ok(),
            souris: None,
            clavier: None,
            peintures: Arc::default(),
            scene: None,
            bureau_actif: false,
            bureaux: Vec::new(),
            roue: None,
            q,
        })
    }

    fn dire(&self, e: Evenement) {
        let _ = self.vers.unbounded_send(e);
    }

    fn obeir(&mut self, o: Ordre) {
        match o {
            Ordre::Bureau(oui) => {
                self.bureau_actif = oui;
                self.accorder();
            }
            Ordre::Scene(s) => {
                self.scene = Some(s);
                self.accorder();
                self.preparer_roue();
                for i in 0..self.bureaux.len() {
                    self.dessiner(Some(i));
                }
                self.dessiner(None);
            }
            Ordre::Roue(None) => self.roue = None,
            Ordre::Roue(Some(r)) => {
                if let Some((_, etat)) = &mut self.roue {
                    *etat = r;
                    self.dessiner(None);
                } else {
                    self.roue = Some((self.surface(None), r));
                }
            }
        }
    }

    /// Une toile sur chaque écran, ou aucune si ce bureau n'est pas choisi.
    fn accorder(&mut self) {
        let voulus: Vec<WlOutput> =
            if self.bureau_actif && self.scene.is_some() { self.ecrans.outputs().collect() } else { Vec::new() };
        self.bureaux.retain(|b| b.ecran.as_ref().is_some_and(|e| voulus.contains(e)));
        for e in voulus {
            if !self.bureaux.iter().any(|b| b.ecran.as_ref() == Some(&e)) {
                let s = self.surface(Some(e));
                self.bureaux.push(s);
            }
        }
    }

    fn surface(&self, ecran: Option<WlOutput>) -> Surface {
        let s = self.compositeur.create_surface(&self.q);
        let cadrage = self.fractions.as_ref().map(|(v, f)| {
            (v.get_viewport(&s, &self.q, ()), f.get_fractional_scale(&s, &self.q, s.clone()))
        });
        // Le bureau : au-dessus du fond d'écran, sous les fenêtres. Le compositeur lit
        // lui-même les touches du bureau vide, voir seda_toile.rs.
        let (couche, nom, touches) = match ecran {
            Some(_) => (Layer::Bottom, "seda-toile", KeyboardInteractivity::None),
            None => (Layer::Overlay, "seda-volet", KeyboardInteractivity::Exclusive),
        };
        let transparent = self.scene.as_ref().is_some_and(|s| s.couleurs.transparent);
        let effet = self.effets.as_ref().filter(|_| ecran.is_none() && transparent).map(|g| {
            let e = g.get_background_effect(&s, &self.q, ());
            if let Ok(r) = Region::new(&self.compositeur) {
                r.add(0, 0, i32::MAX, i32::MAX);
                e.set_blur_region(Some(r.wl_region()));
            }
            e
        });
        let calque = self.calques.create_layer_surface(&self.q, s, couche, Some(nom), ecran.as_ref());
        calque.set_anchor(Anchor::all());
        calque.set_exclusive_zone(-1);
        calque.set_keyboard_interactivity(touches);
        calque.commit();
        Surface {
            calque,
            ecran,
            vie: Vie::default(),
            souris: None,
            survol: None,
            entree: None,
            taille: (0, 0),
            echelle: 1.0,
            cadrage,
            effet,
            reserve: None,
            tampons: Vec::new(),
            dus: Vec::new(),
            attente: None,
            a_faire: false,
        }
    }

    /// Bureau d'un écran, ou la roue.
    fn trouver(&self, s: &WlSurface) -> Option<Option<usize>> {
        if self.roue.as_ref().is_some_and(|(r, _)| r.calque.wl_surface() == s) {
            return Some(None);
        }
        self.bureaux.iter().position(|b| b.calque.wl_surface() == s).map(Some)
    }

    fn acces(&mut self, qui: Option<usize>) -> Option<(&mut Surface, Option<Roue>)> {
        match qui {
            Some(i) => self.bureaux.get_mut(i).map(|b| (b, None)),
            None => self.roue.as_mut().map(|(s, r)| (s, Some(*r))),
        }
    }

    fn dessiner(&mut self, qui: Option<usize>) {
        let (Some(scene), peintures) = (self.scene.clone(), Arc::clone(&self.peintures)) else { return };
        let q = self.q.clone();
        let (s, roue) = match qui {
            Some(i) => match self.bureaux.get_mut(i) {
                Some(b) => (b, None),
                None => return,
            },
            None => match &mut self.roue {
                Some((s, r)) => (s, Some(*r)),
                None => return,
            },
        };
        if let Err(e) = s.dessiner(&scene, roue, &peintures, &self.memoire, &q) {
            eprintln!("seda-volets : toile : {e}");
        }
    }

    /// Peint la roue à l'avance, à côté, pour qu'elle s'ouvre sans attendre.
    fn preparer_roue(&self) {
        let Some(scene) = self.scene.clone() else { return };
        let mut tailles: Vec<_> = self.bureaux.iter().filter_map(Surface::pixels).collect();
        tailles.dedup();
        if tailles.is_empty() {
            return;
        }
        let peintures = Arc::clone(&self.peintures);
        std::thread::spawn(move || {
            for (l, h, echelle) in tailles {
                let m = Moment { scene: &scene, roue: Some(Roue { tenue: true, ..Roue::default() }), souris: None, survol: None };
                Vie::default().image(&m, &peintures, &m.cle(l, h, echelle), Instant::now());
            }
        });
    }

    fn souris(&mut self, qui: Option<usize>, ici: Option<Point>, entre: Option<u32>) {
        let scene = self.scene.clone();
        let Some((s, roue)) = self.acces(qui) else { return };
        // Tout se calcule comme si le cercle était au milieu.
        let ici = match (&scene, roue) {
            (Some(m), None) => ici.map(|p| glisser(p, (-m.glisse.0, -m.glisse.1))),
            _ => ici,
        };
        if roue.is_some() {
            if entre.is_some() {
                s.entree = ici;
            }
            match (s.entree, ici) {
                (Some(e), Some(p)) if e.distance(p) < FREMISSEMENT => return,
                _ => s.entree = None,
            }
        }
        s.souris = ici;
        #[allow(clippy::cast_precision_loss)]
        let taille = Size::new(s.taille.0 as f32, s.taille.1 as f32);
        let zone = ici.and_then(|p| match roue {
            Some(r) => zone_roue(taille, p, r.choix.map(|i| (i, scene.as_ref().map_or(0, |s| s.fils[i].branches.len())))),
            None => zone_bureau(taille, p),
        });
        let change = zone != s.survol;
        s.survol = zone;
        if change && roue.is_some() {
            self.dire(Evenement::Roue(Message::Survol(zone)));
        }
        if (change || entre.is_some())
            && let Some((_, Some(forme))) = &self.souris
            && ici.is_some()
        {
            // Le numéro de l'entrée autorise à changer le pointeur : on garde le dernier.
            if let Some(n) = entre.or(self.entree_souris()) {
                forme.set_shape(n, if zone.is_some() { Shape::Pointer } else { Shape::Default });
            }
        }
        // La roue se redessine quand l'appli a tenu compte du choix.
        if roue.is_none() {
            self.dessiner(qui);
        }
    }

    fn entree_souris(&self) -> Option<u32> {
        use sctk::seat::pointer::PointerDataExt;
        let (p, _) = self.souris.as_ref()?;
        p.data::<sctk::seat::pointer::PointerData>()?.pointer_data().latest_enter_serial()
    }

    fn clic(&self, qui: Option<usize>, bouton: u32) {
        let survol = match qui {
            Some(i) => self.bureaux.get(i).and_then(|b| b.survol),
            None => self.roue.as_ref().and_then(|(s, _)| s.survol),
        };
        let message = match (bouton, survol) {
            (BTN_LEFT, z) => Message::Clic(z),
            (BTN_RIGHT, Some(Zone::Fil(i))) => Message::ClicDroit(i),
            _ => return,
        };
        self.dire(if qui.is_some() { Evenement::Bureau(message) } else { Evenement::Roue(message) });
    }
}

impl Surface {
    /// Taille réelle, une fois connue.
    fn pixels(&self) -> Option<(u32, u32, f32)> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = |v: u32| (f64::from(v) * f64::from(self.echelle)).round() as u32;
        let (l, h) = (px(self.taille.0), px(self.taille.1));
        ((1..=16384).contains(&l) && (1..=16384).contains(&h)).then_some((l, h, self.echelle))
    }

    fn dessiner(
        &mut self,
        scene: &Scene,
        roue: Option<Roue>,
        peintures: &Reserve,
        memoire: &Shm,
        q: &QueueHandle<Affichage>,
    ) -> Result<(), Erreur> {
        let Some((l, h, echelle)) = self.pixels() else { return Ok(()) };
        if self.attente.is_some_and(|t| t.elapsed() < PATIENCE) {
            self.a_faire = true;
            return Ok(());
        }
        let m = Moment { scene, roue, souris: self.souris, survol: self.survol };
        let cle = m.cle(l, h, echelle);
        let (refaits, bouge) = self.vie.image(&m, peintures, &cle, Instant::now());
        self.a_faire = bouge;

        // Nouvelle taille : nouvelle mémoire, et tout est à montrer.
        let octets = l as usize * h as usize * 4;
        if self.reserve.as_ref().is_none_or(|(_, t)| *t != (l, h)) {
            self.tampons.clear();
            self.reserve = Some((SlotPool::new(octets * 2, memoire)?, (l, h)));
            self.dus = (0..cle.nombre()).collect();
        }
        for i in refaits {
            for t in &mut self.tampons {
                t.vieux[i as usize] = true;
            }
            if !self.dus.contains(&i) {
                self.dus.push(i);
            }
        }
        if self.dus.is_empty() && !bouge {
            return Ok(());
        }
        let Some((reserve, _)) = &mut self.reserve else { return Ok(()) };
        let surface = self.calque.wl_surface();
        let libre = match self.tampons.iter().position(|t| t.memoire.canvas(reserve).is_some()) {
            Some(i) => Some(i),
            None if self.tampons.len() < 3 => {
                let [l, h] = [l, h].map(i32::try_from);
                let (memoire, _) = reserve.create_buffer(l?, h?, l? * 4, Format::Argb8888)?;
                self.tampons.push(Tampon { memoire, vieux: vec![true; cle.nombre() as usize] });
                Some(self.tampons.len() - 1)
            }
            // Le bureau les garde toutes : l'image partira au prochain tour.
            None => None,
        };
        if let Some(i) = libre {
            let t = &mut self.tampons[i];
            if let Some(vers) = t.memoire.canvas(reserve) {
                for (n, vieux) in (0..).zip(&mut t.vieux) {
                    if std::mem::take(vieux) {
                        self.vie.peintre.livrer(&cle, n, vers);
                    }
                }
            }
            t.memoire.attach_to(surface)?;
            self.dus.sort_unstable();
            for (x, y, l, h) in regrouper(&self.dus, |n| cle.carreau(n)) {
                let [x, y, l, h] = [x, y, l, h].map(|v| i32::try_from(v).unwrap_or(i32::MAX));
                surface.damage_buffer(x, y, l, h);
            }
            self.dus.clear();
            if let Some((v, _)) = &self.cadrage {
                v.set_destination(i32::try_from(self.taille.0)?, i32::try_from(self.taille.1)?);
            }
        } else {
            self.a_faire = true;
        }
        surface.frame(q, surface.clone());
        self.calque.commit();
        self.attente = Some(Instant::now());
        Ok(())
    }
}

type Boite = (u32, u32, u32, u32);

/// Réunit les carreaux voisins d'une même ligne : moins de zones à annoncer.
fn regrouper(carreaux: &[u32], place: impl Fn(u32) -> Boite) -> Vec<Boite> {
    let mut v: Vec<Boite> = Vec::new();
    for (x, y, l, h) in carreaux.iter().map(|n| place(*n)) {
        match v.last_mut() {
            Some(d) if d.1 == y && d.0 + d.2 == x => d.2 += l,
            _ => v.push((x, y, l, h)),
        }
    }
    v
}

/// Touche, sous la forme qu'attend l'appli.
fn traduire(e: &KeyEvent) -> Option<Key> {
    Some(match e.keysym {
        Keysym::Up | Keysym::KP_Up => Key::Named(Named::ArrowUp),
        Keysym::Down | Keysym::KP_Down => Key::Named(Named::ArrowDown),
        Keysym::Left | Keysym::KP_Left => Key::Named(Named::ArrowLeft),
        Keysym::Right | Keysym::KP_Right => Key::Named(Named::ArrowRight),
        Keysym::Return | Keysym::KP_Enter => Key::Named(Named::Enter),
        Keysym::Escape => Key::Named(Named::Escape),
        k => Key::Character(k.key_char().filter(|c| !c.is_control())?.to_string().into()),
    })
}

impl LayerShellHandler for Affichage {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &LayerSurface) {
        match self.trouver(s.wl_surface()) {
            Some(Some(i)) => {
                self.bureaux.remove(i);
            }
            Some(None) => {
                self.roue = None;
                self.dire(Evenement::Quittee);
            }
            None => {}
        }
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        let Some(qui) = self.trouver(s.wl_surface()) else { return };
        if let Some((s, _)) = self.acces(qui) {
            s.taille = c.new_size;
            s.attente = None;
        }
        self.dessiner(qui);
        if qui.is_some() {
            self.preparer_roue();
        }
    }
}

impl CompositorHandler for Affichage {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &WlSurface, echelle: i32) {
        let Some(qui) = self.trouver(s) else { return };
        if let Some((x, _)) = self.acces(qui).filter(|(x, _)| x.cadrage.is_none()) {
            s.set_buffer_scale(echelle);
            #[allow(clippy::cast_precision_loss)]
            let e = echelle.max(1) as f32;
            x.echelle = e;
            x.attente = None;
            self.dessiner(qui);
        }
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &WlSurface, _: u32) {
        let Some(qui) = self.trouver(s) else { return };
        let Some((s, _)) = self.acces(qui) else { return };
        s.attente = None;
        if s.a_faire {
            self.dessiner(qui);
        }
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: Transform) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &WlOutput) {}
}

impl Dispatch<WpFractionalScaleV1, WlSurface> for Affichage {
    fn event(
        a: &mut Self,
        _: &WpFractionalScaleV1,
        e: wp_fractional_scale_v1::Event,
        s: &WlSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wp_fractional_scale_v1::Event::PreferredScale { scale } = e else { return };
        let Some(qui) = a.trouver(s) else { return };
        if let Some((s, _)) = a.acces(qui) {
            #[allow(clippy::cast_precision_loss)]
            let echelle = scale.max(60) as f32 / 120.0;
            s.echelle = echelle;
            s.attente = None;
        }
        a.dessiner(qui);
        if qui.is_some() {
            a.preparer_roue();
        }
    }
}

impl SeatHandler for Affichage {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.sieges
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(&mut self, _: &Connection, q: &QueueHandle<Self>, siege: WlSeat, c: Capability) {
        if c == Capability::Pointer && self.souris.is_none() {
            self.souris = self.sieges.get_pointer(q, &siege).ok().map(|p| {
                let forme = self.formes.as_ref().map(|f| f.get_shape_device(&p, q));
                (p, forme)
            });
        }
        if c == Capability::Keyboard && self.clavier.is_none() {
            self.clavier = self.sieges.get_keyboard(q, &siege, None).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, c: Capability) {
        if c == Capability::Pointer
            && let Some((p, forme)) = self.souris.take()
        {
            if let Some(f) = forme {
                f.destroy();
            }
            p.release();
        }
        if c == Capability::Keyboard
            && let Some(k) = self.clavier.take()
        {
            k.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl PointerHandler for Affichage {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlPointer, evenements: &[PointerEvent]) {
        // Une souris rapide envoie plusieurs positions d'un coup : seule la dernière compte.
        let derniere = evenements.iter().rposition(|e| matches!(e.kind, PointerEventKind::Motion { .. }));
        for (i, e) in evenements.iter().enumerate() {
            let Some(qui) = self.trouver(&e.surface) else { continue };
            #[allow(clippy::cast_possible_truncation)]
            let ici = Point::new(e.position.0 as f32, e.position.1 as f32);
            match e.kind {
                PointerEventKind::Enter { serial } => self.souris(qui, Some(ici), Some(serial)),
                PointerEventKind::Motion { .. } if derniere == Some(i) => self.souris(qui, Some(ici), None),
                PointerEventKind::Leave { .. } => self.souris(qui, None, None),
                PointerEventKind::Press { button, .. } => self.clic(qui, button),
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for Affichage {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, s: &WlSurface, _: u32) {
        if self.trouver(s) == Some(None) {
            self.dire(Evenement::Quittee);
        }
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, e: KeyEvent) {
        if self.roue.is_some()
            && let Some(t) = traduire(&e)
        {
            self.dire(Evenement::Touche(t));
        }
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        m: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        if self.roue.is_some() {
            self.dire(Evenement::Super(m.logo));
        }
    }
}

impl OutputHandler for Affichage {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.ecrans
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.accorder();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, e: WlOutput) {
        self.bureaux.retain(|b| b.ecran.as_ref() != Some(&e));
    }
}

impl ShmHandler for Affichage {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.memoire
    }
}

impl ProvidesRegistryState for Affichage {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registre
    }
    sctk::registry_handlers!(OutputState, SeatState);
}

sctk::delegate_registry!(Affichage);
sctk::delegate_output!(Affichage);
sctk::delegate_seat!(Affichage);
sctk::delegate_pointer!(Affichage);
sctk::delegate_keyboard!(Affichage);
sctk::delegate_compositor!(Affichage);
sctk::delegate_layer!(Affichage);
sctk::delegate_shm!(Affichage);
delegate_noop!(Affichage: WpViewporter);
delegate_noop!(Affichage: WpViewport);
delegate_noop!(Affichage: WpFractionalScaleManagerV1);
delegate_noop!(Affichage: ignore ExtBackgroundEffectManagerV1);
delegate_noop!(Affichage: ExtBackgroundEffectSurfaceV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carreaux_voisins_reunis() {
        // Quatre carreaux par ligne, de 10 de côté.
        let place = |n: u32| (n % 4 * 10, n / 4 * 10, 10, 10);
        assert_eq!(regrouper(&[0, 1, 2, 5, 7], place), [(0, 0, 30, 10), (10, 10, 10, 10), (30, 10, 10, 10)]);
        // La fin d'une ligne et le début de la suivante ne se touchent pas.
        assert_eq!(regrouper(&[3, 4], place).len(), 2);
        assert!(regrouper(&[], place).is_empty());
    }

    #[test]
    fn touches_de_la_roue() {
        let t = |k| traduire(&KeyEvent { time: 0, raw_code: 0, keysym: k, utf8: None });
        assert_eq!(t(Keysym::Left), Some(Key::Named(Named::ArrowLeft)));
        assert_eq!(t(Keysym::KP_Enter), Some(Key::Named(Named::Enter)));
        assert_eq!(t(Keysym::z), Some(Key::Character("z".into())));
        assert_eq!(t(Keysym::space), Some(Key::Character(" ".into())));
        assert_eq!(t(Keysym::Super_L), None);
        assert_eq!(t(Keysym::Tab), None);
    }
}
