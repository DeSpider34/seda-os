#!/usr/bin/env python3
"""Dessine le thème d'icônes Seda. Ce qui n'y est pas vient du thème Cosmic."""
import re
import shutil
from pathlib import Path

from couleurs import COULEURS, tons

ICI = Path(__file__).parent
ICONES = ICI.parent / "rootfs/usr/share/icons"
TOILE = re.search(r' d="([^"]+)"', (ICI / "logo.svg").read_text())[1]

G = {
    "dossier": "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    "web": "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c4 4 4 14 0 18M12 3c-4 4-4 14 0 18",
    "term": "M5 8l4 4-4 4M12 16h7",
    "note": "M4 20l1-4L16 5l3 3L8 19z",
    "sac": "M5 8h14l-1 12H6zM9 8a3 3 0 0 1 6 0",
    "reglages": "M4 8h9M17 8h3M4 16h3M11 16h9M15 5.5v5M9 13.5v5",
    "maison": "M4 11l8-7 8 7v8a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z",
    "image": "M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1M4 16l5-5 4 4 3-3 4 4",
    "tele": "M12 4v11M7 11l5 5 5-5M5 20h14",
    "doc": "M6 3h8l4 4v14H6zM14 3v4h4",
    "son": "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0M19 16a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0",
    "video": "M4 6h11v12H4zM15 11l5-3v8l-5-3",
    "lecture": "M8 5l11 7-11 7z",
    "pouls": "M3 13h4l3-8 4 14 3-6h4",
    "gens": "M9 11a3 3 0 1 0 0-6a3 3 0 0 0 0 6M3 19c0-7 12-7 12 0M16 5.5a3 3 0 0 1 0 5.5M17.5 14c2.500.7 3.500 2.500 3.500 5",
    "calque": "M12 4l8 4-8 4-8-4zM4 12l8 4 8-4M4 16l8 4 8-4",
    "ecran": "M4 5h16v11H4zM9 20h6M12 16v4",
    "maj": "M20 11a8 8 0 0 0-14.500-4L4 8.500M4 4v4.500h4.500M4 13a8 8 0 0 0 14.500 4L20 15.500M20 20v-4.500h-4.500",
    "disque": "M12 4v9M8 9.500l4 4 4-4M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3",
    "coffre": "M6 4h12a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2M7 19v1.500M17 19v1.500M12 8a3.500 3.500 0 1 0 0 7a3.500 3.500 0 0 0 0-7M12 8v1.800M14.500 14l-1.300-1.300M9.500 14l1.300-1.300",
    "bouclier": "M12 3l7 3v5c0 5-3 8-7 10c-4-2-7-5-7-10V6zM8.700 11.800l2.400 2.400 4.300-4.600",
    "bulle": "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M7.500 11.500a5 5 0 0 1 4-4.500",
    "oeil": "M2.500 12c3-5 6-7 9.500-7s6.500 2 9.500 7c-3 5-6 7-9.500 7s-6.500-2-9.500-7M12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6",
    "fiole": "M9 3h6M10 3v6l-5.500 9a2 2 0 0 0 1.700 3h11.600a2 2 0 0 0 1.700-3L14 9V3M7.500 15h9",
    "etoile": "M12 4l2.300 5.300 5.700.500-4.300 3.800 1.300 5.600-5-3-5 3 1.300-5.600L4 9.800l5.700-.500z",
    "palette": "M12 3a9 9 0 1 0 0 18c2 0 1.500-2 1-3c-.500-1.500.500-2.500 2-2.500h2.500A3.500 3.500 0 0 0 21 12a9 9 0 0 0-9-9M7.500 12h.01M9.500 8h.01M14.500 8h.01",
}
SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {v} {v}">{c}</svg>\n'
TRAIT = 'fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"'


def glyphe(nom, couleur, x, y, echelle, w=1.8):
    return (f'<g transform="translate({x} {y}) scale({echelle})" {TRAIT.format(c=couleur, w=w)}>'
            f'<path d="{G[nom]}"/></g>')


def dossier(t, nom=None):
    c = ('<path d="M4 15a6 6 0 0 1 6-6h12c2.500 0 4 .8 5.500 2.300L31 15h23a6 6 0 0 1 6 6v28a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z" fill="{dos}"/>'
         '<path d="M4 26a6 6 0 0 1 6-6h44a6 6 0 0 1 6 6v23a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z" fill="{face}"/>'
         '<path d="M10 20h44a6 6 0 0 1 6 6v1a6 6 0 0 0-6-6H10a6 6 0 0 0-6 6v-1a6 6 0 0 1 6-6z" fill="{clair}"/>')
    for cle in ("dos", "face", "clair"):
        c = c.replace("{" + cle + "}", t[cle])
    if nom:
        c += glyphe(nom, t["encre"], 21, 26.5, 0.92, 2.1)
    return SVG.format(v=64, c=c)


def appli(nom, fond, encre):
    return SVG.format(v=64, c=f'<rect x="4" y="4" width="56" height="56" rx="17" fill="{fond}"/>'
                      + glyphe(nom, encre, 17.6, 17.6, 1.2, 1.9))


def corbeille(t, pleine):
    c = f'<path d="M14 20h36l-3 34a5 5 0 0 1-5 4.500H22a5 5 0 0 1-5-4.500z" fill="{t["face"]}"/>'
    if pleine:
        c += f'<path d="M19 19l5-9 9 4 8-5 5 10z" fill="{t["pale"]}"/>'
    c += (f'<rect x="10" y="15" width="44" height="8" rx="4" fill="{t["dos"]}"/>'
          '<path d="M26 31v18M38 31v18" ' + TRAIT.format(c=t["encre"], w=3) + '/>')
    return SVG.format(v=64, c=c)


def main():
    for couleur, *_ in COULEURS:
        dessiner(couleur, tons(couleur))


def dessiner(couleur, t):
    nom_theme = "Seda" if couleur == "violet" else f"Seda-{couleur}"
    parents = "Cosmic,Pop,Adwaita,hicolor" if couleur == "violet" else "Seda,Cosmic,Pop,Adwaita,hicolor"
    THEME = ICONES / nom_theme
    shutil.rmtree(THEME, ignore_errors=True)
    lieux, applis = THEME / "scalable/places", THEME / "scalable/apps"
    lieux.mkdir(parents=True)
    applis.mkdir(parents=True)
    for noms, glyphes in (
        ("folder inode-directory folder-open folder-visiting folder-drag-accept", None),
        ("folder-documents", "doc"), ("folder-pictures", "image"), ("folder-music", "son"),
        ("folder-videos", "video"), ("folder-download folder-downloads", "tele"),
        ("folder-publicshare", "gens"), ("folder-templates", "calque"),
        ("user-home folder-home", "maison"), ("user-desktop", "ecran"), ("folder-remote", "web")):
        for n in noms.split():
            (lieux / f"{n}.svg").write_text(dossier(t, glyphes))
    (lieux / "user-trash.svg").write_text(corbeille(t, False))
    (lieux / "user-trash-full.svg").write_text(corbeille(t, True))
    for nom, g, fond, encre in (
        ("com.system76.CosmicFiles", "dossier", t["face"], t["nuit"]),
        ("com.system76.CosmicTerm", "term", t["nuit"], t["clair"]),
        ("com.system76.CosmicEdit", "note", t["dos"], t["pale"]),
        ("com.system76.CosmicStore", "sac", t["vif"], "#FFFFFF"),
        ("com.system76.CosmicSettings", "reglages", t["gris"], t["pale"]),
        ("com.system76.CosmicPlayer", "lecture", t["clair"], t["encre"]),
        ("com.system76.CosmicViewer", "image", t["pale"], t["dos"]),
        ("com.system76.CosmicMonitor", "pouls", "#D3F0E6", "#0F5A45"),
        ("org.seda.Apparence", "palette", t["pale"], t["accent_clair"]),
        ("org.seda.MisesAJour", "maj", t["face"], t["encre"]),
        ("org.seda.Securite", "bouclier", t["vif"], "#FFFFFF"),
        ("org.seda.Bulle", "bulle", t["clair"], t["encre"]),
        ("org.seda.Sentinelle", "oeil", t["face"], t["encre"]),
        ("org.seda.Labo", "fiole", t["nuit"], t["clair"]),
        ("org.seda.Sauvegarde", "coffre", t["vif"], "#FFFFFF"),
        ("org.seda.Sites", "web", t["pale"], t["accent_clair"]),
        ("org.seda.Installer", "disque", t["clair"], t["encre"]),
        ("org.seda.Accueil", "etoile", t["pale"], t["accent_clair"])):
        (applis / f"{nom}.svg").write_text(appli(g, fond, encre))
    web = f'<path transform="translate(2 2) scale(.234)" d="{TOILE}" ' + TRAIT.format(c=t["face"], w=13) + '/>'
    for n in ("com.system76.CosmicPanelAppButton", "com.system76.CosmicAppLibrary", "start-here", "seda-logo"):
        (applis / f"{n}.svg").write_text(SVG.format(v=64, c=web))
    (THEME / "index.theme").write_text(
        f"[Icon Theme]\nName={nom_theme}\nComment=Icônes de Seda OS\nInherits={parents}\n"
        "Directories=scalable/places,scalable/apps\n\n"
        "[scalable/places]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Places\n\n"
        "[scalable/apps]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Applications\n")


main()
