#!/usr/bin/env python3
"""Installateur, menu de démarrage et paquets : cohérence, sans toucher à un disque."""
import os
import re
import shutil
import subprocess
import tempfile
import xml.dom.minidom
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
E = RACINE / "rootfs-essai"
C = E / "etc/calamares"


def sh(commande, entree=""):
    r = subprocess.run(["sh", "-c", commande], input=entree, text=True, capture_output=True, timeout=30)
    assert r.returncode == 0, r.stderr
    return r.stdout


# --- Installateur : chaque étape configurée existe, et le chiffrement est proposé d'office.
reglages = (C / "settings.conf").read_text()
etapes = re.findall(r"^\s+- ([a-z@]+)$", reglages, re.M)
assert etapes.index("partition") < etapes.index("unpackfs") < etapes.index("shellprocess@finir")
assert etapes.index("shellprocess@finir") < etapes.index("initramfs") < etapes.index("bootloader") < etapes.index("umount")
partition = (C / "modules/partition.conf").read_text()
for voulu in ("preCheckEncryption: true", "luksGeneration: luks2", "defaultFileSystemType: btrfs",
              "initialPartitioningChoice: none", "allowManualPartitioning: true"):
    assert voulu in partition, voulu
boot = re.search(r"- name: seda-boot\n(.*?)- name", partition, re.S)[1]
assert "noEncrypt: true" in boot and "mountPoint: /boot" in boot
assert partition.count("noEncrypt: true") == 1, "seul /boot reste en clair"
montage = (C / "modules/mount.conf").read_text()
for volume in ("/@ }", "/@home }", "/@log }"):
    assert volume in montage, volume
utilisateurs = (C / "modules/users.conf").read_text()
assert "doAutologin: false" in utilisateurs and "setRootPassword: false" in utilisateurs
assert "minLength: 8" in utilisateurs and "allowWeakPasswords: false" in utilisateurs
# Calamares version Ubuntu : sans cette ligne, un mot de passe vide passe.
assert "allowWeakPasswordsDefault: true" in utilisateurs
assert {"squashfs-tools", "rsync"} <= set((E.parent / "config/packages/live.list").read_text().split())
marque = E / "usr/share/calamares/branding/seda"
desc = (marque / "branding.desc").read_text()
for image in re.findall(r": (\S+\.(?:png|qml))", desc):
    assert (marque / image).is_file(), image
qml = (marque / "show.qml").read_text()
assert qml.count("{") == qml.count("}") and "http" not in qml

# --- Fin d'installation : fstab et crypttab réécrits comme prévu.
script = (E / "usr/local/libexec/seda-finir-installation").read_text()
awk = re.findall(r"awk '([^\n]+)' /etc/(\w+) >", script)
regles = {fichier: regle for regle, fichier in awk}
assert set(regles) == {"fstab", "crypttab"}
fstab = """# commentaire
/dev/mapper/luks-1 /     btrfs subvol=/@,defaults,noatime,compress=zstd:1 0 0
/dev/mapper/luks-1 /home btrfs subvol=/@home,defaults,noatime 0 0
UUID=ab /boot ext4 defaults,noatime 0 2
"""
apres = sh(f"awk '{regles['fstab']}'", fstab)
assert "/ btrfs defaults,noatime,compress=zstd:1 0 0" in apres, apres
assert "subvol=/@home" in apres and "# commentaire" in apres and apres.count("\n") == 4
assert "/ btrfs defaults 0 0" in sh(f"awk '{regles['fstab']}'", "x / btrfs subvol=/@ 0 0\n")
crypt = sh(f"awk '{regles['crypttab']}'", "# <nom> <disque>\nluks-1 UUID=1 none \nluks-1 UUID=1 none luks\n")
assert crypt.splitlines()[1:] == ["luks-1 UUID=1 none luks,discard"] * 2, crypt

# --- Menu de démarrage : syntaxe GRUB vérifiée si l'outil est là.
grub = shutil.which("grub-script-check")
with tempfile.TemporaryDirectory() as d:
    d = Path(d)
    retour = (RACINE / "rootfs/etc/grub.d/12_seda_retour").read_text()
    lib = d / "grub-mkconfig_lib"
    lib.write_text('prepare_grub_to_access_device() { echo "search --no-floppy --fs-uuid --set=root ab"; }\n'
                   'make_system_path_relative_to_its_root() { echo "/@/boot"; }\n')
    faux = d / "bin"
    faux.mkdir()
    for nom, corps in (("stat", 'case "$*" in *"-f"*) echo btrfs;; *"/boot") echo 1;; *) echo 2;; esac'), ("probe", "echo /dev/sda1")):
        (faux / nom).write_text(f"#!/bin/sh\n{corps}\n")
        (faux / nom).chmod(0o755)
    copies = d / "seda-copies"
    copies.write_text("")
    copies.chmod(0o755)
    sortie = sh(f"PATH={faux}:$PATH pkgdatadir={d} grub_probe=probe sh -s",
                retour.replace("/usr/local/sbin/seda-copies", str(copies)))
    assert "for f in /seda/*/entree.cfg" in sortie and 'submenu "Restaurer une version plus ancienne"' in sortie, sortie
    iso = re.search(r'grub\.cfg" <<EOF\n(.*?)\nEOF\n', (RACINE / "build.sh").read_text(), re.S)[1]
    iso = iso.replace("$essai", "boot=casper").replace("\\$", "$")
    if grub:
        for nom, texte in (("retour", sortie), ("iso", iso)):
            f = d / nom
            f.write_text(texte)
            r = subprocess.run([grub, str(f)], capture_output=True, text=True)
            assert r.returncode == 0, f"{nom} : {r.stderr}"

# --- Paquets : /etc est protégé, et aucun fichier n'est livré deux fois.
for p in ("seda-theme", "seda-bureau", "seda-cosmic"):
    c = (RACINE / f"paquets/{p}.control").read_text()
    assert f"Package: {p}\n" in c and "Version:" not in c, "la version vient de config/seda.conf"
dossiers = [RACINE / x for x in ("rootfs", "rootfs-image", "rootfs-essai")]
listes = [{f.relative_to(r) for f in r.rglob("*") if f.is_file()} for r in dossiers]
assert not (listes[0] & listes[1] | listes[0] & listes[2] | listes[1] & listes[2])
retires = script
for f in listes[2]:
    if f.parts[0] == "etc" and f.parts[1] == "calamares" or "calamares" in f.parts or "casper-bottom" in f.parts:
        continue
    assert f"/{f}" in retires or f.name == "seda-finir-installation", f"/{f} resterait sur le disque"

xml.dom.minidom.parse(str(E / "usr/share/polkit-1/actions/org.seda.installer.policy"))
if node := shutil.which("node"):
    regle = (RACINE / "rootfs/usr/share/polkit-1/rules.d/60-seda-maj.rules").read_text()
    essai = """
const R = {NOT_HANDLED: 0, YES: 1, AUTH_SELF_KEEP: 2, AUTH_ADMIN_KEEP: 3}; let f;
const polkit = {Result: R, addRule: (x) => { f = x; }};
%s
const a = (unit, verb, id) => ({id: id || "org.freedesktop.systemd1.manage-units", lookup: (k) => ({unit, verb})[k]});
const moi = {active: true, local: true, isInGroup: (g) => g === "sudo"};
const verifier = (r, v, t) => { if (r !== v) { console.error(t, r); process.exit(1); } };
verifier(f(a("seda-listes.service", "start"), moi), R.YES, "listes");
verifier(f(a("seda-maj.service", "start"), moi), R.YES, "maj");
verifier(f(a("seda-maj.service", "stop"), moi), R.NOT_HANDLED, "arrêt");
verifier(f(a("ssh.service", "start"), moi), R.NOT_HANDLED, "autre service");
verifier(f(a("seda-maj.service", "start", "autre.action"), moi), R.NOT_HANDLED, "autre action");
verifier(f(a("seda-maj.service", "start"), {...moi, active: false}), R.NOT_HANDLED, "à distance");
verifier(f(a("seda-maj.service", "start"), {...moi, isInGroup: () => false}), R.AUTH_ADMIN_KEEP, "sans sudo");
for (const x of ["parefeu", "correctifs", "sans-empreinte-ecran", "sans-empreinte-sudo"])
    verifier(f(a(`seda-securite@${x}.service`, "start"), moi), R.YES, x);
for (const x of ["sans-ssh", "empreinte-ecran", "empreinte-sudo"])
    verifier(f(a(`seda-securite@${x}.service`, "start"), moi), R.AUTH_SELF_KEEP, x);
verifier(f(a("seda-securite@autre.service", "start"), moi), R.NOT_HANDLED, "action inconnue");
""" % regle
    r = subprocess.run([node, "-e", essai], capture_output=True, text=True)
    assert r.returncode == 0, r.stderr

# --- Centre de sécurité : chaque action a son droit, et sudo garde toujours le mot de passe.
aide = RACINE / "rootfs/usr/local/libexec/seda-securite"
actions = set(re.findall(r"^    ([a-z-]+)\)", aide.read_text(), re.M))
regle = (RACINE / "rootfs/usr/share/polkit-1/rules.d/60-seda-maj.rules").read_text()
assert actions == set(re.findall(r"seda-securite@([a-z-]+)\.service", regle)), actions
with tempfile.TemporaryDirectory() as t:
    t = Path(t)
    # Le vrai script, sans la vérification de root ni les droits d'écriture dans /etc.
    essai = t / "aide"
    essai.write_text(aide.read_text().replace('[ "$(id -u)" = 0 ] ||', "true ||"))
    env = {**os.environ, "SEDA_PAM_SUDO": str(t / "sudo"), "SEDA_TEMOINS": str(t / "temoins")}
    lancer = lambda *a: subprocess.run(["bash", str(essai), *a], env=env, capture_output=True, text=True).returncode
    depart = "#%PAM-1.0\nsession required pam_env.so\n@include common-auth\n@include common-account\n"
    (t / "sudo").write_text(depart)
    for _ in range(2):  # deux fois : la ligne ne doit pas se répéter
        assert lancer("empreinte-sudo") == 0
    lu = (t / "sudo").read_text()
    assert lu.count("pam_fprintd") == 1 and lu.index("pam_fprintd") < lu.index("@include common-auth")
    assert "sufficient" in lu and (t / "temoins/empreinte-sudo").exists()
    assert lancer("sans-empreinte-sudo") == 0
    assert (t / "sudo").read_text() == depart and not (t / "temoins/empreinte-sudo").exists()
    (t / "sudo").write_text("auth required autre.so\n")
    assert lancer("empreinte-sudo") != 0
    assert (t / "sudo").read_text() == "auth required autre.so\n" and not (t / "temoins/empreinte-sudo").exists()
    assert [f.name for f in t.glob("sudo.*")] == [], "fichier temporaire oublié"
    assert lancer("autre") == 2 and lancer() == 2
print("installation : installateur, menus, paquets et droits vérifiés")
