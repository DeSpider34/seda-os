<div align="center">

<img src="branding/logo.svg" width="110" alt="Logo de Seda OS : une toile d'araignée à huit fils">

# Seda OS

**Un système Linux tissé pour être beau, fluide et difficile à attaquer.**

*Seda* veut dire « soie ». Créé par **DeSpider**.

[Installer](docs/installation.md) · [Nouveautés](CHANGELOG.md) · [Raccourcis](docs/raccourcis.md) · [Sécurité](SECURITY.md) · [Développer](docs/developpement.md)

<img src="docs/images/orbe.webp" alt="Le bureau l'Orbe : huit applis en cercle autour de l'heure, sur un fond de soie violette">

</div>

> **Version 0.7, expérimentale.** Seda s'essaie sur clé USB, sans toucher au disque, puis s'installe. Sauvegarde tes fichiers avant.

## Pourquoi Seda ?

- **Une idée neuve du bureau.** Avec [l'Orbe](#lorbe-notre-façon-de-lancer-une-appli), tes applis sont dans des directions, pas dans une liste. Ta main les retient.
- **Fluide.** Animations dessinées par la carte graphique, peu de services en fond, et presque rien n'est redessiné au repos.
- **Sécurisé d'office.** Disque chiffré, pare-feu actif, applis cloisonnées, mises à jour signées : c'est réglé avant ton premier clic.
- **Fait pour les curieux de cyber.** [Bulle, Sentinelle et Labo](#trois-outils-pour-les-curieux) : ouvrir sans risque, voir qui parle à qui, s'entraîner.
- **Beau, et à ton goût.** Une seule direction artistique, du démarrage au terminal. Huit couleurs, deux modes, trois bureaux.
- **Du Rust à tous les étages visibles.** Le bureau, nos outils et même `sudo`. [Voici pourquoi](#pourquoi-rust-).
- **Réparable.** Une copie du système est faite avant chaque mise à jour. Un souci ? Tu reviens en arrière au démarrage.

## L'Orbe, notre façon de lancer une appli

Les araignées *orbitèles* tissent des toiles rondes. L'Orbe en est une : huit applis, une par fil, comme sur notre logo.

Un dock ou un menu demande de chercher une icône des yeux, puis de la viser. L'Orbe demande **une direction** : tes Fichiers sont en haut à droite, et ils y restent. Avec l'habitude, tu ne regardes plus.

| Garde `Super` appuyée : la roue s'ouvre | Insiste : tu vas plus loin sur le fil |
|---|---|
| ![La roue ouverte par-dessus les fenêtres](docs/images/roue.webp) | ![Les branches Documents, Images et Téléchargements](docs/images/roue-branches.webp) |

- **Au clavier, sans déplacer les mains.** Les huit touches autour du `S` sont les huit directions. `Super` + `E` ouvre l'appli en haut à droite.
- **Deux crans.** La même touche une deuxième fois va dans l'appli : un dossier, une page de réglages, une fenêtre privée.
- **Elle suit ce que tu fais.** Un fil *souple* se prête à une appli ouverte (Discord prend la place des Images), puis la rend. Un fil *fixe* ne bouge jamais.
- **À la souris, elle réagit à ton approche.** Chaque fil s'éclaire peu à peu quand le pointeur s'en approche.
- **La même forme partout.** Bureau vide ou dix fenêtres ouvertes : mêmes places, mêmes gestes.

![Un fil s'éclaire à l'approche de la souris](docs/images/orbe-lueur.webp)

Tu préfères un bureau classique ? La barre avec dock et la barre unique sont là aussi, à un clic.

## La soie comme direction artistique

Des fonds presque noirs, une matière qui accroche la lumière, une seule couleur qui guide l'œil. Les grands arrondis et le verre dépoli viennent de là. Rien ne clignote et rien n'est là pour décorer.

**Soie noire** le soir, **Aube** le jour, et huit couleurs qui changent tout d'un coup : fenêtres, icônes, fond d'écran, terminal.

![Les huit couleurs, en sombre et en clair](docs/images/couleurs.webp)

Tout se règle dans **Apparence Seda**, avec un aperçu de chaque choix. Et un bouton remet l'allure d'origine.

![L'appli Apparence Seda](docs/images/apparence.webp)

Entre deux bureaux, choisis ton animation : **Cube**, **Vague de soie**, **Carrousel** ou un simple glissement.

| Cube | Vague de soie | Carrousel |
|---|---|---|
| ![Transition en cube](docs/images/cube.webp) | ![Transition en vague](docs/images/vague.webp) | ![Transition en carrousel](docs/images/carrousel.webp) |

## Au quotidien

### Tout trouver
`Super` + `Espace` : applis, fichiers, calculs, réglages. Les recherches restent sur ton PC.

![Le lanceur](docs/images/lanceur.webp)

### Retrouver ce que tu as copié
`Super` + `V` montre tes dernières copies : textes, images, fichiers. Choisis, c'est collé. Tout reste en mémoire et s'efface à la fin de la session, et les mots de passe de ton gestionnaire n'y entrent pas.

![L'historique du presse-papiers](docs/images/copies.webp)

### Tout régler
Wi-Fi, Bluetooth, son, luminosité, énergie, capture, mode sombre : un seul volet.

![Le centre de contrôle](docs/images/controle.webp)

### Passer d'une fenêtre à l'autre
`Alt` + `Tab` montre tes fenêtres en images : cartes, carrousel, grille ou liste. Un appui bref sur `Super` les montre toutes d'un coup.

| `Alt` + `Tab` | `Super` |
|---|---|
| ![Alt+Tab en cartes](docs/images/alt-tab.webp) | ![Toutes les fenêtres ouvertes](docs/images/fenetres.webp) |

### Ranger ses fichiers
Vues Galerie et Colonnes, terminal intégré (`F4`), aperçu rapide avec `Espace`.

| Galerie | Colonnes |
|---|---|
| ![Explorateur en galerie](docs/images/fichiers.webp) | ![Explorateur en colonnes](docs/images/colonnes.webp) |

![Aperçu rapide d'un PDF](docs/images/apercu.webp)

### Un terminal, trois styles

| Voile | Fil |
|:---:|:---:|
| ![Le terminal Voile](docs/images/terminal-voile.webp) | ![Le terminal Fil](docs/images/terminal-fil.webp) |

**Voile**, par défaut, éclaire la dernière commande et estompe les autres. **Fil** relie tes commandes par un trait, avec un point rouge sur celles qui ratent. Le **Rideau** descend du haut de l'écran avec `Super` + `²`, et garde ta session quand il remonte.

![Le Rideau](docs/images/rideau.webp)

### Sauvegarde : tes fichiers, à l'abri

Branche un disque, choisis-le, c'est tout. La copie est chiffrée, se fait toute seule, et garde les anciennes versions : un document abîmé hier se rouvre tel qu'il était avant-hier.

![La fenêtre Sauvegarde](docs/images/sauvegarde.webp)

### La grille : chaque fenêtre à sa place

Tire une fenêtre vers le haut de l'écran et lâche-la dans une case. Ou `Super` + `Ctrl` + `G`, sans quitter le clavier.

![La grille de fenêtres](docs/images/grille.webp)

### Sites en applis

ChatGPT, Notion, l'intranet de ta fac : leur icône, leur fenêtre, et leur place dans l'Orbe.

![La fenêtre Sites en applis](docs/images/sites.webp)

### Et aussi
- Écrans externes réglés d'office à leur meilleure fréquence, et fenêtres qui retrouvent leur place
- Protection des écrans OLED contre le marquage
- Gestes à trois et quatre doigts sur le pavé tactile, tous modifiables
- Terminal en trois styles, qui suggère la suite, écrit en vert une commande qui existe et en rouge une faute, et retient tes dossiers
- Empreinte digitale au verrouillage et pour `sudo`, si ton PC a un lecteur
- Applis en `.deb` et en Flatpak, depuis le magasin ou le terminal
- Les outils que l'on s'attend à trouver sont déjà là : `ping`, `dig`, `nmap`, `htop`, `git`, `vim`, `7z`, `ffmpeg`, Python, un compilateur et une cinquantaine d'autres

## La sécurité, sans y penser

![Le centre de sécurité](docs/images/securite.webp)

| Ce qui te protège | Comment |
|---|---|
| Un PC perdu ou volé | Disque chiffré en LUKS2 (Argon2id), coché d'office |
| Le réseau | Pare-feu actif, connexions entrantes refusées |
| Une appli piégée | AppArmor et Flatpak pour la cloisonner |
| Un fichier piégé | L'aperçu des PDF et vidéos tourne enfermé, sans réseau ni accès au reste |
| Une fausse mise à jour | Paquets Seda signés par une clé qui ne quitte jamais le PC de DeSpider |
| Un démarrage modifié | Secure Boot peut rester activé |
| Un disque qui lâche | Sauvegarde chiffrée avec anciennes versions, sur le disque de ton choix |
| Une mise à jour ratée | Copie du système avant, retour en arrière au démarrage |

![Le menu de démarrage propose une version plus ancienne](docs/images/demarrage.webp)

Aucun système n'est inviolable. Nos limites connues sont écrites noir sur blanc dans [SECURITY.md](SECURITY.md).

## Trois outils pour les curieux

### Bulle : un doute ? Ouvre-le là-dedans

Un lien louche, une pièce jointe étrange, un script copié sur un forum ? Sur un fichier : clic droit, **Ouvrir dans une bulle**. Pour un lien : colle-le dans Bulle ou dans le lanceur. Le fichier s'ouvre dans un espace qui n'existe qu'en mémoire :

- tes documents, tes mots de passe et ta session n'y sont pas
- ta box, ton NAS et les autres PC sont hors d'atteinte
- un fichier n'a pas Internet, sauf si tu le lui donnes
- tout disparaît à la fermeture

![La fenêtre Bulle](docs/images/bulle.webp)

![Le clic droit « Ouvrir dans une bulle » dans Fichiers](docs/images/bulle-menu.webp)

### Sentinelle : qui parle à qui ?

Chaque appli, et les serveurs qu'elle contacte en ce moment, avec leur nom. Une appli trop bavarde ? Un clic, et elle n'a plus Internet, même après un redémarrage.

![La fenêtre Sentinelle](docs/images/sentinelle.webp)

### Labo : ton terrain d'entraînement

Un espace pentest isolé, avec les outils de Kali Linux que tu choisis et des sites troués exprès pour apprendre. Rien ne s'installe dans Seda, et les cibles n'ont jamais Internet. *N'attaque que ce qui est à toi, ou ce que l'on t'a autorisé par écrit à tester.*

![La fenêtre Labo](docs/images/labo.webp)

## Pourquoi Rust ?

Une grande partie des failles graves des logiciels vient d'erreurs de mémoire : lire après la fin d'une zone, réutiliser une zone déjà libérée. En C et en C++, rien n'empêche de les écrire. **En Rust, le compilateur les refuse**, sauf dans des blocs `unsafe` qu'il faut écrire exprès.

Ce n'est pas que de la théorie. Google l'a mesuré sur Android : environ [mille fois moins de failles mémoire](https://blog.google/security/rust-in-android-move-fast-fix-things/) par ligne de code en Rust qu'en C et C++.

Ce que ça apporte à Seda :

- **Moins de failles possibles** là où elles coûtent le plus cher : bureau, fichiers, mot de passe
- **Moins de plantages** : beaucoup d'erreurs sont arrêtées avant même la construction de l'image
- **De la vitesse** : pas de ramasse-miettes, donc pas de pause au milieu d'une animation

Et honnêtement, où en est-on ?

| Partie | Langage |
|---|---|
| Outils Seda : lanceur, Orbe, presse-papiers, centre de contrôle, sécurité, Bulle, Sentinelle, Labo, sauvegarde, sites, gestes, copies | Rust, sans un seul bloc `unsafe` |
| Bureau COSMIC : fenêtres, barre, fichiers, terminal, réglages | Rust |
| `sudo` et la plupart des commandes de base d'Ubuntu 26.04 | Rust |
| Noyau Linux, pilotes, systemd, Firefox | C et C++ surtout |

La plupart des systèmes, Windows, macOS et les autres Linux compris, reposent encore surtout sur le C et le C++. Seda n'y échappe pas pour son noyau. Mais presque tout ce que tu vois et touches est en Rust. Nous ne sommes pas seuls sur ce chemin : COSMIC vient de System76, et [Redox](https://www.redox-os.org) va jusqu'au noyau.

## Essayer

1. Récupère l'image `.iso` : dans les [Releases](../../releases) si une version y est publiée, sinon [construis-la](docs/developpement.md) en trois commandes.
2. Mets-la sur une clé USB et démarre dessus. Rien n'est écrit sur ton disque.
3. Elle te plaît ? Clique sur **Installer Seda**.

Le guide pas à pas, avec chaque écran : **[docs/installation.md](docs/installation.md)**.

**Il te faut** : un PC 64 bits (Intel ou AMD), 4 Go de mémoire (2 au strict minimum), 25 Go de disque.

## Feuille de route

- [x] 0.3 : huit couleurs, transitions, terminal, explorateur de fichiers
- [x] 0.4 : installateur, chiffrement, mises à jour signées, retour en arrière
- [x] 0.5 : l'Orbe, lanceur, centre de contrôle, centre de sécurité, empreinte, aperçu rapide
- [x] 0.5.1 : Bulle, Sentinelle, Labo, presse-papiers, outils de base
- [x] 0.5.2 : Orbe et roue vraiment fluides
- [x] 0.6 : sauvegarde chiffrée, grille de fenêtres, sites en applis, protection OLED, écrans externes
- [x] 0.7 : terminal en trois styles, Voile, Fil et Rideau
- [ ] Ensuite : ISO signées, audit CIS, téléphone relié au PC

Une idée, un bug ? Ouvre un ticket. Pour une faille, suis plutôt [SECURITY.md](SECURITY.md).

## Licence et remerciements

Seda OS est sous licence [GPL-3.0](LICENSE). Il tient debout grâce à Ubuntu, à [COSMIC](https://github.com/pop-os/cosmic-epoch) de System76 et à des milliers de projets libres. La police Figtree est sous licence SIL OFL 1.1.

Seda OS est un projet indépendant, non affilié à Canonical ni à System76. Ubuntu est une marque de Canonical Ltd. COSMIC et Pop!_OS sont des projets de System76.
