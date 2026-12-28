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
| `Super` | Toutes les fenêtres ouvertes (réglable dans Apparence) |
| `Super+Espace` | Recherche |
| `Super+A` | Toutes les applis |
| `Super+W` | Vue des espaces de travail |
| `Super+Entrée` ou `Super+T` | Terminal |
| `Super+E` ou `Super+F` | Fichiers |
| `Super+B` | Navigateur |
| `Super+C` | Éditeur de texte |
| `Super+Maj+I` | Réglages |
| `Ctrl+Maj+Échap` | Moniteur système |
| `Super+Échap` | Verrouiller |

| Fenêtres | Action |
|---|---|
| `Super+Q` | Fermer |
| `Super+M` | Agrandir |
| `Super+N` | Réduire |
| `Super+Ctrl+F` | Plein écran |
| `Super+flèches` | Passer d'une fenêtre à l'autre |
| `Super+Maj+flèches` | Déplacer la fenêtre |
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
| `Ctrl+3` / `Ctrl+4` | Galerie / Colonnes |
| `Ctrl+1` / `Ctrl+2` | Liste / Grille |
| `F4` | Ouvrir ou fermer le terminal |
| `Ctrl+F` | Chercher, ou aller à une adresse (`/etc`, `~/Images`) |
| `Espace` | Aperçu en grand |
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
