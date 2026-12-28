# Seda OS

Une distribution Linux fluide, épurée et sécurisée par défaut, par **DeSpider**.
*Seda* veut dire « soie ».

Base Ubuntu 26.04 LTS, bureau [COSMIC](https://github.com/pop-os/cosmic-epoch) écrit en Rust, outils Seda écrits en Rust.

> **Version 0.4, expérimentale.** L'ISO s'essaie en machine virtuelle ou sur clé USB, puis s'installe sur le disque. Sauvegarde tes fichiers avant.

## Construire l'ISO

Il faut un Linux de la famille Ubuntu ou Debian (Zorin convient), 40 Go libres et [Rust](https://rustup.rs) 1.93 ou plus récent.

```sh
sudo make deps   # une seule fois
make iso         # crée out/seda-os-0.4-amd64.iso
make vm          # l'essaie dans une machine virtuelle
```

| Commande | Effet |
|---|---|
| `make test` | vérifie les scripts, le terminal et le code Rust |
| `make atelier` | recompile seulement le bureau et l'explorateur modifiés |
| `make theme` | régénère le thème après un changement de couleurs |
| `sudo ./build.sh image` | refait l'ISO sans réinstaller les paquets |
| `sudo SEDA_DESKTOP=aucun ./build.sh` | version console, pour tester le démarrage |

## Installer

Démarre sur la clé, puis clique sur **Installer Seda OS** (fenêtre de bienvenue ou dock). L'installateur propose d'effacer le disque, de s'installer à côté d'un autre système, de remplacer une partition ou de tout régler à la main. Le chiffrement du disque est coché d'office : la phrase de passe est demandée à chaque démarrage, et **personne ne peut la récupérer** si tu l'oublies.

Avant un dual boot avec Windows : désactive BitLocker et le démarrage rapide, et garde une sauvegarde. À côté d'un autre Ubuntu ou de Zorin, les deux systèmes partagent le même dossier de démarrage : le menu affiché est celui du dernier qui l'a mis à jour. Il propose les deux.

## Mises à jour

L'appli **Mises à jour** installe tout en un clic : Ubuntu, COSMIC, Firefox et Seda. Une copie du système est faite juste avant. Si quelque chose casse, choisis « Restaurer une version plus ancienne » dans le menu de démarrage (touche `Échap` pendant l'allumage s'il n'apparaît pas). Tes documents ne bougent pas. Les copies demandent un disque en btrfs, ce que l'installateur fait d'office.

```sh
sudo seda-copies liste        # copies disponibles
sudo seda-copies creer essai  # en faire une à la main
```

### Publier une mise à jour de Seda

Les paquets sont signés sur ton PC et servis par GitHub Pages. À faire une seule fois, après avoir envoyé le code sur la branche `main` :

```sh
make cle       # crée la clé dans ~/.config/seda-os/cle, à sauvegarder sur une clé USB
make publier   # signe et envoie les paquets sur la branche gh-pages
```

Active ensuite GitHub Pages sur la branche `gh-pages` (Settings → Pages), **puis** construis l'ISO : elle embarque la partie publique de la clé. Pour chaque mise à jour, augmente `SEDA_VERSION` dans `config/seda.conf` et relance `make publier`.

La clé privée ne doit jamais aller sur GitHub : qui la possède peut installer ce qu'il veut sur tous les PC Seda.

## Où changer quoi

| Pour changer | Fichier |
|---|---|
| Les couleurs et arrondis | `crates/seda-theme/src/lib.rs`, puis `make theme` |
| Les gestes | `rootfs/etc/seda/gestes.toml` |
| Les raccourcis | `scripts/raccourcis.py` |
| Les applis installées | `config/packages/` |
| Les pilotes et firmwares | `config/packages/materiel.list`, contrôlés par `config/materiel.txt` |
| Le terminal | `rootfs/etc/seda/zshrc` |
| Les huit couleurs | `branding/couleurs.py`, puis `soie.py` et `icones.py` |
| Le logo, les icônes, les fonds | `branding/generate.py`, `icones.py`, `soie.py` |
| La barre et le dock | `rootfs/usr/local/share/cosmic/` |
| Le menu et l'écran de démarrage | `branding/demarrage.py`, `rootfs/usr/share/plymouth/themes/seda/` |
| L'installateur | `rootfs-essai/etc/calamares/`, `rootfs-essai/usr/share/calamares/branding/seda/` |

`rootfs/` part dans les paquets, donc aussi dans les mises à jour. `rootfs-image/` n'est copié qu'à la construction. `rootfs-essai/` n'existe que sur la clé et disparaît à l'installation.

## Apparence

Compte de la clé d'essai : **seda**, mot de passe **seda**.

L'appli **Apparence**, dans le dock, règle tout en un clic. La commande `seda` fait la même chose :

```sh
seda mode sombre|clair          # Soie noire ou Aube
seda couleur emeraude           # violet, nuit, ciel, emeraude, ambre, rose, corail, graphite
seda transition cube            # cube, vague, carrousel, glissement
seda disposition dock|barre     # barre fine et dock, ou barre unique en bas
seda effets complets|legers     # verre dépoli, ou fluidité maximale
seda super fenetres|recherche   # touche Super : toutes les fenêtres, ou la recherche
seda alt-tab cartes             # cartes, carrousel, grille, liste
seda materiel                   # son, micro, écrans, Wi-Fi et pilotes
seda info                       # résumé de la machine
```

## Programmes COSMIC modifiés

`patchs/` contient nos changements, appliqués à une version exacte de COSMIC (`config/seda.conf`) :

- **cosmic-comp** : transitions Cube, Vague de soie et Carrousel, vue de toutes les fenêtres, Alt+Tab visuel. S'il plante trois fois en une minute, le système revient seul à l'original.
- **cosmic-files** : vues Galerie et Colonnes, barre unique, barre latérale en icônes, terminal intégré. Les opérations sur les fichiers restent celles de COSMIC.
- **cosmic-greeter** : écrans de connexion et de verrouillage Seda. Seul l'affichage change, la vérification du mot de passe reste celle de COSMIC.

Pour passer à une nouvelle version : cloner les trois dépôts à la version voulue, y appliquer les patchs, corriger, puis `scripts/refaire-patchs.sh <dossier>`.

Gestes et raccourcis : voir [docs/raccourcis.md](docs/raccourcis.md). Sécurité : voir [SECURITY.md](SECURITY.md).

## Feuille de route

- [x] 0.1 : ISO d'essai, gestes, raccourcis, socle de sécurité
- [x] 0.2 : nouvelle identité, modes sombre et clair, deux dispositions
- [x] 0.3 : huit couleurs, transitions 3D, terminal zsh, nouvel explorateur, compatibilité matérielle
- [x] 0.4 : installateur avec chiffrement du disque, mises à jour signées, retour en arrière, écrans de démarrage et de connexion Seda
- [ ] 0.5 : lanceur d'applis Seda, centre de sécurité (Rust)
- [ ] 0.6 : ISO signées, audit CIS

## Licence

GPL-3.0. Police Figtree : licence SIL OFL 1.1. Seda OS est un projet indépendant, non affilié à Canonical ni à System76. Ubuntu est une marque de Canonical Ltd. COSMIC et Pop!_OS sont des projets de System76.
