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
verifier(len(fonds) == 3, "il faut trois réglages de fond d'écran")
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
for nom in ("COMP", "FILES"):
    verifier(re.search(rf"SEDA_{nom}_COMMIT=[0-9a-f]{{40}}\b", conf), f"commit complet attendu : {nom}")
for p in ("cosmic-comp", "cosmic-files"):
    verifier((RACINE / f"patchs/{p}.patch").stat().st_size > 10_000, f"patch absent : {p}")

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
