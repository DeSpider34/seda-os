#!/bin/bash
# Compile les programmes COSMIC modifiés par Seda, dans un petit Ubuntu isolé
# identique à celui de l'image : les bibliothèques sont donc toujours les bonnes.
# Rien n'est recompilé tant que les sources et les patchs ne changent pas.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
# shellcheck source=config/seda.conf
. config/seda.conf

A="$SEDA_WORK/atelier"
R="$A/racine"
PRODUITS="$A/produits"
PAQUETS="ca-certificates git patch pkg-config cmake mold clang cargo-1.97 rustc-1.97 libclang-dev
    libglib2.0-dev libwayland-dev libxkbcommon-dev libinput-dev libudev-dev libseat-dev libgbm-dev
    libegl-dev libgles-dev libpixman-1-dev libsystemd-dev libdisplay-info-dev libfontconfig-dev
    libxcb1-dev libdbus-1-dev libpam0g-dev libdav1d-dev"

etape() { printf '\n\033[1;35m==> %s\033[0m\n' "$*"; }
erreur() { printf '\033[1;31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || erreur "lance le script avec sudo"

demonter() {
    local m
    for m in dev/pts dev proc sys; do
        if mountpoint -q "$R/$m"; then umount "$R/$m" || umount -l "$R/$m"; fi
    done
}
trap demonter EXIT

empreinte() { { echo "$1 $2 $SEDA_SUITE $PAQUETS"; cat "patchs/$1.patch"; } | sha256sum | cut -d' ' -f1; }
a_jour() { [ -x "$PRODUITS/$1" ] && [ "$(cat "$PRODUITS/$1.empreinte" 2>/dev/null)" = "$(empreinte "$1" "$2")" ]; }

PROGRAMMES=("cosmic-comp $SEDA_COMP_COMMIT" "cosmic-files $SEDA_FILES_COMMIT" "cosmic-greeter $SEDA_GREETER_COMMIT"
    "cosmic-panel $SEDA_PANEL_COMMIT" "cosmic-term $SEDA_TERM_COMMIT")
tout_pret=oui
for p in "${PROGRAMMES[@]}"; do
    # shellcheck disable=SC2086
    a_jour $p || tout_pret=
done
if [ -n "$tout_pret" ]; then
    echo "Programmes COSMIC modifiés déjà compilés"
    exit 0
fi

mkdir -p "$PRODUITS" "$SEDA_WORK/cache/base"
pret="$(cat "$R/.pret" 2>/dev/null || true)"
if [ "${pret%% *}" != "$SEDA_SUITE" ]; then
    pret=
    etape "Atelier de compilation (une seule fois)"
    demonter
    rm -rf --one-file-system "$R"
    printf 'timeout = 20\ntries = 5\n' > "$SEDA_WORK/wgetrc"
    WGETRC="$SEDA_WORK/wgetrc" debootstrap --arch=amd64 --variant=minbase \
        --cache-dir="$(readlink -f "$SEDA_WORK/cache/base")" \
        --keyring=/usr/share/keyrings/ubuntu-archive-keyring.gpg \
        "$SEDA_SUITE" "$R" "$SEDA_MIRROR" /usr/share/debootstrap/scripts/gutsy
    rm -f "$R/etc/apt/sources.list"
    printf 'Types: deb\nURIs: %s\nSuites: %s\nComponents: main universe\nSigned-By: %s\n' "$SEDA_MIRROR" \
        "$SEDA_SUITE $SEDA_SUITE-updates $SEDA_SUITE-security" \
        /usr/share/keyrings/ubuntu-archive-keyring.gpg > "$R/etc/apt/sources.list.d/ubuntu.sources"
    printf 'Acquire::Retries "5";\nAcquire::http::Timeout "30";\nAPT::Update::Error-Mode "any";\n' \
        > "$R/etc/apt/apt.conf.d/99seda"
fi
rm -f "$R/etc/resolv.conf"
cp -L /etc/resolv.conf "$R/etc/resolv.conf"
mount --bind /dev "$R/dev"
mount --bind /dev/pts "$R/dev/pts"
mount -t proc proc "$R/proc"
mount -t sysfs sysfs "$R/sys"

# Un paquet de plus dans la liste s'ajoute sans tout refaire.
if [ "$pret" != "$SEDA_SUITE $PAQUETS" ]; then
    # shellcheck disable=SC2086
    chroot "$R" env DEBIAN_FRONTEND=noninteractive sh -c \
        'apt-get update && apt-get -y install --no-install-recommends "$@"' sh $PAQUETS
    # Certaines bibliothèques cherchent « rustc » sous son nom court.
    for p in cargo rustc rustdoc; do ln -sf "/usr/bin/$p-1.97" "$R/usr/local/bin/$p"; done
    # Les programmes compilés viennent de nombreux auteurs : jamais en administrateur.
    chroot "$R" id ouvrier >/dev/null 2>&1 || chroot "$R" useradd -m -s /bin/bash ouvrier
    printf '%s' "$SEDA_SUITE $PAQUETS" > "$R/.pret"
fi

# ouvrier COMMANDE... : exécute dans l'atelier, sans privilèges.
ouvrier() {
    chroot --userspec=ouvrier:ouvrier "$R" env -i HOME=/home/ouvrier PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 \
        CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$TACHES}" \
        CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_STRIP=symbols \
        ${HTTPS_PROXY:+HTTPS_PROXY="$HTTPS_PROXY"} ${SSL_CERT_FILE:+SSL_CERT_FILE="$SSL_CERT_FILE"} \
        ${CARGO_HTTP_CAINFO:+CARGO_HTTP_CAINFO="$CARGO_HTTP_CAINFO"} "$@"
}
# Environ 2 Go de mémoire par tâche : au-delà, la machine se fige.
TACHES="$(awk '/MemAvailable/{print int($2/2097152)}' /proc/meminfo)"
[ "$TACHES" -le "$(nproc)" ] || TACHES="$(nproc)"
[ "$TACHES" -ge 1 ] || TACHES=1

compiler() { # nom commit
    if a_jour "$1" "$2"; then return; fi
    etape "Compilation de $1 (de 5 à 25 minutes la première fois)"
    local src="/home/ouvrier/$1"
    if [ ! -d "$R$src/.git" ]; then
        ouvrier git init -q "$src"
        ouvrier git -C "$src" remote add origin "https://github.com/pop-os/$1"
    fi
    ouvrier git -C "$src" cat-file -e "$2^{commit}" 2>/dev/null ||
        ouvrier git -C "$src" fetch -q --depth 1 origin "$2"
    ouvrier git -C "$src" checkout -q -f "$2"
    ouvrier git -C "$src" clean -q -fd -e target
    [ "$(ouvrier git -C "$src" rev-parse HEAD)" = "$2" ] || erreur "mauvaise version de $1"
    ouvrier git -C "$src" apply --whitespace=nowarn - < "patchs/$1.patch"
    # shellcheck disable=SC2016
    ouvrier sh -c 'cd "$1" && exec cargo build --release --locked --bin "$2"' sh "$src" "$1"
    install -m 755 "$R$src/target/release/$1" "$PRODUITS/$1"
    empreinte "$1" "$2" > "$PRODUITS/$1.empreinte"
}

for p in "${PROGRAMMES[@]}"; do
    # shellcheck disable=SC2086
    compiler $p
done
