#!/bin/bash
# Dépôt de mises à jour de Seda, publié sur GitHub Pages.
#   scripts/depot.sh cle       crée la clé de signature (une seule fois)
#   scripts/depot.sh publier   signe les paquets et les met en ligne
#
# La clé privée reste dans ~/.config/seda-os/cle, sur ce PC. Elle n'est jamais copiée
# dans le projet. Sans elle, personne ne peut envoyer de mise à jour à tes machines ;
# si tu la perds, il faudra en livrer une nouvelle avec une nouvelle ISO.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
# shellcheck source=config/seda.conf
. config/seda.conf
CLE_DOSSIER="${SEDA_CLE_DOSSIER:-$HOME/.config/seda-os/cle}"
PUBLIQUE=config/depot/seda-depot.gpg
# Hors de work/, qui appartient à root.
DEPOT="${SEDA_DEPOT_DOSSIER:-${XDG_CACHE_HOME:-$HOME/.cache}/seda-os/depot}"
BRANCHE=gh-pages

erreur() { printf '\033[1;31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
[ "$(id -u)" != 0 ] || [ -n "${SEDA_ESSAI:-}" ] || erreur "lance la commande sans sudo : la clé doit t'appartenir"
g() { gpg --homedir "$CLE_DOSSIER" --batch --yes "$@"; }
empreinte() { gpg --batch --with-colons --show-keys "$PUBLIQUE" 2>/dev/null | awk -F: '$1=="fpr"{print $10; exit}'; }

cle() {
    [ ! -e "$PUBLIQUE" ] || erreur "une clé existe déjà : $PUBLIQUE"
    [ ! -e "$CLE_DOSSIER" ] || erreur "le dossier $CLE_DOSSIER existe déjà"
    mkdir -p "$(dirname "$PUBLIQUE")"
    install -d -m 700 "$CLE_DOSSIER"
    # Avec une phrase de passe, demandée ici et à chaque publication.
    gpg --homedir "$CLE_DOSSIER" ${SEDA_ESSAI:+--batch --passphrase ""} \
        --quick-generate-key "Seda OS (depot) <DeSpider34@users.noreply.github.com>" ed25519 sign never
    g --export > "$PUBLIQUE"
    echo "Clé créée. Empreinte : $(empreinte)"
    echo "Sauvegarde ce dossier sur une clé USB rangée ailleurs : $CLE_DOSSIER"
}

publier() {
    [ -s "$PUBLIQUE" ] || erreur "pas de clé. Lance d'abord : make cle"
    [ -d "$CLE_DOSSIER" ] || erreur "clé privée absente de ce PC : $CLE_DOSSIER"
    local paquets=("$SEDA_WORK"/paquets/*.deb) p nom
    [ -f "${paquets[0]}" ] || erreur "aucun paquet. Lance d'abord : make paquets"

    if [ ! -d "$DEPOT/.git" ]; then
        rm -rf "$DEPOT"
        mkdir -p "$(dirname "$DEPOT")"
        # Une seule version de l'historique : les vieux .deb n'alourdissent pas le dépôt.
        git clone -q --depth 1 --branch "$BRANCHE" "$SEDA_DEPOT_GIT" "$DEPOT" 2>/dev/null ||
            { git init -q -b "$BRANCHE" "$DEPOT"; git -C "$DEPOT" remote add origin "$SEDA_DEPOT_GIT"; }
    fi
    mkdir -p "$DEPOT/pool" "$DEPOT/dists/$SEDA_CANAL/main/binary-amd64"
    for p in "${paquets[@]}"; do
        nom="$(basename "$p")"
        # apt garde l'ancien contenu si un même numéro de version change.
        if [ -f "$DEPOT/pool/$nom" ] && ! cmp -s "$p" "$DEPOT/pool/$nom"; then
            erreur "$nom est déjà publié avec un autre contenu. Augmente SEDA_VERSION dans config/seda.conf"
        fi
        cp "$p" "$DEPOT/pool/$nom"
    done
    # Garde les deux dernières versions de chaque paquet.
    # shellcheck disable=SC2012
    for p in $(cd "$DEPOT/pool" && ls -- *.deb | cut -d_ -f1 | sort -u); do
        # shellcheck disable=SC2012
        (cd "$DEPOT/pool" && ls -- "$p"_*.deb | sort -V | head -n -2 | xargs -r rm -f --)
    done
    (
        cd "$DEPOT"
        dpkg-scanpackages --multiversion pool > "dists/$SEDA_CANAL/main/binary-amd64/Packages" 2>/dev/null
        gzip -9nkf "dists/$SEDA_CANAL/main/binary-amd64/Packages"
        apt-ftparchive -o APT::FTPArchive::Release::Origin="Seda OS" -o APT::FTPArchive::Release::Label="Seda OS" \
            -o APT::FTPArchive::Release::Suite="$SEDA_CANAL" -o APT::FTPArchive::Release::Codename="$SEDA_CANAL" \
            -o APT::FTPArchive::Release::Architectures=amd64 -o APT::FTPArchive::Release::Components=main \
            release "dists/$SEDA_CANAL" > Release.tmp
        mv Release.tmp "dists/$SEDA_CANAL/Release"
        touch .nojekyll
    )
    [ -n "${SEDA_ESSAI:-}" ] || export GPG_TTY="${GPG_TTY:-$(tty)}"
    gpg --homedir "$CLE_DOSSIER" --yes --local-user "$(empreinte)" --clearsign \
        -o "$DEPOT/dists/$SEDA_CANAL/InRelease" "$DEPOT/dists/$SEDA_CANAL/Release"
    # Ce que les machines vérifieront : signature faite par la clé livrée dans l'ISO.
    gpgv --keyring "$PWD/$PUBLIQUE" "$DEPOT/dists/$SEDA_CANAL/InRelease" 2>/dev/null >/dev/null ||
        erreur "la signature ne correspond pas à $PUBLIQUE"
    if grep -rIl "PRIVATE KEY" "$DEPOT" --exclude-dir=.git | grep -q .; then erreur "clé privée dans le dépôt"; fi

    git -C "$DEPOT" add -A
    if git -C "$DEPOT" diff --cached --quiet; then echo "Rien de nouveau à publier"; return; fi
    git -C "$DEPOT" -c commit.gpgsign=false -c user.name=DeSpider -c user.email=DeSpider34@users.noreply.github.com \
        commit -q --amend --reset-author -m "Seda OS $SEDA_VERSION" 2>/dev/null ||
        git -C "$DEPOT" -c commit.gpgsign=false -c user.name=DeSpider -c user.email=DeSpider34@users.noreply.github.com \
            commit -q -m "Seda OS $SEDA_VERSION"
    [ -z "${SEDA_ESSAI:-}" ] || return 0
    git -C "$DEPOT" push --force origin "$BRANCHE"
    echo "Publié. En ligne dans une à deux minutes : $SEDA_DEPOT_URL"
}

case "${1:-}" in
    cle) cle ;;
    publier) publier ;;
    *) sed -n '2,5s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
