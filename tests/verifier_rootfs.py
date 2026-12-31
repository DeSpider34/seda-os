#!/usr/bin/env python3
"""Contrôle les fichiers livrés : références, droits et syntaxe."""
import re
import stat
import sys
import tomllib
import xml.dom.minidom
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
R = RACINE / "rootfs"
C = R / "usr/local/share/cosmic"
erreurs = []


def verifier(ok, message):
    if not ok:
        erreurs.append(message)


# Chaque fond d'écran cité existe et n'est pas vide.
fonds = [re.search(r'Path\("([^"]+)"\)', f.read_text())[1] for f in C.glob("*Background*/v1/all")]
# Trois pour le bureau, puis un par modèle : huit couleurs, en sombre et en clair.
verifier(len(fonds) == 3 + 16, f"réglages de fond d'écran : {len(fonds)} au lieu de 19")
for f in fonds:
    p = R / f.lstrip("/")
    verifier(p.is_file() and p.stat().st_size > 100_000, f"fond absent : {f}")

# Les parenthèses et guillemets de chaque réglage COSMIC sont équilibrés.
for f in C.glob("*/v*/*"):
    t = f.read_text()
    # Retire textes et commentaires d'un même geste : l'un peut contenir l'autre.
    nu = re.sub(r'"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/', "", t, flags=re.S)
    verifier(t.strip() != "" and '"' not in nu, f"texte invalide : {f}")
    for a, b in ("()", "[]", "{}"):
        verifier(nu.count(a) == nu.count(b), f"« {a}{b} » déséquilibrés : {f}")

# Huit couleurs, chacune avec ses deux fonds et son jeu d'icônes complet.
COULEURS = ("", "-nuit", "-ciel", "-emeraude", "-ambre", "-rose", "-corail", "-graphite")
modele = {p.relative_to(R / "usr/share/icons/Seda") for p in (R / "usr/share/icons/Seda").rglob("*.svg")}
for c in COULEURS:
    for mode in ("sombre", "clair"):
        p = R / f"usr/share/backgrounds/seda/seda-{mode}{c}.jpg"
        verifier(p.is_file() and p.read_bytes()[:3] == b"\xff\xd8\xff", f"fond absent : {p}")
    d = R / f"usr/share/icons/Seda{c}"
    verifier({p.relative_to(d) for p in d.rglob("*.svg")} == modele, f"icônes incomplètes : {d}")
    verifier(f"Name=Seda{c}\n" in (d / "index.theme").read_text(), f"nom du thème : {d}")
palettes = (RACINE / "crates/seda-theme/src/palettes.rs").read_text()
for c in COULEURS[1:]:
    verifier(f'nom: "{c[1:]}"' in palettes, f"couleur absente de palettes.rs : {c}")

# Aucune option qui forcerait un ancien pilote audio, et pas de protection coupée.
for f in [*(R / "etc").rglob("*"), RACINE / "config/seda.conf", RACINE / "build.sh"]:
    if f.is_file() and f.suffix not in (".jpg", ".ttf"):
        t = "\n".join(l for l in f.read_text(errors="replace").splitlines() if not l.lstrip().startswith("#"))
        verifier(not re.search(r"dsp_driver=|dmic_detect=|mitigations=off", t), f"option interdite : {f}")

# Les patchs correspondent aux versions figées.
conf = (RACINE / "config/seda.conf").read_text()
for nom in ("COMP", "FILES", "GREETER", "PANEL", "TERM"):
    verifier(re.search(rf"SEDA_{nom}_COMMIT=[0-9a-f]{{40}}\b", conf), f"commit complet attendu : {nom}")
for p in ("cosmic-comp", "cosmic-files", "cosmic-greeter", "cosmic-panel", "cosmic-term"):
    verifier((RACINE / f"patchs/{p}.patch").stat().st_size > 500, f"patch absent : {p}")

# Icônes : SVG valides, sans script ni lien vers l'extérieur.
icones = [p for d in (R / "usr/share/icons").glob("Seda*") for p in d.rglob("*.svg")]
verifier(len(icones) >= 30, "thème d'icônes incomplet")
for f in icones:
    t = f.read_text()
    xml.dom.minidom.parseString(t)
    verifier("<script" not in t and "href" not in t, f"contenu interdit : {f}")

# Nos applis citées dans le dock ont un lanceur et une icône.
dock = (C / "com.system76.CosmicAppList/v1/favorites").read_text()
for appli in re.findall(r'"(org\.seda\.[^"]+)"', dock):
    verifier((R / f"usr/share/applications/{appli}.desktop").is_file(), f"lanceur absent : {appli}")
    verifier((R / f"usr/share/icons/Seda/scalable/apps/{appli}.svg").is_file(), f"icône absente : {appli}")

# Nos boutons de la barre : un lanceur, une icône, et une cible qui existe.
barre = (C / "com.system76.CosmicPanel.Panel/v1/plugins_wings").read_text()
boutons = re.findall(r'"(org\.seda\.[^"]+)"', barre)
verifier(len(boutons) == 2, "boutons Seda absents de la barre")
for b in boutons:
    f = R / f"usr/share/applications/{b}.desktop"
    verifier(f.is_file(), f"bouton absent : {b}")
    t = f.read_text() if f.is_file() else ""
    cible = re.search(r"^Exec=cosmic-panel-button (\S+)$", t, re.M)
    verifier("X-CosmicApplet=true" in t, f"pas un bouton de barre : {b}")
    verifier(cible and (R / f"usr/share/applications/{cible[1]}.desktop").is_file(), f"cible absente : {b}")
    icone = re.search(r"^Icon=(\S+)$", t, re.M)
    verifier(icone and any((R / "usr/share/icons").rglob(f"{icone[1]}.svg")), f"icône absente : {b}")

# Chaque appli Seda a une icône, et lance un programme que l'on livre.
livres = set(re.search(r"^PROGRAMMES=\((.+)\)", (RACINE / "scripts/paquets.sh").read_text(), re.M)[1].split())
# Oublier un programme ici arrête la publication, une fois tout compilé.
compiles = set(re.findall(r"-p (seda[\w-]*)", (RACINE / "Makefile").read_text().split("\nrust:")[1].split("\n\n")[0]))
image = set(re.search(r"^PROGRAMMES=\((.+)\)", (RACINE / "build.sh").read_text(), re.M)[1].split())
for nom, liste in (("Makefile", compiles), ("build.sh", image)):
    if liste != livres:
        sys.exit(f"{nom} et scripts/paquets.sh : programmes différents : {sorted(liste ^ livres)}")
for f in (R / "usr/share/applications").glob("org.seda.*.desktop"):
    t = f.read_text()
    icone = re.search(r"^Icon=(\S+)$", t, re.M)
    verifier(icone and (not icone[1].startswith("org.seda") or any((R / "usr/share/icons").rglob(f"{icone[1]}.svg"))), f"icône absente : {f.name}")
    programme = re.search(r"^Exec=(\S+)", t, re.M)[1]
    verifier(programme.startswith("seda") is False or programme in livres, f"programme absent : {f.name}")

# Les PC déjà installés reçoivent les mêmes outils que l'ISO.
paquet = (RACINE / "paquets/seda-bureau.control").read_text()
verifier("#" not in paquet, "un paquet n'accepte pas de commentaire")
demandes = set(re.findall(r"[a-z0-9][a-z0-9+.-]+", re.search(r"^Depends:(.*?)^Description:", paquet, re.M | re.S)[1]))
for o in (RACINE / "config/packages/outils.list").read_text().splitlines():
    verifier(not o or o.startswith("#") or o in demandes, f"outil oublié dans la mise à jour : {o}")

# Bulle : chaque modèle cité existe, et le service de Sentinelle est activé.
prison = (RACINE / "crates/seda-bulle/src/prison.rs").read_text()
for modele in re.findall(r'\("([\w.]+)", "(?:profil/|\.bashrc)', prison):
    verifier((R / "usr/share/seda/bulle" / modele).is_file(), f"modèle absent : {modele}")
verifier("seda-sentinelle.service" in (RACINE / "paquets/seda-bureau.postinst").read_text(), "Sentinelle jamais lancée")

# Les services de session activés à l'installation existent et leur programme aussi.
installe = (RACINE / "paquets/seda-bureau.postinst").read_text().replace("\\\n", " ")
for unite in re.search(r"--global enable ([^>]+)", installe)[1].split():
    f = R / "etc/systemd/user" / unite
    verifier(f.is_file(), f"service absent : {unite}")
    if f.is_file() and unite.endswith(".timer"):
        verifier(f.with_suffix(".service").is_file(), f"minuterie sans service : {unite}")
    elif f.is_file():
        verifier("WantedBy=" in f.read_text(), f"service jamais lancé : {unite}")

# Polices citées par le thème.
verifier(len(list((R / "usr/share/fonts/truetype/figtree").glob("*.ttf"))) == 4, "police Figtree incomplète")
verifier((R / "usr/share/fonts/truetype/figtree/OFL.txt").is_file(), "licence de Figtree absente")

tomllib.loads((R / "etc/seda/gestes.toml").read_text())

# Aucun fichier modifiable par tous, ni programme privilégié, ni lien sortant.
for f in R.rglob("*"):
    m = f.lstat().st_mode
    verifier(not f.is_symlink(), f"lien inattendu : {f}")
    verifier(not m & stat.S_IWOTH, f"modifiable par tous : {f}")
    verifier(not m & (stat.S_ISUID | stat.S_ISGID), f"privilèges : {f}")

if erreurs:
    sys.exit("\n".join(erreurs))
print(f"rootfs : {len(icones)} icônes et {len(list(C.glob('*/v*/*')))} réglages vérifiés")
