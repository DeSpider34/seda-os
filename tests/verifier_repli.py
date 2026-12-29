#!/usr/bin/env python3
"""Bureau, barre et écran de connexion s'ouvrent même si nos versions plantent, manquent ou sont refusées."""
import os
import subprocess
import tempfile
from pathlib import Path

R = Path(__file__).resolve().parent.parent / "rootfs/usr/local"
SECOURS = (R / "libexec/seda-secours").read_text()
SITUATIONS = 0

for nom in ("cosmic-comp", "cosmic-greeter", "cosmic-panel"):
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        (d / "seda").mkdir()
        (d / "bin").mkdir()
        seda, origine, lanceur = d / "seda" / nom, d / "bin" / nom, d / "lanceur"
        secours = d / "secours"
        for p in (seda, origine):
            p.write_text(f'#!/bin/sh\necho "{p.parent.name}:$*:${{COSMIC_SESSION_SOCK:-}}"\n')
            p.chmod(0o755)
        secours.write_text(SECOURS.replace("/usr/local/lib/seda/", f"{d}/seda/").replace("/usr/bin/", f"{d}/bin/"))
        secours.chmod(0o755)
        lanceur.write_text((R / "bin" / nom).read_text().replace("/usr/local/libexec/seda-secours", str(secours)))
        lanceur.chmod(0o755)
        run = d / "run"
        run.mkdir()
        trace = run / f"seda-{nom}"

        def lancer(**env):
            base = {"PATH": os.environ["PATH"], "HOME": str(d), "XDG_RUNTIME_DIR": str(run), "COSMIC_SESSION_SOCK": "7"}
            base |= env
            r = subprocess.run([lanceur, "un argument", "b"], env={k: v for k, v in base.items() if v}, text=True,
                               capture_output=True, timeout=10)
            assert r.returncode == 0, r.stderr
            return r.stdout.strip()

        ok, repli = "seda:un argument b:7", "bin:un argument b:7"
        assert [lancer() for _ in range(5)] == [ok] * 3 + [repli] * 2, "pas de repli après trois arrêts"
        trace.write_text("1000\n1001\n1002\n1003\n")
        assert lancer() == ok, "d'anciens démarrages ne doivent pas compter"
        trace.write_bytes(b"\xff\x00n'importe quoi\n" * 50)
        assert lancer() == ok, "trace illisible"
        trace.write_text("99999999999\n" * 9)
        assert lancer() == ok, "horloge dans le futur"
        trace.unlink()
        assert lancer(XDG_RUNTIME_DIR="") == ok
        assert lancer(HOME="") == ok
        (d / ".config/seda").mkdir(parents=True)
        (d / ".config/seda" / f"{nom}-origine").touch()
        assert lancer() == repli, "choix de la personne ignoré"
        (d / ".config/seda" / f"{nom}-origine").unlink()
        seda.unlink()
        assert lancer() == repli, "compositeur absent"
        SITUATIONS += 9
print(f"repli : {SITUATIONS} situations vérifiées")
