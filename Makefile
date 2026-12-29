# Trouve Rust même si le terminal n'a pas encore été relancé.
export PATH := $(HOME)/.cargo/bin:$(PATH)
SEDA_MIRROR ?=

.PHONY: iso atelier rust paquets cle publier deps test theme vm clean

iso: rust            ## Construit l'ISO complète
	sudo SEDA_MIRROR="$(SEDA_MIRROR)" ./build.sh

rust:                ## Compile les programmes Seda
	cargo build --release --locked -p seda -p seda-gestes -p seda-copies -p seda-apparence -p seda-volets \
		-p seda-bulle -p seda-sentinelle

paquets: rust        ## Fabrique les paquets de mise à jour (après « make atelier »)
	sudo SEDA_MIRROR="$(SEDA_MIRROR)" scripts/atelier.sh
	sudo scripts/paquets.sh
	sudo chown -R "$$(id -u):$$(id -g)" work/paquets

cle:                 ## Crée ta clé de signature (une seule fois, sur ce PC)
	scripts/depot.sh cle

publier: paquets     ## Signe les paquets et les met en ligne sur GitHub Pages
	scripts/depot.sh publier

deps:                ## Installe les outils nécessaires (Ubuntu, Zorin, Debian)
	DEBIAN_FRONTEND=noninteractive apt-get install -y debootstrap squashfs-tools xorriso grub-common grub-pc-bin \
		mtools dosfstools curl gnupg git patch ubuntu-keyring make shellcheck pkg-config \
		libinput-dev libudev-dev libxkbcommon-dev libwayland-dev build-essential qemu-system-x86 qemu-utils qemu-system-gui ovmf \
		zsh zsh-autosuggestions zsh-syntax-highlighting dpkg-dev apt-utils gpgv

test:                ## Vérifie le code
	shellcheck -x build.sh scripts/*.sh $$(grep -rlIE '^#!/bin/(ba)?sh' rootfs rootfs-essai paquets)
	python3 tests/verifier_rootfs.py
	python3 tests/verifier_zsh.py
	python3 tests/verifier_repli.py
	python3 tests/verifier_installation.py
	python3 tests/verifier_depot.py
	python3 tests/verifier_docs.py
	cargo test --locked
	cargo clippy --locked --all-targets -- -D warnings

theme:               ## Régénère le thème après un changement de couleurs
	rm -rf rootfs/usr/local/share/cosmic/com.system76.CosmicTheme.Dark* \
		rootfs/usr/local/share/cosmic/com.system76.CosmicTheme.Light* \
		rootfs/usr/local/share/cosmic/com.system76.CosmicThemeBundle.seda-*
	cargo run --locked -p seda-theme -- rootfs/usr/local/share

atelier:             ## Compile seulement le bureau et l'explorateur modifiés
	sudo SEDA_MIRROR="$(SEDA_MIRROR)" scripts/atelier.sh

vm:                  ## Lance l'ISO dans une machine virtuelle
	[ -f out/disque-vm.qcow2 ] || qemu-img create -q -f qcow2 out/disque-vm.qcow2 40G
	qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 6G -machine q35 \
		-bios /usr/share/ovmf/OVMF.fd -device virtio-vga,xres=1920,yres=1080 -display gtk,gl=off \
		-device virtio-tablet-pci -nic user,model=virtio \
		-drive file=out/disque-vm.qcow2,if=virtio,discard=unmap \
		-cdrom $$(ls -t out/seda-os-*.iso | head -1)

clean:               ## Supprime les fichiers de construction
	sudo rm -rf --one-file-system work out
