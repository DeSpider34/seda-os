#!/bin/bash
# Fabrique les paquets Seda (.deb) dans $SEDA_WORK/paquets :
#   seda-theme   fonds, icônes, police, écran de démarrage
#   seda-bureau  réglages et outils
#   seda-cosmic  bureau, barre, explorateur et écran de connexion modifiés
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
# shellcheck source=config/seda.conf
. config/seda.conf
SORTIE="${1:-$SEDA_WORK/paquets}"
PRODUITS="$SEDA_WORK/atelier/produits"
PROGRAMMES=(seda seda-gestes seda-copies seda-apparence seda-volets seda-bulle seda-sentinelle)
# Même contenu, mêmes dates : deux constructions identiques donnent le même paquet.
SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || stat -c %Y config/seda.conf)}"
export SOURCE_DATE_EPOCH

erreur() { printf '\033[1;31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
rm -rf "$SORTIE"
mkdir -p "$SORTIE"

fabriquer() { # nom
    local d="$tmp/$1" x
    mkdir -p "$d/DEBIAN"
    { cat "paquets/$1.control"; echo "Version: $SEDA_VERSION"
      echo "Installed-Size: $(du -sk --exclude=DEBIAN "$d" | cut -f1)"; } |
        awk '/^Description:/{fin=1} fin&&!/^(Version|Installed-Size):/{desc=desc $0 "\n"; next} {print} END{printf "%s", desc}' \
        > "$d/DEBIAN/control"
    for x in postinst prerm; do
        [ ! -f "paquets/$1.$x" ] || install -m 755 "paquets/$1.$x" "$d/DEBIAN/$x"
    done
    # Fichiers de /etc : une modification faite à la main n'est jamais écrasée sans demander.
    [ ! -d "$d/etc" ] || (cd "$d" && find etc -type f -printf '/%p\n' | sort > DEBIAN/conffiles)
    find "$d" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
    chmod -R u+rwX,go+rX,go-w "$d"
    # Certificats, polkit et sudo refusent les fichiers qui n'appartiennent pas à root.
    dpkg-deb --root-owner-group -Zzstd -z15 --build "$d" "$SORTIE" >/dev/null
}

# --- seda-theme
t="$tmp/seda-theme/usr/share"
mkdir -p "$t"
cp -r rootfs/usr/share/{backgrounds,icons,fonts,plymouth} "$t/"
fabriquer seda-theme

# --- seda-bureau : tout le reste
b="$tmp/seda-bureau"
mkdir -p "$b"
cp -r rootfs/. "$b/"
rm -rf "$b"/usr/share/{backgrounds,icons,fonts,plymouth}
mkdir -p "$b/usr/local/bin" "$b/usr/local/sbin"
for p in "${PROGRAMMES[@]}"; do
    [ -x "target/release/$p" ] || erreur "$p n'est pas compilé. Lance d'abord : make rust"
    case "$p" in seda-copies) dossier=sbin ;; seda-sentinelle) dossier=libexec ;; *) dossier=bin ;; esac
    install -m 755 "target/release/$p" "$b/usr/local/$dossier/$p"
done
cat > "$b/usr/share/seda/os-release" <<FIN
PRETTY_NAME="Seda OS $SEDA_VERSION ($SEDA_CODENAME)"
NAME="Seda OS"
VERSION_ID="$SEDA_VERSION"
VERSION="$SEDA_VERSION ($SEDA_CODENAME)"
VERSION_CODENAME=$SEDA_SUITE
ID=seda
ID_LIKE="ubuntu debian"
HOME_URL="$SEDA_SITE"
UBUNTU_CODENAME=$SEDA_SUITE
LOGO=seda-logo
FIN
fabriquer seda-bureau

# --- seda-cosmic
if [ -x "$PRODUITS/cosmic-comp" ]; then
    c="$tmp/seda-cosmic/usr/local"
    mkdir -p "$c/lib/seda" "$c/bin"
    install -m 755 "$PRODUITS/cosmic-comp" "$PRODUITS/cosmic-greeter" "$PRODUITS/cosmic-panel" \
        "$c/lib/seda/"
    install -m 755 "$PRODUITS/cosmic-files" "$PRODUITS/cosmic-term" "$c/bin/"
    fabriquer seda-cosmic
fi
(cd "$SORTIE" && ls -sh -- *.deb)
