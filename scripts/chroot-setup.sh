#!/bin/bash
# Exécuté À L'INTÉRIEUR du futur système par build.sh.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive DEBCONF_NONINTERACTIVE_SEEN=true LC_ALL=C HOME=/root

paquets() { sed -e 's/#.*//' -e '/^[[:space:]]*$/d' "$@"; }

listes=(/seda-build/packages/base.list /seda-build/packages/live.list)
[ "$SEDA_DESKTOP" = cosmic ] && listes+=(/seda-build/packages/cosmic.list /seda-build/packages/outils.list /seda-build/packages/materiel.list)

# Réseau capricieux : on réessaie au lieu de rester bloqué.
cat > /etc/apt/apt.conf.d/99seda-build <<EOF
Acquire::Retries "5";
Acquire::http::Timeout "30";
Acquire::https::Timeout "30";
APT::Update::Error-Mode "any";
EOF

# D'abord Ubuntu seul (HTTP signé), pour obtenir les certificats : sans eux,
# les dépôts HTTPS de COSMIC et de Firefox sont injoignables.
apt-get update -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources -o Dir::Etc::sourceparts=/dev/null
apt-get -y install --no-install-recommends ca-certificates
[ -s /etc/ssl/certs/ca-certificates.crt ] || { echo "Erreur : certificats absents" >&2; exit 1; }

# Puis tous les dépôts. Le moindre dépôt injoignable arrête la construction.
apt-get update
if [ "$SEDA_DESKTOP" = cosmic ]; then
    # Le dépôt System76 contient des paquets « essentiels » (pop-default-settings...)
    # qu'apt exige d'installer dès qu'il les voit, même avec une priorité négative.
    # « Include » rend invisible tout ce qui n'est pas COSMIC ou sa dépendance.
    depot=/etc/apt/sources.list.d/cosmic.sources
    # shellcheck disable=SC2016
    index="$(apt-get indextargets -o Dir::Etc::sourcelist="$depot" -o Dir::Etc::sourceparts=/dev/null \
        --format '$(FILENAME)' 'Created-By: Packages')"
    [ -n "$index" ] || { echo "Erreur : index du dépôt COSMIC introuvable" >&2; exit 1; }
    mapfile -t index <<< "$index"
    autorises="$(/usr/lib/apt/apt-helper cat-file "${index[@]}" | sed -n 's/^Package: //p' | sort -u |
        grep -xE 'cosmic-.*|xdg-desktop-portal-cosmic|pop-(launcher|fonts|icon-theme|sound-theme)|adw-gtk3|appstream-data-pop' |
        tr '\n' ' ')" || true
    [ -n "$autorises" ] || { echo "Erreur : aucun paquet COSMIC dans le dépôt" >&2; exit 1; }
    printf 'Include: %s\n' "${autorises% }" >> "$depot"
    apt-get update
    v="$(apt-cache policy pop-default-settings)"
    [ -z "$v" ] || { echo "Erreur : pop-default-settings encore visible" >&2; exit 1; }
    echo "Paquets System76 autorisés : $(wc -w <<< "$autorises")"

    for p in cosmic-session firefox; do
        v="$(apt-cache policy "$p" | awk '/Candidate:/{print $2}')"
        case "$v" in
            ''|'(none)'|*snap*) echo "Erreur : $p introuvable dans son dépôt officiel (vu : ${v:-rien})" >&2; exit 1 ;;
            *) echo "Trouvé : $p $v" ;;
        esac
    done
fi

# Essai à blanc : un conflit se voit ici, avant de télécharger quoi que ce soit.
mapfile -t liste < <(paquets "${listes[@]}")
if ! apt-get -s install --no-install-recommends "${liste[@]}" > /tmp/essai 2>&1; then
    tail -n 40 /tmp/essai >&2
    echo "Erreur : les paquets demandés ne sont pas compatibles entre eux" >&2
    exit 1
fi
echo "Dépendances compatibles : $(grep -c '^Inst' /tmp/essai) paquets à installer"

# Image de démarrage : en attente pendant l'installation. Chaque paquet la referait, et
# certains échouent en cherchant le noyau de la machine qui construit l'ISO.
dpkg-divert --quiet --local --rename --divert /usr/sbin/update-initramfs.seda --add /usr/sbin/update-initramfs
printf '#!/bin/sh\nexit 0\n' > /usr/sbin/update-initramfs
chmod 755 /usr/sbin/update-initramfs

apt-get -y dist-upgrade
apt-get -y -o Dpkg::Options::=--force-confold install --no-install-recommends "${liste[@]}"

# --- Identité. dpkg-divert empêche une mise à jour de remettre celle d'Ubuntu.
for f in /usr/lib/os-release /etc/lsb-release /etc/issue /etc/issue.net; do
    [ -e "$f" ] && dpkg-divert --quiet --local --rename --divert "$f.ubuntu" --add "$f"
done
ln -sf ../usr/lib/os-release /etc/os-release
cat > /etc/lsb-release <<EOF
DISTRIB_ID=Seda
DISTRIB_RELEASE=$SEDA_VERSION
DISTRIB_CODENAME=$SEDA_SUITE
DISTRIB_DESCRIPTION="Seda OS $SEDA_VERSION"
EOF
printf 'Seda OS %s \\n \\l\n\n' "$SEDA_VERSION" > /etc/issue
printf 'Seda OS %s\n' "$SEDA_VERSION" > /etc/issue.net
# Nos paquets reprennent les fichiers déjà posés. os-release vient de seda-bureau.
nos=(/seda-build/seda-theme_*.deb /seda-build/seda-bureau_*.deb)
[ "$SEDA_DESKTOP" != cosmic ] || nos+=(/seda-build/seda-cosmic_*.deb)
dpkg --install --force-confnew "${nos[@]}"
grep -q '^ID=seda$' /usr/lib/os-release || { echo "Erreur : identité du système absente" >&2; exit 1; }
dpkg --audit
# Version livrée dans l'image : « apt upgrade » ne les considère pas comme retirables.
apt-mark manual seda-theme seda-bureau >/dev/null
echo seda > /etc/hostname
printf '127.0.0.1 localhost\n127.0.1.1 seda\n::1 localhost ip6-localhost ip6-loopback\n' > /etc/hosts

# --- Langue et heure
sed -i -E 's/^# *((fr_FR|en_US)\.UTF-8 UTF-8)/\1/' /etc/locale.gen
locale-gen
update-locale LANG=fr_FR.UTF-8
ln -sf /usr/share/zoneinfo/Europe/Paris /etc/localtime
echo Europe/Paris > /etc/timezone

# --- Invite de commande
# shellcheck disable=SC2016
printf '\n# Invite de commande Seda\n[ -r /etc/seda/bashrc ] && . /etc/seda/bashrc\n' >> /etc/skel/.bashrc

# --- Terminal : zsh pour les comptes créés ensuite. Les scripts restent en sh et bash.
sed -i -E 's|^#? *DSHELL=.*|DSHELL=/usr/bin/zsh|' /etc/adduser.conf
grep -q '^DSHELL=/usr/bin/zsh' /etc/adduser.conf || echo 'DSHELL=/usr/bin/zsh' >> /etc/adduser.conf
if [ -f /etc/default/useradd ]; then sed -i -E 's|^#? *SHELL=.*|SHELL=/usr/bin/zsh|' /etc/default/useradd; fi
# zsh ne lit pas /etc/profile, dont dépendent Flatpak et d'autres.
printf "\n# Seda : mêmes réglages de session qu'avec bash\nemulate sh -c '. /etc/profile'\n" >> /etc/zsh/zprofile

# --- Matériel
if [ "$SEDA_DESKTOP" = cosmic ]; then
    noyau="$(find /boot -name 'vmlinuz-*' -printf '%f\n' | sed 's/^vmlinuz-//')"
    [ "$(wc -w <<< "$noyau")" = 1 ] || { echo "Erreur : il faut un seul noyau, trouvé : $noyau" >&2; exit 1; }
    # Un réglage audio forcé suffit à rendre muet un portable récent.
    if grep -rE '^[^#]*(dsp_driver|dmic_detect)=' /etc/modprobe.d /usr/lib/modprobe.d /etc/default/grub* 2>/dev/null; then
        echo "Erreur : option audio forcée (ci-dessus)" >&2
        exit 1
    fi
    manque=0
    while read -r motif role; do
        [ -n "$motif" ] || continue
        # shellcheck disable=SC2086
        if ! compgen -G "/usr/lib/${motif/NOYAU/$noyau}" > /dev/null; then
            echo "Erreur : $role absent ($motif)" >&2
            manque=1
        fi
    done < /seda-build/materiel.txt
    [ "$manque" = 0 ] || exit 1
    for p in /usr/local/lib/seda/cosmic-comp /usr/local/lib/seda/cosmic-greeter /usr/local/lib/seda/cosmic-panel \
        /usr/local/bin/cosmic-files /usr/local/bin/cosmic-term /usr/local/bin/seda-volets /usr/local/bin/seda-apparence /usr/local/sbin/seda-copies; do
        if ldd "$p" | grep "not found"; then
            echo "Erreur : bibliothèque absente pour $p" >&2
            exit 1
        fi
    done
    echo "Matériel : noyau $noyau, pilotes et firmwares présents"
fi

# --- Sécurité
sed -i 's/^ENABLED=.*/ENABLED=yes/' /etc/ufw/ufw.conf
systemctl enable ufw apparmor NetworkManager systemd-resolved
passwd --lock root
systemctl enable seda-live-session.service
# Réglages propres à la clé d'essai : casper attend ce dossier.
mkdir -p /var/crash
chmod 3777 /var/crash
# casper relisait toute la clé à chaque démarrage pour en vérifier les fichiers : plusieurs
# minutes de lecture qui ralentissaient tout. La somme SHA-256 de l'ISO suffit.
systemctl mask casper-md5check.service
# Ne sert qu'avec le pilote NVIDIA officiel : « seda-pilotes » le réactive.
if [ -f /usr/lib/systemd/system/gpu-manager.service ]; then systemctl disable gpu-manager.service; fi

# --- Bureau
if [ "$SEDA_DESKTOP" = cosmic ]; then
    systemd-sysusers
    id cosmic-greeter >/dev/null || { echo "Erreur : compte cosmic-greeter absent" >&2; exit 1; }
    [ -f /usr/lib/systemd/system/cosmic-greeter.service ] ||
        { echo "Erreur : service cosmic-greeter absent" >&2; exit 1; }
    mkdir -p /etc/X11
    echo /usr/bin/cosmic-greeter > /etc/X11/default-display-manager
    ln -sf /usr/lib/systemd/system/cosmic-greeter.service /etc/systemd/system/display-manager.service
    systemctl set-default graphical.target
    flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo ||
        echo "ATTENTION : Flathub non ajouté" >&2
else
    systemctl set-default multi-user.target
fi

# Image de démarrage : clavier et écran graphique, pour la phrase de passe du disque.
sed -i 's/^#\?KEYMAP=.*/KEYMAP=y/' /etc/initramfs-tools/initramfs.conf
grep -q '^KEYMAP=y' /etc/initramfs-tools/initramfs.conf || echo 'KEYMAP=y' >> /etc/initramfs-tools/initramfs.conf

rm -f /usr/sbin/update-initramfs
dpkg-divert --quiet --local --rename --divert /usr/sbin/update-initramfs.seda --remove /usr/sbin/update-initramfs
for n in /boot/vmlinuz-*; do update-initramfs -c -k "${n#*vmlinuz-}"; done
if [ ! -s /boot/vmlinuz ] || [ ! -s /boot/initrd.img ]; then
    echo "Erreur : noyau ou image de démarrage absent" >&2
    exit 1
fi

# L'installateur retire ses paquets à la fin : rien d'important ne doit partir avec.
retires="$(apt-get -s -o APT::Get::AutomaticRemove=true purge casper calamares squashfs-tools | awk '/^(Purg|Remv)/{print $2}')"
for p in sudo sudo-rs plymouth cosmic-session cosmic-greeter network-manager btrfs-progs cryptsetup-initramfs shim-signed; do
    if printf '%s\n' "$retires" | grep -qx "$p"; then
        echo "Erreur : l'installateur retirerait $p" >&2
        exit 1
    fi
done

# --- Nettoyage : rien de propre à cette machine ne doit rester dans l'image
apt-get -y autoremove --purge
rm -f /etc/apt/apt.conf.d/99seda-build
rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* /var/log/*.log /var/log/apt/*
rm -f /etc/ssh/ssh_host_* /var/lib/dbus/machine-id /var/lib/systemd/random-seed
: > /etc/machine-id
# Au premier démarrage, systemd reconstruit l'index des bibliothèques, des périphériques et
# des journaux s'il croit que /usr a changé. Sur la clé, chaque démarrage est le premier.
# Tout ce qu'il aurait fait à ce moment-là est donc fait ici, comptes système compris.
systemd-sysusers
ldconfig
systemd-hwdb update --usr || true
journalctl --update-catalog || true
touch /usr
for d in /etc /var; do
    printf '# Ce fichier est écrit par systemd-update-done.\n' > "$d/.updated"
    touch -r /usr "$d/.updated"
done
