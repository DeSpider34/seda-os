#!/bin/bash
# Met en ligne la dernière archive téléchargée : mise à jour des PC et code sur GitHub.
#   bash scripts/mettre-en-ligne.sh
#
# Remplace le code de ~/Seda/seda-os, mais garde la compilation déjà faite. Ne touche
# jamais à ~/Seda/archive, ni à la clé de signature dans ~/.config/seda-os.
# Tous les mots de passe sont demandés au début : ensuite, on peut s'éloigner.
set -euo pipefail

SEDA="${SEDA_DOSSIER:-$HOME/Seda}"
PROJET="$SEDA/seda-os"
MIROIR="${SEDA_MIRROR:-http://fr.archive.ubuntu.com/ubuntu}"
CLE="${SEDA_CLE_DOSSIER:-$HOME/.config/seda-os/cle}"
SOURCE="${XDG_CACHE_HOME:-$HOME/.cache}/seda-os/source"
# Ce qui vient de ce PC, et pas de l'archive.
GARDER=(work target out .git)
tmp=
veille=

etape() { printf '\n\033[1;35m==> %s\033[0m\n' "$*"; }
erreur() { printf '\n\033[1;31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
# shellcheck disable=SC2317  # appelée par trap
finir() {
    [ -z "$veille" ] || kill "$veille" 2>/dev/null || true
    [ -z "$tmp" ] || rm -rf "$tmp"
}

# La plus récente, même si le navigateur l'a nommée « seda-os (3).tar.gz ».
derniere_archive() {
    local d
    d="$(xdg-user-dir DOWNLOAD 2>/dev/null || true)"
    if [ ! -d "$d" ] || [ "$d" = "$HOME" ]; then d="$HOME/Téléchargements"; fi
    find "$d" -maxdepth 1 -type f -name 'seda-os*.tar.gz' -printf '%T@\t%p\n' | sort -rn | head -n 1 | cut -f2-
}

verifier() {
    [ "$(id -u)" != 0 ] || erreur "lance la commande sans sudo"
    export PATH="$HOME/.cargo/bin:$PATH"
    local c
    for c in cargo make git gpg gpgv sudo tar dpkg-deb dpkg-scanpackages apt-ftparchive debootstrap; do
        command -v "$c" >/dev/null || erreur "il manque $c. Dans $PROJET, lance : sudo make deps"
    done
    [ -d "$CLE" ] || erreur "ta clé de signature est introuvable : $CLE"
}

deballer() {
    local archive
    archive="${1:-$(derniere_archive)}"
    [ -f "$archive" ] || erreur "aucune archive seda-os dans tes téléchargements"
    etape "Archive : $archive"
    mkdir -p "$SEDA"
    tmp="$(mktemp -d "$SEDA/.nouvelle-XXXXXX")"
    tar -xzf "$archive" -C "$tmp" --no-same-owner || erreur "archive abîmée, télécharge-la à nouveau"
    [ -f "$tmp/seda-os/config/seda.conf" ] || erreur "cette archive n'est pas Seda OS"
}

remplacer() {
    local x tri=()
    mkdir -p "$PROJET"
    for x in "${GARDER[@]}"; do
        tri+=(! -name "$x")
        rm -rf "$tmp/seda-os/$x"
    done
    # L'ancien code part en entier : un fichier supprimé d'une version à l'autre ne traîne pas.
    find "$PROJET" -mindepth 1 -maxdepth 1 "${tri[@]}" -exec rm -rf {} +
    cp -a "$tmp/seda-os/." "$PROJET/"
    # La partie publique de la clé se retrouve toujours depuis la clé elle-même.
    mkdir -p "$PROJET/config/depot"
    gpg --homedir "$CLE" --batch --yes --export > "$PROJET/config/depot/seda-depot.gpg"
    [ -s "$PROJET/config/depot/seda-depot.gpg" ] || erreur "ta clé de signature est vide : $CLE"
}

signer_a_blanc() { gpg --homedir "$CLE" --yes "$@" --output /dev/null --sign < /dev/null; }

# Demande tout maintenant, puis garde les accès ouverts pendant la compilation.
ouvrir_acces() {
    etape "Mots de passe : ton PC, ta clé de signature, puis GitHub si besoin"
    sudo -v
    [ -n "${SEDA_ESSAI:-}" ] || export GPG_TTY="${GPG_TTY:-$(tty)}"
    signer_a_blanc || erreur "phrase de passe refusée"
    # En mémoire seulement, deux heures : le jeton GitHub n'est pas écrit sur le disque.
    export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=credential.helper GIT_CONFIG_VALUE_0="cache --timeout=7200"
    if [ ! -d "$SOURCE/.git" ]; then
        rm -rf "$SOURCE"
        mkdir -p "$(dirname "$SOURCE")"
        git clone -q --branch main "$SEDA_DEPOT_GIT" "$SOURCE" || erreur "GitHub ne répond pas"
    fi
    git -C "$SOURCE" fetch -q origin main || erreur "GitHub ne répond pas"
    git -C "$SOURCE" reset -q --hard origin/main
    git -C "$SOURCE" push -q --dry-run origin HEAD:main || erreur "GitHub refuse l'accès"
    (
        while sleep 50; do
            sudo -n -v 2>/dev/null || true
            signer_a_blanc --batch --pinentry-mode error 2>/dev/null || true
        done
    ) &
    veille=$!
}

# Le code et le README, sur la page du projet.
publier_code() {
    local x tri=()
    for x in "${GARDER[@]}"; do tri+=("--exclude=./$x"); done
    find "$SOURCE" -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +
    tar -C "$PROJET" "${tri[@]}" -cf - . | tar -C "$SOURCE" -xf -
    if grep -rIlE "BEGIN [A-Z ]*PRIVATE KEY" "$SOURCE" --exclude-dir=.git | grep -q .; then
        erreur "clé privée dans le code, rien n'est envoyé"
    fi
    git -C "$SOURCE" add -A
    if git -C "$SOURCE" diff --cached --quiet; then echo "Le code est déjà à jour"; return; fi
    git -C "$SOURCE" -c commit.gpgsign=false -c user.name=DeSpider \
        -c user.email=DeSpider34@users.noreply.github.com commit -q -m "Seda OS $SEDA_VERSION"
    git -C "$SOURCE" push -q origin HEAD:main
}

principal() {
    trap finir EXIT
    verifier
    deballer "${1:-}"
    remplacer
    cd "$PROJET"
    # shellcheck source=config/seda.conf
    . config/seda.conf
    ouvrir_acces
    etape "Compilation de Seda OS $SEDA_VERSION. Tu peux t'éloigner."
    make publier SEDA_MIRROR="$MIROIR"
    etape "Envoi du code et du README"
    publier_code
    etape "Seda OS $SEDA_VERSION est en ligne"
    echo "Dans deux minutes, ouvre Mises à jour sur ton PC Seda."
    echo "Page du projet : $SEDA_SITE"
}

# En une seule ligne : le script se remplace lui-même en cours de route.
principal "$@"; exit
