#!/usr/bin/env python3
"""Ajoute les raccourcis Seda aux raccourcis par défaut de COSMIC.

Usage : raccourcis.py <keybindings.ron de cosmic-comp> > defaults
S'arrête si un raccourci Seda en écrase un autre sans que ce soit voulu.
"""
import re
import sys

S, MAJ, CTRL = "Super", "Shift", "Ctrl"
SEDA = {
    # Lancer
    ((S,), "space"): "System(Launcher)",
    ((S, MAJ), "space"): "System(InputSourceSwitch)",
    ((S,), "Return"): "System(Terminal)",
    # À gauche du 1 : « ² » en AZERTY, « ` » ailleurs.
    ((S,), "twosuperior"): 'Spawn("cosmic-term --rideau")',
    ((S,), "grave"): 'Spawn("cosmic-term --rideau")',
    ((S,), "e"): "System(HomeFolder)",
    ((S,), "c"): 'Spawn("cosmic-edit")',
    ((S, MAJ), "c"): 'Spawn("seda-volets controle")',
    ((S,), "v"): 'Spawn("seda-volets copies")',
    ((S, MAJ), "i"): 'Spawn("cosmic-settings")',
    ((CTRL, MAJ), "Escape"): 'Spawn("cosmic-monitor")',
    # Fenêtres et écran
    ((S,), "n"): "Minimize",
    ((S, CTRL), "f"): "Fullscreen",
    ((S, MAJ), "g"): "ToggleSticky",
    ((S, CTRL), "g"): 'Spawn("seda-grille")',
    ((S, CTRL, MAJ), "g"): 'Spawn("seda-grille arriere")',
    ((S, MAJ), "s"): "System(Screenshot)",
    ((S,), "p"): "System(DisplayToggle)",
    # Son et musique
    ((S, CTRL), "p"): "System(PlayPause)",
    ((S, CTRL), "n"): "System(PlayNext)",
    ((S, CTRL), "b"): "System(PlayPrev)",
    ((S, CTRL), "m"): "System(MuteMic)",
}
# Rangée des chiffres en AZERTY : COSMIC attend « 1 », la touche envoie « & ».
AZERTY = ["ampersand", "eacute", "quotedbl", "apostrophe", "parenleft",
          "minus", "egrave", "underscore", "ccedilla"]
for i, touche in enumerate(AZERTY, 1):
    SEDA[((S,), touche)] = f"Workspace({i})"
    SEDA[((S, MAJ), touche)] = f"MoveToWorkspace({i})"
SEDA[((S,), "agrave")] = "LastWorkspace"
SEDA[((S, MAJ), "agrave")] = "MoveToLastWorkspace"
SEDA[((S,), "semicolon")] = "ZoomIn"  # à côté de la virgule, qui dézoome

# Super+Espace changeait la langue du clavier, Super+Moins dézoomait.
REMPLACES = {((S,), "space"), ((S,), "minus")}

LIGNE = re.compile(r'^\s*\(modifiers: \[([^\]]*)\](?:, key: "([^"]+)")?\): (.+),\s*$')


def main():
    sortie, vus = ["{"], set()
    for ligne in open(sys.argv[1], encoding="utf-8"):
        m = LIGNE.match(ligne)
        if not m:
            continue
        mods = frozenset(filter(None, (x.strip() for x in m[1].split(","))))
        for (sm, sk) in SEDA:
            if frozenset(sm) == mods and sk == m[2]:
                if (sm, sk) not in REMPLACES:
                    sys.exit(f"Conflit : {ligne.strip()}")
                vus.add((sm, sk))
                break
        else:
            sortie.append("    " + ligne.strip())
    if len(sortie) < 50:
        sys.exit("Trop peu de raccourcis lus : le format de COSMIC a changé ?")
    if vus != REMPLACES:
        sys.exit(f"Raccourcis à remplacer introuvables : {REMPLACES - vus}")
    sortie.append("\n    // Raccourcis Seda")
    for (mods, touche), action in SEDA.items():
        sortie.append(f'    (modifiers: [{", ".join(mods)}], key: "{touche}"): {action},')
    print("\n".join(sortie + ["}"]))


main()
