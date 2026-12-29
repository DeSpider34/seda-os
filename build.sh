#!/bin/bash
# Construit l'ISO de Seda OS.
#   sudo ./build.sh          construction complète
#   sudo ./build.sh image    refait seulement l'ISO à partir du système déjà construit
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
# shellcheck source=config/seda.conf
. config/seda.conf

ROOT="$SEDA_WORK/rootfs"
IMG="$SEDA_WORK/iso"
CLES="$SEDA_WORK/keys"
CACHE="$SEDA_WORK/cache"   # paquets déjà téléchargés, réutilisés d'une fois sur l'autre
# Programmes Seda, compilés par « make rust ».
PROGRAMMES=(seda seda-gestes seda-copies seda-apparence seda-volets seda-bulle seda-sentinelle)
CLE_DEPOT=config/depot/seda-depot.gpg
ISO="$SEDA_OUT/seda-os-$SEDA_VERSION-amd64.iso"

etape() { printf '\n\033[1;35m==> %s\033[0m\n' "$*"; }
erreur() { printf '\033[1;31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }

demonter() {
    local m
    for m in var/cache/apt/archives dev/pts dev proc sys run; do
        if mountpoint -q "$ROOT/$m"; then umount "$ROOT/$m" || umount -l "$ROOT/$m"; fi
    done
}
trap demonter EXIT

verifier() {
    [ "$(id -u)" = 0 ] || erreur "lance le script avec sudo"
    case "$SEDA_DESKTOP" in cosmic|aucun) ;; *) erreur "SEDA_DESKTOP doit valoir cosmic ou aucun" ;; esac
    local manque=() c
    for c in debootstrap dpkg-deb git patch mksquashfs xorriso grub-mkimage mformat mcopy curl gpg; do
        command -v "$c" >/dev/null || manque+=("$c")
    done
    [ -d /usr/lib/grub/i386-pc ] || manque+=(grub-pc-bin)
    [ -f /usr/share/keyrings/ubuntu-archive-keyring.gpg ] || manque+=(ubuntu-keyring)
    for c in "${PROGRAMMES[@]}"; do
        [ -x "target/release/$c" ] || erreur "$c n'est pas compilé. Lance d'abord : make rust"
    done
    [ ${#manque[@]} = 0 ] || erreur "il manque : ${manque[*]}. Lance : sudo make deps"
}

# cle URL EMPREINTE FICHIER : télécharge une clé et vérifie son empreinte complète.
cle() {
    local tmp fprs
    tmp="$(mktemp -d)"
    curl -fsSL --proto '=https' --tlsv1.2 "$1" -o "$tmp/cle"
    fprs="$(gpg --homedir "$tmp" --batch --with-colons --show-keys "$tmp/cle" 2>/dev/null |
        awk -F: '$1=="pub"{p=1} $1=="fpr"&&p{print $10; p=0}')"
    if [ "$fprs" != "$2" ]; then
        rm -rf "$tmp"
        erreur "empreinte inattendue pour $1 (reçue : ${fprs:-aucune})"
    fi
    gpg --homedir "$tmp" --batch --quiet --import "$tmp/cle"
    gpg --homedir "$tmp" --batch --export "$2" > "$3"
    rm -rf "$tmp"
}

depot() { # fichier URI suites composants clé
    printf 'Types: deb\nURIs: %s\nSuites: %s\nComponents: %s\nArchitectures: amd64\nSigned-By: %s\n' \
        "$2" "$3" "$4" "$5" > "$ROOT/etc/apt/sources.list.d/$1.sources"
}

systeme() {
    etape "Base Ubuntu ($SEDA_SUITE)"
    demonter
    rm -rf --one-file-system "$ROOT" "$IMG"
    mkdir -p "$ROOT" "$IMG" "$CLES" "$CACHE"/{base,apt} "$SEDA_OUT"
    # debootstrap passe par wget, qui attend 15 minutes par défaut sur un serveur muet.
    printf 'timeout = 20\ntries = 5\n' > "$SEDA_WORK/wgetrc"
    WGETRC="$SEDA_WORK/wgetrc" debootstrap --arch=amd64 --variant=minbase \
        --cache-dir="$(readlink -f "$CACHE/base")" \
        --keyring=/usr/share/keyrings/ubuntu-archive-keyring.gpg \
        "$SEDA_SUITE" "$ROOT" "$SEDA_MIRROR" /usr/share/debootstrap/scripts/gutsy

    etape "Dépôts signés"
    rm -f "$ROOT/etc/apt/sources.list"
    local ub=/usr/share/keyrings/ubuntu-archive-keyring.gpg
    depot ubuntu "$SEDA_MIRROR" "$SEDA_SUITE $SEDA_SUITE-updates $SEDA_SUITE-security" \
        "main restricted universe multiverse" "$ub"
    if [ "$SEDA_DESKTOP" = cosmic ]; then
        cle "$SEDA_COSMIC_KEY_URL" "$SEDA_COSMIC_KEY_FPR" "$CLES/seda-cosmic.gpg"
        cle "$SEDA_MOZILLA_KEY_URL" "$SEDA_MOZILLA_KEY_FPR" "$CLES/seda-mozilla.gpg"
        install -m 644 "$CLES"/seda-*.gpg "$ROOT/usr/share/keyrings/"
        depot cosmic https://apt.pop-os.org/release "$SEDA_SUITE" main /usr/share/keyrings/seda-cosmic.gpg
        depot mozilla https://packages.mozilla.org/apt mozilla main /usr/share/keyrings/seda-mozilla.gpg
    fi

    if [ -s "$CLE_DEPOT" ]; then
        # Seuls nos trois paquets sont visibles : ce dépôt ne peut rien remplacer d'autre.
        install -m 644 "$CLE_DEPOT" "$ROOT/usr/share/keyrings/seda-depot.gpg"
        depot seda "$SEDA_DEPOT_URL" "$SEDA_CANAL" main /usr/share/keyrings/seda-depot.gpg
        printf 'Include: seda-theme seda-bureau seda-cosmic\n' >> "$ROOT/etc/apt/sources.list.d/seda.sources"
        # Pas encore publié : en erreur, il ferait échouer chaque « apt update ».
        if ! curl -fsSI --max-time 20 "$SEDA_DEPOT_URL/dists/$SEDA_CANAL/InRelease" >/dev/null; then
            echo "Enabled: no" >> "$ROOT/etc/apt/sources.list.d/seda.sources"
            printf '\033[1;33mATTENTION : %s\033[0m\n' "le dépôt Seda n'est pas en ligne, cette ISO ne recevra pas les mises à jour de Seda. Lance « make publier », puis refais l'ISO"
        fi
    else
        printf '\033[1;33mATTENTION : %s\033[0m\n' "pas de clé de dépôt (make cle) : cette ISO ne recevra pas les mises à jour de Seda"
    fi

    etape "Paquets Seda"
    scripts/paquets.sh "$SEDA_WORK/paquets"

    etape "Réglages Seda"
    # rootfs : repris ensuite par les paquets Seda, mais nécessaire dès maintenant à apt.
    # rootfs-image : posé une seule fois. rootfs-essai : retiré par l'installateur.
    local d
    for d in rootfs rootfs-image rootfs-essai; do
        tar -C "$d" --owner=0 --group=0 --mode=go-w -cf - . | tar -C "$ROOT" --no-same-permissions --no-overwrite-dir -xpf -
    done

    etape "Installation des paquets"
    printf '#!/bin/sh\nexit 101\n' > "$ROOT/usr/sbin/policy-rc.d"
    chmod 755 "$ROOT/usr/sbin/policy-rc.d"
    mkdir -p "$ROOT/seda-build"
    cp -r config/packages config/materiel.txt scripts/chroot-setup.sh "$SEDA_WORK"/paquets/*.deb "$ROOT/seda-build/"
    rm -f "$ROOT/etc/resolv.conf"
    cp -L /etc/resolv.conf "$ROOT/etc/resolv.conf"
    mount --bind /dev "$ROOT/dev"
    mount --bind /dev/pts "$ROOT/dev/pts"
    mount -t proc proc "$ROOT/proc"
    mount -t sysfs sysfs "$ROOT/sys"
    mount -t tmpfs tmpfs "$ROOT/run"
    mkdir -p "$ROOT/var/cache/apt/archives"
    mount --bind "$CACHE/apt" "$ROOT/var/cache/apt/archives"
    env SEDA_VERSION="$SEDA_VERSION" SEDA_CODENAME="$SEDA_CODENAME" SEDA_SUITE="$SEDA_SUITE" \
        SEDA_DESKTOP="$SEDA_DESKTOP" chroot "$ROOT" /bin/bash /seda-build/chroot-setup.sh
    demonter
    rm -f "$ROOT"/var/cache/apt/*.bin "$ROOT"/var/cache/apt/archives/*.deb
    rm -rf "$ROOT/seda-build" "$ROOT/usr/sbin/policy-rc.d"
    ln -sf ../run/systemd/resolve/stub-resolv.conf "$ROOT/etc/resolv.conf"
}

image() {
    etape "Compression du système"
    rm -rf "$IMG"
    mkdir -p "$IMG"/{casper,.disk,boot/grub/i386-pc,EFI/BOOT}
    cp -L "$ROOT/boot/vmlinuz" "$IMG/casper/vmlinuz"
    cp -L "$ROOT/boot/initrd.img" "$IMG/casper/initrd"
    # Inventaire des paquets : sert de base au suivi des vulnérabilités.
    # shellcheck disable=SC2016
    chroot "$ROOT" dpkg-query -W --showformat='${Package} ${Version}\n' > "$IMG/casper/filesystem.manifest"
    du -sx --block-size=1 "$ROOT" | cut -f1 > "$IMG/casper/filesystem.size"
    echo "Seda OS $SEDA_VERSION \"$SEDA_CODENAME\" - amd64" > "$IMG/.disk/info"
    mksquashfs "$ROOT" "$IMG/casper/filesystem.squashfs" -noappend -quiet -no-progress \
        -comp zstd -Xcompression-level 15

    etape "Démarrage (BIOS et UEFI signé)"
    cp -r rootfs/usr/share/seda/grub "$IMG/boot/grub/theme"
    local essai="boot=casper $SEDA_KERNEL_ARGS"
    # Titres sans accent : la police imposée par Secure Boot ne les connaît pas.
    cat > "$IMG/boot/grub/grub.cfg" <<EOF
set default=0
set timeout=5
set gfxmode=auto
insmod gfxterm
insmod gfxmenu
insmod png
insmod jpeg
# Refusées par Secure Boot, qui impose la police incluse dans GRUB.
loadfont /boot/grub/theme/figtree-20.pf2
loadfont /boot/grub/theme/figtree-16.pf2
if terminal_output gfxterm; then
    set theme=/boot/grub/theme/theme.txt
    export theme
fi
set color_normal=light-gray/black
set color_highlight=white/magenta
menuentry "Essayer ou installer Seda OS" {
    linux /casper/vmlinuz $essai ---
    initrd /casper/initrd
}
menuentry "Affichage de secours" {
    linux /casper/vmlinuz $essai nomodeset ---
    initrd /casper/initrd
}
menuentry "Voir tous les messages" {
    linux /casper/vmlinuz boot=casper ---
    initrd /casper/initrd
}
if [ "\$grub_platform" = "efi" ]; then
menuentry "Menu UEFI" { fwsetup }
fi
EOF
    cp /usr/lib/grub/i386-pc/*.{mod,lst} "$IMG/boot/grub/i386-pc/"
    grub-mkimage -O i386-pc -p /boot/grub -o "$SEDA_WORK/core.img" \
        biosdisk iso9660 part_msdos part_gpt normal configfile linux search
    cat /usr/lib/grub/i386-pc/cdboot.img "$SEDA_WORK/core.img" > "$IMG/boot/grub/bios.img"

    # shim et GRUB signés par Microsoft et Canonical : Secure Boot reste actif.
    cp "$ROOT/usr/lib/shim/shimx64.efi.signed.latest" "$IMG/EFI/BOOT/BOOTX64.EFI"
    cp "$ROOT/usr/lib/shim/mmx64.efi" "$IMG/EFI/BOOT/mmx64.efi"
    cp "$ROOT/usr/lib/grub/x86_64-efi-signed/gcdx64.efi.signed" "$IMG/EFI/BOOT/grubx64.efi"
    rm -f "$SEDA_WORK/efi.img"
    truncate -s 16M "$SEDA_WORK/efi.img"
    # FAT16 : à cette taille, une FAT32 serait invalide et ignorée par l'UEFI.
    mformat -i "$SEDA_WORK/efi.img" ::
    mcopy -s -i "$SEDA_WORK/efi.img" "$IMG/EFI" ::

    etape "Écriture de l'ISO"
    # shellcheck disable=SC2094
    (cd "$IMG" && find . -type f ! -name md5sum.txt ! -path './boot/grub/bios.img' -print0 |
        sort -z | xargs -0 md5sum > md5sum.txt)
    rm -f "$ISO"
    xorriso -as mkisofs -quiet -iso-level 3 -J -joliet-long -r -V "SEDA_OS" -o "$ISO" \
        --grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img \
        -partition_offset 16 --mbr-force-bootable \
        -append_partition 2 0xef "$SEDA_WORK/efi.img" -appended_part_as_gpt \
        -b boot/grub/bios.img -c boot/boot.cat -no-emul-boot -boot-load-size 4 \
        -boot-info-table --grub2-boot-info \
        -eltorito-alt-boot -e '--interval:appended_partition_2:all::' -no-emul-boot \
        "$IMG"
    (cd "$SEDA_OUT" && sha256sum "$(basename "$ISO")" > "$(basename "$ISO").sha256")
    cp "$IMG/casper/filesystem.manifest" "${ISO%.iso}.manifest"
    # Rend les fichiers à la personne qui a lancé sudo.
    [ -z "${SUDO_UID:-}" ] || chown -R "$SUDO_UID:${SUDO_GID:-$SUDO_UID}" "$SEDA_OUT"
}

verifier
case "${1:-tout}" in
    tout)
        [ "$SEDA_DESKTOP" != cosmic ] || scripts/atelier.sh
        systeme
        ;;
    image) [ -d "$ROOT/usr" ] || erreur "aucun système construit dans $ROOT" ;;
    *) erreur "option inconnue : $1" ;;
esac
image
etape "Terminé : $ISO ($(du -h "$ISO" | cut -f1))"
