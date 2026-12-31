#!/usr/bin/env python3
"""Ouvre un vrai zsh avec les réglages de Seda et tape dedans, comme une personne."""
import os
import pty
import re
import select
import shutil
import sys
import tempfile
import time
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
RC = RACINE / "rootfs/etc/seda/zshrc"
BESOINS = ["/usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh",
           "/usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh"]
if not shutil.which("zsh") or not all(Path(b).is_file() for b in BESOINS):
    print("zsh ou ses extensions absents ici : essai ignoré")
    sys.exit(0)

maison = Path(tempfile.mkdtemp(prefix="seda-zsh-"))
(maison / ".zshrc").write_text(f"source {RC}\n")
(maison / ".zsh_history").write_text(": 1700000000:0;echo suggestion-acceptee-ok\n")
(maison / "dossier-unique").mkdir()
erreurs = []


class Shell:
    def __init__(self):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(maison)
            os.execve(shutil.which("zsh"), ["zsh", "-i"], {
                "HOME": str(maison), "TERM": "xterm-256color", "PATH": os.environ["PATH"], "LANG": "C.UTF-8"})

    def lire(self, duree=0.7):
        sortie, fin = b"", time.time() + duree
        while time.time() < fin:
            if select.select([self.fd], [], [], 0.02)[0]:
                try:
                    sortie += os.read(self.fd, 65536)
                except OSError:
                    break
        return sortie.decode(errors="replace")

    def attendre(self, motif, limite=10):
        sortie, debut = "", time.time()
        while motif not in sortie and time.time() - debut < limite:
            sortie += self.lire(0.03)
        return sortie

    def taper(self, texte, duree=0.7):
        sortie = ""
        for c in texte:
            os.write(self.fd, c.encode())
            sortie += self.lire(0.03)
        return sortie + self.lire(duree)

    def fermer(self):
        """Quitte proprement, ou de force au bout de quelques secondes."""
        self.taper("\x03", 0.3)
        self.taper(" exit\r", 0.1)
        limite = time.time() + 5
        while time.time() < limite:
            # Terminal déjà fermé : lire() revient aussitôt, il faut quand même patienter.
            self.lire(0.02)
            time.sleep(0.02)
            if os.waitpid(self.pid, os.WNOHANG)[0]:
                return True
        os.kill(self.pid, 9)
        os.waitpid(self.pid, 0)
        return False


def verifier(ok, message, detail=""):
    if not ok:
        erreurs.append(f"{message}\n    {detail!r}")


def nu(texte):
    return re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", texte)


s = Shell()
accueil = s.attendre("❯")
verifier("❯" in accueil, "l'invite ne s'affiche pas", accueil)
verifier("not found" not in accueil and "zshrc:" not in accueil, "erreur au démarrage", accueil)
s.lire()

o = s.taper("printf")
verifier("\x1b[32m" in o, "commande existante : pas en vert", o)
s.taper("\x15")
o = s.taper("commandequinexistepas")
verifier("\x1b[31m" in o or "\x1b[1;31m" in o, "commande inconnue : pas en rouge", o)
s.taper("\x15")

o = s.taper("echo sugg", 1.2)
verifier("estion-acceptee-ok" in nu(o), "suggestion absente", o)
s.taper("\t")
o = s.taper("\r", 1)
verifier("\nsuggestion-acceptee-ok" in nu(o).replace("\r", ""), "Tab n'accepte pas la suggestion", o)

s.taper("cd dossier-u", 0.8)
s.taper("\t", 0.8)
o = s.taper("\r", 1) + s.taper("pwd\r", 1)
verifier("/dossier-unique" in o, "Tab ne complète plus les noms", o)

o = s.taper("false\r", 1)
verifier("✘ 1" in nu(o), "l'erreur n'apparaît pas dans l'invite", o)

s.taper(" echo motdepasse-secret\r", 0.8)
verifier(s.fermer(), "zsh ne se ferme pas")
verifier("motdepasse-secret" not in (maison / ".zsh_history").read_text(),
         "une commande précédée d'une espace est enregistrée")

debut = time.time()
s = Shell()
s.attendre("❯")
duree = time.time() - debut
s.fermer()
verifier(duree < 1.5, f"démarrage trop lent : {duree:.2f} s")

shutil.rmtree(maison, ignore_errors=True)
if erreurs:
    sys.exit("zsh :\n" + "\n".join(erreurs))
print(f"zsh : couleurs, suggestion, complétion et historique vérifiés (démarrage en {duree * 1000:.0f} ms)")
