# Développer Seda OS

Pour découvrir Seda, commence par le [README](../README.md).

## Construire l'ISO

Il faut un Linux de la famille Ubuntu ou Debian (Zorin convient), 40 Go libres et [Rust](https://rustup.rs) 1.93 ou plus récent.

```sh
sudo make deps   # une seule fois
make iso         # crée out/seda-os-0.7-amd64.iso
make vm          # l'essaie dans une machine virtuelle
```

| Commande | Effet |
|---|---|
| `make test` | vérifie les scripts, le terminal et le code Rust |
| `make atelier` | recompile seulement les programmes COSMIC modifiés |
| `make theme` | régénère le thème après un changement de couleurs |
| `sudo ./build.sh image` | refait l'ISO sans réinstaller les paquets |
| `sudo SEDA_DESKTOP=aucun ./build.sh` | version console, pour tester le démarrage |


## Mises à jour et copies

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
| Les outils de base du terminal | `config/packages/outils.list` **et** `paquets/seda-bureau.control` |
| Le navigateur de Bulle | `rootfs/usr/share/seda/bulle/` |
| Ce que la sauvegarde ignore, et combien de versions elle garde | `crates/seda/src/sauvegarde.rs` |
| Les sites proposés, et l'allure de leur fenêtre | `crates/seda/src/sites.rs`, `rootfs/usr/share/seda/site/` |
| Les outils et cibles du Labo | `crates/seda/src/labo.rs` |
| Les pilotes et firmwares | `config/packages/materiel.list`, contrôlés par `config/materiel.txt` |
| Le shell du terminal | `rootfs/etc/seda/zshrc` |
| Les huit couleurs | `branding/couleurs.py`, puis `soie.py` et `icones.py` |
| Le logo, les icônes, les fonds | `branding/generate.py`, `icones.py`, `soie.py` |
| La barre et le dock | `rootfs/usr/local/share/cosmic/` |
| Le menu et l'écran de démarrage | `branding/demarrage.py`, `rootfs/usr/share/plymouth/themes/seda/` |
| L'installateur | `rootfs-essai/etc/calamares/`, `rootfs-essai/usr/share/calamares/branding/seda/` |

`rootfs/` part dans les paquets, donc aussi dans les mises à jour. `rootfs-image/` n'est copié qu'à la construction. `rootfs-essai/` n'existe que sur la clé et disparaît à l'installation.


## Lanceur et centre de contrôle

`seda-volets` tourne en fond de session, prêt à s'ouvrir tout de suite :

```sh
seda-volets lanceur     # toutes les applis, recherche, calcul, fichiers (Super+Espace)
seda-volets controle    # Wi-Fi, Bluetooth, son, luminosité, énergie (Super+Maj+C)
```

Ils sont aussi dans la barre. S'ils ne répondent pas, ceux de COSMIC s'ouvrent à la place.


## La commande `seda`

Compte de la clé d'essai : **seda**, mot de passe **seda**.

Elle fait la même chose que l'appli **Apparence Seda** :

```sh
seda mode sombre|clair          # Soie noire ou Aube
seda couleur emeraude           # violet, nuit, ciel, emeraude, ambre, rose, corail, graphite
seda transition cube            # cube, vague, carrousel, glissement
seda disposition dock|barre|orbe  # barre et dock, barre unique, ou applis en cercle
seda effets complets|legers     # verre dépoli, ou fluidité maximale
seda super fenetres|recherche   # touche Super : toutes les fenêtres, ou la recherche
seda alt-tab cartes             # cartes, carrousel, grille, liste
seda retablir                   # couleurs, fonds, icônes et polices d'origine
seda bulle <lien ou fichier>    # espace jetable (seda bulle --aide)
seda reseau                     # applis coupées. couper <appli>, rendre <appli>
seda labo                       # terminal du Labo
seda sauvegarde                 # état. maintenant, versions
seda oled oui|non               # protection des écrans OLED
seda materiel                   # son, micro, écrans, Wi-Fi et pilotes
seda info                       # résumé de la machine
```


## Si les Réglages de COSMIC remettent leur thème

« Rétablir par défaut » revient à Seda, de deux façons :

- nos seize modèles (`CosmicThemeBundle.seda-*`, produits par `make theme`) remplacent ceux de COSMIC dans ses réglages
- `seda-volets` surveille les deux thèmes et appelle `seda reparer` si celui de COSMIC revient quand même

Un thème retouché à la main n'est pas touché.

## Programmes COSMIC modifiés

`patchs/` contient nos changements, appliqués à une version exacte de COSMIC (`config/seda.conf`) :

- **cosmic-comp** : transitions Cube, Vague de soie et Carrousel, vue de toutes les fenêtres, Alt+Tab visuel, touche Super maintenue pour la roue, réglage des écrans externes (`src/backend/kms/seda_ecrans.rs`), place des fenêtres par écran (`seda_places.rs`), grille (`seda_grille.rs`), protection OLED (`seda_oled.rs`). S'il plante trois fois en une minute, le système revient seul à l'original.
- **cosmic-files** : vues Galerie et Colonnes, barre unique, barre latérale en icônes, terminal intégré, aperçu rapide avec Espace. Les opérations sur les fichiers restent celles de COSMIC.
- **cosmic-term** : styles Voile, Fil et Rideau (`src/seda.rs` pour les commandes et le fil, `src/seda_vue.rs` pour le reste). Le shell signale chaque commande par un lien invisible dans la grille et par le titre de la fenêtre : le terminal ne lit que les lignes affichées, même après 100 000 lignes de sortie.
- **cosmic-greeter** : écrans de connexion et de verrouillage Seda. La vérification du mot de passe reste celle de COSMIC. L'empreinte digitale s'y ajoute au verrouillage.
- **cosmic-panel** : la touche Alt Gr marche dans les fenêtres de la barre, par exemple pour un mot de passe Wi-Fi.

Pour passer à une nouvelle version : cloner les cinq dépôts à la version voulue, y appliquer les patchs, corriger, puis `scripts/refaire-patchs.sh <dossier>`.

Gestes et raccourcis : voir [raccourcis.md](raccourcis.md). Sécurité : voir [SECURITY.md](../SECURITY.md).

