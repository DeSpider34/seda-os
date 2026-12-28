#!/usr/bin/env python3
"""Dépôt de mises à jour : signature, refus des paquets modifiés, clé privée jamais publiée."""
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
outils = ("gpg", "gpgv", "dpkg-deb", "dpkg-scanpackages", "apt-ftparchive", "git")
if manque := [o for o in outils if not shutil.which(o)]:
    raise SystemExit(f"il manque {', '.join(manque)} : sudo make deps")

with tempfile.TemporaryDirectory() as d:
    d = Path(d)
    projet = d / "projet"
    (projet / "scripts").mkdir(parents=True)
    (projet / "config").mkdir()
    shutil.copy(RACINE / "scripts/depot.sh", projet / "scripts/")
    shutil.copy(RACINE / "config/seda.conf", projet / "config/")
    env = os.environ | {"SEDA_ESSAI": "1", "HOME": str(d), "SEDA_WORK": str(d / "work"),
                        "SEDA_CLE_DOSSIER": str(d / "cle"), "SEDA_DEPOT_DOSSIER": str(d / "work/depot"), "SEDA_DEPOT_GIT": str(d / "absent.git"), "LC_ALL": "C.UTF-8"}
    env.pop("GNUPGHOME", None)

    def depot(action, attendu=0, **plus):
        r = subprocess.run([projet / "scripts/depot.sh", action], env=env | plus, capture_output=True, text=True, timeout=60)
        assert r.returncode == attendu, r.stdout + r.stderr
        return r.stdout + r.stderr

    def paquet(version, contenu="a"):
        p = d / "p"
        shutil.rmtree(p, ignore_errors=True)
        shutil.rmtree(d / "work/paquets", ignore_errors=True)
        (p / "DEBIAN").mkdir(parents=True)
        (d / "work/paquets").mkdir(parents=True)
        (p / "contenu").write_text(contenu)
        (p / "DEBIAN/control").write_text(
            f"Package: seda-theme\nVersion: {version}\nArchitecture: all\nMaintainer: essai <a@b.c>\nDescription: essai\n")
        subprocess.run(["dpkg-deb", "--root-owner-group", "-b", p, d / "work/paquets"], check=True, capture_output=True)

    assert "pas de clé" in depot("publier", 1)
    depot("cle")
    assert "existe déjà" in depot("cle", 1), "une clé n'est jamais remplacée"
    assert (d / "cle").stat().st_mode & 0o077 == 0, "clé privée lisible par d'autres"
    publique = projet / "config/depot/seda-depot.gpg"
    assert b"PRIVATE" not in publique.read_bytes() and publique.stat().st_size < 2000

    paquet("0.4")
    depot("publier")
    D = d / "work/depot"
    inrelease = D / "dists/stable/InRelease"
    subprocess.run(["gpgv", "--keyring", publique, inrelease], check=True, capture_output=True)
    paquets = (D / "dists/stable/main/binary-amd64/Packages").read_text()
    assert "SHA256:" in paquets and "Filename: pool/seda-theme_0.4_all.deb" in paquets
    assert "Origin: Seda OS" in inrelease.read_text()

    # Un seul octet changé après signature : refusé.
    faux = d / "faux"
    faux.write_text(inrelease.read_text().replace("Origin: Seda OS", "Origin: Seda 0S"))
    assert subprocess.run(["gpgv", "--keyring", publique, faux], capture_output=True).returncode != 0

    assert "Rien de nouveau" not in depot("publier"), "Release change de date à chaque fois"
    paquet("0.4", "autre contenu")
    assert "Augmente SEDA_VERSION" in depot("publier", 1)
    for v in ("0.5", "0.10", "0.6"):
        paquet(v)
        depot("publier")
    assert sorted(p.name for p in (D / "pool").iterdir()) == ["seda-theme_0.10_all.deb", "seda-theme_0.6_all.deb"]
    n = subprocess.run(["git", "-C", D, "rev-list", "--count", "HEAD"], capture_output=True, text=True, check=True).stdout
    assert n.strip() == "1", "l'historique ne grossit pas"
    for f in D.rglob("*"):
        assert not f.is_file() or b"PRIVATE KEY" not in f.read_bytes(), f
print("dépôt : signature, contenus figés et clé privée vérifiés")
