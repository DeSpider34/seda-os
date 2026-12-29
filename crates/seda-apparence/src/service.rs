//! Demandes à systemd. Le mot de passe, s'il en faut un, est demandé par le bureau.

use tokio::process::Command;

/// # Errors
/// Message prêt à afficher.
pub async fn systemctl(arguments: &[&str]) -> Result<(), String> {
    let s = Command::new("/usr/bin/systemctl")
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .kill_on_drop(false)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if s.status.success() {
        return Ok(());
    }
    let e = String::from_utf8_lossy(&s.stderr);
    Err(if e.contains("ccess denied") || e.contains("uthentication") {
        "Demande annulée ou mot de passe refusé.".into()
    } else {
        e.lines().next().unwrap_or("Le service ne répond pas.").chars().take(200).collect()
    })
}
