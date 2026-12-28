#!/usr/bin/env python3
"""Dessine le logo de Seda OS. Icônes : icones.py. Fonds d'écran : soie.py."""
import math
from pathlib import Path

ICI = Path(__file__).parent


def toile(cx, cy, r, n=8, anneaux=3, creux=0.86):
    """Toile minimaliste : n rayons et des anneaux légèrement creusés."""
    d = []
    pts = lambda k: [
        (cx + k * r * math.cos(2 * math.pi * i / n - math.pi / 2),
         cy + k * r * math.sin(2 * math.pi * i / n - math.pi / 2)) for i in range(n)]
    for x, y in pts(1):
        d.append(f"M{cx:.1f} {cy:.1f}L{x:.1f} {y:.1f}")
    for a in range(1, anneaux + 1):
        k = a / (anneaux + 0.35)
        p = pts(k)
        s = f"M{p[0][0]:.1f} {p[0][1]:.1f}"
        for i in range(n):
            x, y = p[(i + 1) % n]
            ang = 2 * math.pi * (i + 0.5) / n - math.pi / 2
            q = k * r * creux * math.cos(math.pi / n)
            s += f"Q{cx + q * math.cos(ang):.1f} {cy + q * math.sin(ang):.1f} {x:.1f} {y:.1f}"
        d.append(s + "Z")
    return "".join(d)


def logo(couleur, fichier):
    (ICI / fichier).write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">'
        f'<path d="{toile(128, 128, 116, 8, 2)}" fill="none" stroke="{couleur}" '
        f'stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/></svg>\n')


logo("#B79CFF", "logo.svg")
