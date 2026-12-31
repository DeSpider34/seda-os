# Gestes et raccourcis

## Pavé tactile

| Geste | Action |
|---|---|
| 3 doigts vers le haut | Vue de tous les espaces de travail |
| 3 doigts vers le bas | Recherche |
| 3 doigts vers la gauche | Fenêtres ouvertes |
| 3 doigts vers la droite | Terminal |
| 4 doigts vers la gauche ou la droite | Changer d'espace de travail |
| 4 doigts vers le haut | Fichiers |
| 4 doigts vers le bas | Capture d'écran |
| Pincer (3 doigts ou plus) | Toutes les applis |
| Écarter (3 doigts ou plus) | Réglages |
| Poser 3 doigts une demi-seconde | Lecture ou pause |
| Poser 4 doigts une demi-seconde | Couper ou rétablir le micro |

Pour changer un geste, crée `~/.config/seda/gestes.toml` :

```toml
[gestes]
3-droite = ["firefox", "--new-window"]
4-haut = "verrouiller"
```

Puis `systemctl --user restart seda-gestes`. La liste des actions est dans `/etc/seda/gestes.toml`.

## Clavier

`Super` est la touche Windows.

| Raccourci | Action |
|---|---|
| `Super` | Toutes les fenêtres ouvertes (réglable dans Apparence Seda) |
| `Super+Espace` ou `Super+A` | Lanceur : applis, recherche, calcul, fichiers |
| `Super+V` | Presse-papiers : flèches, `Entrée` colle, `Suppr` oublie |
| `Super+W` | Vue des espaces de travail |
| `Super+Entrée` ou `Super+T` | Terminal |
| `Super+²` | Rideau : le terminal descend du haut de l'écran, puis remonte |
| `Super+E` ou `Super+F` | Fichiers |
| `Super+B` | Navigateur |
| `Super+C` | Éditeur de texte |
| `Super+Maj+C` | Centre de contrôle |
| `Super+Maj+I` | Réglages |
| `Ctrl+Maj+Échap` | Moniteur système |
| `Super+Échap` | Verrouiller |

### Avec l'Orbe

| Raccourci | Action |
|---|---|
| `Super` maintenue | Ouvre la roue. Relâcher ouvre l'appli choisie |
| `Super+Z` `E` `D` `C` `X` `W` `Q` `A` | L'appli du fil : en haut, puis dans le sens des aiguilles |
| La même touche encore, ou `Haut` | Plus loin sur le fil : dossiers, pages, nouvelle fenêtre |
| `Gauche` / `Droite` | Tourner la roue |
| `Échap` | Fermer la roue |
| Une lettre, sur le bureau vide | Recherche |

Dans cette disposition, `Super+Q` ne ferme plus la fenêtre : utilise `Alt+F4`. `Super+E`, `W`, `X`, `C` et `A` ouvrent aussi l'appli de leur fil. L'appui bref sur `Super` montre toujours les fenêtres.

| Fenêtres | Action |
|---|---|
| `Super+Q` | Fermer |
| `Super+M` | Agrandir |
| `Super+N` | Réduire |
| `Super+Ctrl+F` | Plein écran |
| `Super+flèches` | Passer d'une fenêtre à l'autre |
| `Super+Maj+flèches` | Déplacer la fenêtre |
| Tirer une fenêtre vers le haut | La poser dans une case de la grille |
| `Super+Ctrl+G` | Case suivante de la grille (`Super+Ctrl+Maj+G` : la précédente) |
| `Super+Y` | Rangement automatique des fenêtres |
| `Super+Maj+G` | Garder la fenêtre sur tous les espaces |
| `Alt+Tab` | Changer de fenêtre, en images (`Alt+Maj+Tab` dans l'autre sens) |

| Espaces de travail | Action |
|---|---|
| `Super+1` à `Super+9` | Aller à l'espace (rangée AZERTY, sans Maj) |
| `Super+Maj+1` à `9` | Y envoyer la fenêtre |
| `Super+Ctrl+gauche` ou `droite` | Espace précédent ou suivant |

| Écran et son | Action |
|---|---|
| `Super+Maj+S` ou `Impr. écran` | Capture |
| `Super+P` | Choisir l'affichage (écran externe) |
| `Super+;` et `Super+,` | Zoomer, dézoomer |
| `Super+Ctrl+P` | Lecture ou pause |
| `Super+Ctrl+N` et `Super+Ctrl+B` | Piste suivante, précédente |
| `Super+Ctrl+M` | Couper le micro |
| `Super+Maj+Espace` | Langue du clavier |

## Explorateur de fichiers

| Raccourci | Action |
|---|---|
| Clic droit, « Ouvrir dans une bulle » | Ouvre le fichier dans un espace jetable |
| `Ctrl+3` / `Ctrl+4` | Galerie / Colonnes |
| `Ctrl+1` / `Ctrl+2` | Liste / Grille |
| `F4` | Ouvrir ou fermer le terminal |
| `Ctrl+F` | Chercher, ou aller à une adresse (`/etc`, `~/Images`) |
| `Espace` | Aperçu rapide : images, vidéos, PDF, textes, dossiers. Les flèches passent au suivant, `Espace` ou `Échap` ferme |
| `Gauche` / `Droite` en colonnes | Remonter / ouvrir le dossier |
| `Ctrl+T`, `Ctrl+W` | Nouvel onglet, fermer l'onglet |

## Terminal

| Raccourci | Action |
|---|---|
| `Tab` | Accepter la suggestion grise, ou compléter |
| `Haut` / `Bas` | Chercher les commandes qui commencent pareil |
| `Ctrl+R` | Recherche floue dans l'historique |
| `Ctrl+T` | Insérer un fichier trouvé par recherche floue |
| `Alt+C` | Aller dans un dossier trouvé par recherche floue |
| `z nom` | Sauter vers un dossier déjà visité |
| `ll`, `la`, `arbre` | Listes détaillées, avec cachés, en arbre |
| Espace avant la commande | Ne pas l'enregistrer dans l'historique |
