#!/usr/bin/env python3
"""Les huit couleurs de Seda OS : une seule source pour le thème, les fonds et les icônes.

Chaque teinte est réglée en OKLCH, un espace où deux couleurs de même clarté
paraissent vraiment aussi claires à l'œil. Lancé seul, ce programme écrit
crates/seda-theme/src/palettes.rs.
"""
from math import cos, radians, sin
from pathlib import Path

# nom, titre, accent sombre, accent clair, teinte OKLCH, force de la couleur (0 = gris)
COULEURS = [
    ("violet", "Violet", "#B79CFF", "#633FD0", 296, 1.0),
    ("nuit", "Bleu nuit", "#8FB0FF", "#2450C0", 264, 1.0),
    ("ciel", "Bleu ciel", "#74CEFF", "#07679A", 236, 0.9),
    ("emeraude", "Émeraude", "#63E0AF", "#0A6E4E", 164, 0.8),
    ("ambre", "Ambre", "#F7C552", "#805300", 82, 0.8),
    ("rose", "Rose", "#FF9DCB", "#AE2370", 352, 1.0),
    ("corail", "Corail", "#FF9F86", "#B23A1C", 36, 0.95),
    ("graphite", "Graphite", "#C8C9D6", "#474A5C", 280, 0.12),
]


def oklch(l, c, h):
    """Couleur « #RRVVBB » ; la saturation baisse si l'écran ne sait pas l'afficher."""
    while True:
        a, b = c * cos(radians(h)), c * sin(radians(h))
        lms = ((l + 0.3963377774 * a + 0.2158037573 * b) ** 3,
               (l - 0.1055613458 * a - 0.0638541728 * b) ** 3,
               (l - 0.0894841775 * a - 1.2914855480 * b) ** 3)
        rvb = (4.0767416621 * lms[0] - 3.3077115913 * lms[1] + 0.2309699292 * lms[2],
               -1.2684380046 * lms[0] + 2.6097574011 * lms[1] - 0.3413193965 * lms[2],
               -0.0041960863 * lms[0] - 0.7034186147 * lms[1] + 1.7076147010 * lms[2])
        if c <= 0 or all(-1e-4 <= v <= 1.0001 for v in rvb):
            break
        c -= 0.002
    sortie = []
    for v in rvb:
        v = min(max(v, 0), 1)
        v = 12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055
        sortie.append(round(v * 255))
    return "#%02X%02X%02X" % tuple(sortie)


def tons(nom):
    """Toutes les nuances tirées d'une couleur."""
    _, titre, sombre, clair, h, f = next(c for c in COULEURS if c[0] == nom)
    # Le jaune paraît sale quand il est foncé : on l'éclaircit.
    j = .09 if nom == "ambre" else 0
    t = {
        "titre": titre, "accent_sombre": sombre, "accent_clair": clair,
        "fond_sombre": oklch(.180, .022 * f, h), "surface_sombre": oklch(.222, .028 * f, h),
        "fond_clair": oklch(.962, .016 * f, h), "surface_claire": "#FFFFFF",
        # Icônes, du plus foncé au plus clair
        "encre": oklch(.33, .14 * f, h), "dos": oklch(.50 + j, .17 * f, h), "vif": oklch(.60 + j, .17 * f, h),
        "face": oklch(.70 + j, .15 * f, h), "clair": oklch(.85 + j / 2, .08 * f, h), "pale": oklch(.94, .03 * f, h),
        "nuit": oklch(.25, .06 * f, h), "gris": oklch(.41, .035 * f, h),
        # Terminal
        "texte": oklch(.945, .018 * f, h), "discret": oklch(.66, .045 * f, h),
        "term_sombre": oklch(.170, .020 * f, h), "term_clair": oklch(.255, .050 * f, h),
        # Fonds d'écran
        "soie_nuit": [(0, oklch(.13, .012 * f, h)), (.25, oklch(.21, .055 * f, h)), (.5, oklch(.36 + j / 2, .12 * f, h)),
                      (.72, oklch(.54 + j, .18 * f, h)), (.9, oklch(.76 + j, .14 * f, h)), (1, oklch(.94, .04 * f, h))],
        "soie_aube": [(0, oklch(.70 + j, .10 * f, h)), (.3, oklch(.80 + j / 2, .075 * f, h)), (.55, oklch(.88, .048 * f, h)),
                      (.8, oklch(.95, .02 * f, h)), (1, "#FFFFFF")],
    }
    if nom == "violet":  # couleur d'origine, validée à la main
        t |= {"fond_sombre": "#110F19", "surface_sombre": "#1B1826", "fond_clair": "#F4F0FD",
              "encre": "#3B2585", "dos": "#6B4BD0", "vif": "#8468E8", "face": "#A488F5", "clair": "#D3C4FF",
              "pale": "#ECE4FF", "nuit": "#211A38", "gris": "#4A4460", "texte": "#EFEAFB", "discret": "#8E84A8",
              "term_sombre": "#0F0D18", "term_clair": "#211A38",
              "soie_nuit": [(0, "#07060C"), (.25, "#150F2B"), (.5, "#36236F"), (.72, "#6B49C9"), (.9, "#B79CFF"), (1, "#EFE6FF")],
              "soie_aube": [(0, "#A893D8"), (.3, "#C5B5EA"), (.55, "#DDD2F5"), (.8, "#F1EBFB"), (1, "#FFFFFF")]}
    return t


def main():
    rs = ["//! Fichier généré par branding/couleurs.py : ne pas modifier à la main.\n",
          "use crate::Palette;\n",
          f"pub const PALETTES: [Palette; {len(COULEURS)}] = ["]
    champs = ("accent_sombre", "fond_sombre", "surface_sombre", "accent_clair", "fond_clair", "surface_claire",
              "texte", "discret", "term_sombre", "term_clair", "dos", "nuit")
    for nom, titre, *_ in COULEURS:
        t = tons(nom)
        rs.append("    Palette {")
        rs.append(f'        nom: "{nom}",\n        titre: "{titre}",')
        rs += [f"        {c}: 0x00{t[c][1:3]}_{t[c][3:]}," for c in champs]
        rs.append("    },")
    rs.append("];\n")
    (Path(__file__).parent.parent / "crates/seda-theme/src/palettes.rs").write_text("\n".join(rs))


if __name__ == "__main__":
    main()
