#!/usr/bin/env python3
"""Contrôle la documentation : images et liens locaux présents, version à jour."""
import re
import sys
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
erreurs = []
PAGES = [RACINE / "README.md", RACINE / "CHANGELOG.md", RACINE / "SECURITY.md", *sorted((RACINE / "docs").glob("*.md"))]

citees = set()
for page in PAGES:
    texte = re.sub(r"```.*?```", "", page.read_text(encoding="utf-8"), flags=re.S)
    cibles = re.findall(r"\]\(([^)#\s]+)", texte) + re.findall(r'src="([^"]+)"', texte)
    for cible in cibles:
        if re.match(r"[a-z]+:", cible) or cible.endswith("/releases"):
            continue
        f = (page.parent / cible).resolve()
        citees.add(f)
        if not f.is_file():
            erreurs.append(f"{page.name} : {cible} introuvable")

for image in (RACINE / "docs/images").rglob("*.*"):
    if image.resolve() not in citees:
        erreurs.append(f"image jamais citée : {image.relative_to(RACINE)}")
    if image.stat().st_size > 400_000:
        erreurs.append(f"image trop lourde : {image.name}")

version = re.search(r"SEDA_VERSION:=([\d.]+)", (RACINE / "config/seda.conf").read_text())[1]
if f"## {version}\n" not in (RACINE / "CHANGELOG.md").read_text():
    erreurs.append(f"la version {version} n'est pas dans CHANGELOG.md")
for page in ["README.md", "docs/installation.md", "docs/developpement.md"]:
    if version not in (RACINE / page).read_text():
        erreurs.append(f"{page} ne parle pas de la version {version}")

print("\n".join(erreurs) if erreurs else "Documentation : tout est bon.")
sys.exit(bool(erreurs))
