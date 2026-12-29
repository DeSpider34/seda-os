//! Accès à l'écran pour la bulle. Le bureau lui ouvre une entrée à part, marquée
//! « isolée » : une appli qui passe par là ne peut ni filmer l'écran, ni lire le
//! presse-papiers en douce, ni dessiner par-dessus les autres, ni taper à ta place.

use rustix::io::{FdFlags, fcntl_setfd};
use rustix::pipe::{PipeFlags, pipe_with};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixListener;
use std::path::Path;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::security_context::v1::client::wp_security_context_manager_v1::WpSecurityContextManagerV1;
use wayland_protocols::wp::security_context::v1::client::wp_security_context_v1::WpSecurityContextV1;

struct Etat;

impl Dispatch<WlRegistry, GlobalListContents> for Etat {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Etat: WpSecurityContextManagerV1);
delegate_noop!(Etat: WpSecurityContextV1);

/// L'entrée reste ouverte tant que cet objet existe.
pub struct Entree(#[allow(dead_code)] OwnedFd);

/// Ouvre l'entrée isolée au chemin donné.
///
/// # Errors
/// Si le bureau ne sait pas isoler une appli : on préfère alors ne rien ouvrir.
pub fn ouvrir(prise: &Path, instance: &str) -> Result<Entree, String> {
    let refus = |e: &dyn std::fmt::Display| format!("Le bureau n'a pas ouvert d'accès isolé à l'écran : {e}");
    let connexion = Connection::connect_to_env().map_err(|e| refus(&e))?;
    let (globaux, mut file) = registry_queue_init::<Etat>(&connexion).map_err(|e| refus(&e))?;
    let q = file.handle();
    let gerant: WpSecurityContextManagerV1 = globaux.bind(&q, 1..=1, ()).map_err(|e| refus(&e))?;
    let ecoute = UnixListener::bind(prise).map_err(|e| refus(&e))?;
    // Quand notre bout se ferme, le bureau n'accepte plus personne par cette entrée.
    let (leur, notre) = pipe_with(PipeFlags::CLOEXEC).map_err(|e| refus(&e))?;
    let contexte = gerant.create_listener(ecoute.as_fd(), leur.as_fd(), &q, ());
    contexte.set_sandbox_engine("org.seda.Bulle".into());
    contexte.set_app_id("org.seda.DansBulle".into());
    contexte.set_instance_id(instance.into());
    contexte.commit();
    contexte.destroy();
    file.roundtrip(&mut Etat).map_err(|e| refus(&e))?;
    Ok(Entree(notre))
}

/// Tuyau dont un bout sera donné à un programme lancé ensuite.
///
/// # Errors
/// Si le système refuse d'en créer un.
pub fn tuyau() -> std::io::Result<(OwnedFd, OwnedFd)> {
    Ok(pipe_with(PipeFlags::CLOEXEC)?)
}

/// Laisse ce bout passer au prochain programme lancé.
///
/// # Errors
/// Si le système refuse.
pub fn transmettre(bout: &OwnedFd) -> std::io::Result<()> {
    Ok(fcntl_setfd(bout, FdFlags::empty())?)
}
