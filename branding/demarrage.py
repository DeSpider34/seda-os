#!/usr/bin/env python3
"""Écrans de démarrage : Plymouth (phrase de passe, chargement) et menu GRUB.

Écrit rootfs/usr/share/plymouth/themes/seda/*.png et rootfs/usr/share/seda/grub/.
Le texte est dessiné d'avance : pas besoin de police dans l'image de démarrage.
"""
import subprocess
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

RACINE = Path(__file__).resolve().parent.parent
R = RACINE / "rootfs/usr/share"
PLY = R / "plymouth/themes/seda"
GRUB = R / "seda/grub"
POLICES = R / "fonts/truetype/figtree"
CLAIR = (243, 239, 255)
ACCENT = (183, 156, 255)
TOILE = (
    "M128 128V12M128 128L210 46M128 128H244M128 128L210 210M128 128V244M128 128L46 210M128 128H12M128 128L46 46"
    "M128 78.6Q143 91.8 162.9 93.1Q164.2 113 177.4 128Q164.2 143 162.9 162.9Q143 164.2 128 177.4Q113 164.2 93.1 162.9"
    "Q91.8 143 78.6 128Q91.8 113 93.1 93.1Q113 91.8 128 78.6ZM128 29.3Q158 55.5 197.8 58.2Q200.5 98 226.7 128"
    "Q200.5 158 197.8 197.8Q158 200.5 128 226.7Q98 200.5 58.2 197.8Q55.5 158 29.3 128Q55.5 98 58.2 58.2Q98 55.5 128 29.3Z"
)


def svg(fichier, l, h, contenu):
    """SVG → PNG transparent, sans image intermédiaire agrandie."""
    source = f'<svg xmlns="http://www.w3.org/2000/svg" width="{l}" height="{h}" viewBox="0 0 {l} {h}">{contenu}</svg>'
    subprocess.run(["rsvg-convert", "-o", str(fichier)], input=source.encode(), check=True)


def texte(fichier, t, corps, couleur, police="Medium"):
    p = ImageFont.truetype(str(POLICES / f"Figtree-{police}.ttf"), corps)
    g, h, d, b = p.getbbox(t)
    im = Image.new("RGBA", (d - g + 4, b - h + 4), (*couleur, 0))
    ImageDraw.Draw(im).text((2 - g, 2 - h), t, font=p, fill=(*couleur, 255))
    im.save(fichier)


def fond(taille, voile):
    im = Image.open(R / "backgrounds/seda/seda-sombre.jpg").convert("RGB")
    im = im.resize(taille, Image.LANCZOS)
    return Image.blend(im, Image.new("RGB", taille, (8, 6, 14)), voile)


def plymouth():
    PLY.mkdir(parents=True, exist_ok=True)
    fond((960, 600), 0.45).filter(ImageFilter.GaussianBlur(2)).save(PLY / "fond.png")
    # Tout est dessiné deux fois plus grand que la maquette (900 de haut), puis réduit.
    svg(PLY / "avatar.png", 188, 188,
        '<circle cx="94" cy="94" r="92" fill="#17122A" stroke="#fff" stroke-opacity=".16" stroke-width="2"/>'
        f'<path transform="translate(38 38) scale(.4375)" d="{TOILE}" fill="none" stroke="#B79CFF" '
        'stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>')
    svg(PLY / "champ.png", 640, 108,
        '<rect x="1" y="1" width="638" height="106" rx="53" fill="#0E0C16" fill-opacity=".78" '
        'stroke="#fff" stroke-opacity=".18" stroke-width="2"/>')
    svg(PLY / "point.png", 18, 18, '<circle cx="9" cy="9" r="8" fill="#F3EFFF"/>')
    svg(PLY / "bille.png", 24, 24, '<circle cx="12" cy="12" r="10.5" fill="#B79CFF"/>')
    texte(PLY / "invite.png", "Phrase de passe du disque", 32, CLAIR)
    texte(PLY / "erreur.png", "Phrase de passe incorrecte", 28, (255, 156, 168))
    texte(PLY / "patience.png", "Vérification…", 28, CLAIR)
    texte(PLY / "retirer.png", "Retire la clé USB, puis appuie sur Entrée", 36, CLAIR)


def grub():
    GRUB.mkdir(parents=True, exist_ok=True)
    im = fond((1920, 1080), 0.55).convert("RGBA")
    svg(GRUB / "logo.png", 150, 150,
        f'<path transform="scale(.5859)" d="{TOILE}" fill="none" stroke="#B79CFF" stroke-width="9" '
        'stroke-linecap="round" stroke-linejoin="round"/>')
    logo = Image.open(GRUB / "logo.png").convert("RGBA")
    im.alpha_composite(logo, ((1920 - 150) // 2, 238 - 75))
    (GRUB / "logo.png").unlink()
    im.convert("RGB").save(GRUB / "fond.jpg", quality=88, progressive=False, subsampling=0)
    # Fond de la ligne choisie : trois morceaux, celui du milieu s'étire.
    svg(GRUB / "choix_w.png", 22, 44, '<path d="M22 0H22V44H22A22 22 0 0 1 22 0Z" fill="#B79CFF"/>')
    svg(GRUB / "choix_c.png", 8, 44, '<rect width="8" height="44" fill="#B79CFF"/>')
    svg(GRUB / "choix_e.png", 22, 44, '<path d="M0 0A22 22 0 0 1 0 44Z" fill="#B79CFF"/>')
    # Avec Secure Boot, GRUB refuse les polices extérieures et prend la sienne à la place.
    for corps, police in ((20, "Medium"), (16, "Regular")):
        subprocess.run(["grub-mkfont", "-s", str(corps), "-n", f"Figtree Seda {police}", "-r", "0x20-0x17F,0x2010-0x2026",
                        "-o", str(GRUB / f"figtree-{corps}.pf2"), str(POLICES / f"Figtree-{police}.ttf")], check=True)


def installateur():
    d = RACINE / "rootfs-essai/usr/share/calamares/branding/seda"
    d.mkdir(parents=True, exist_ok=True)
    svg(d / "logo.png", 256, 256,
        f'<path transform="scale(1)" d="{TOILE}" fill="none" stroke="#B79CFF" '
        'stroke-width="10" stroke-linecap="round" stroke-linejoin="round"/>')
    svg(d / "coche.png", 18, 18, '<path d="M4 9.5L7.6 13L14 5.6" fill="none" stroke="#1C1238" stroke-width="2.4" '
        'stroke-linecap="round" stroke-linejoin="round"/>')
    im = Image.open(R / "backgrounds/seda/seda-sombre.jpg").convert("RGB").resize((1520, 950), Image.LANCZOS)
    im = im.crop((0, 200, 1520, 760)).convert("RGBA")
    masque = Image.new("L", im.size, 0)
    ImageDraw.Draw(masque).rounded_rectangle((0, 0, im.width - 1, im.height - 1), 40, fill=255)
    im.putalpha(masque)
    im.resize((760, 280), Image.LANCZOS).save(d / "bienvenue.png")


if __name__ == "__main__":
    plymouth()
    grub()
    installateur()
