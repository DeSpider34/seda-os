# Nouveautés

## 0.7

Un terminal à ton goût, en trois styles. Le choix est dans Apparence Seda, et les fenêtres ouvertes changent aussitôt.

### Nouveau
- **Voile**, le style par défaut : presque rien autour du texte. Le dossier, la branche Git et le résultat passent dans une capsule en bas. Les anciennes commandes s'estompent, sauf la ligne de celles qui ont raté.
- **Fil** : un fil de soie relie tes commandes. Point plein si tout va bien, anneau rouge en cas d'erreur, durée à droite.
- **Rideau** : le terminal descend du haut de l'écran, avec tes dernières commandes, le processeur et la mémoire. `Super` + `²` le fait descendre et remonter dans tous les styles, et ce qui tourne dedans continue.
- **L'effet de verre** vaut pour les trois, comme les huit couleurs.

### Corrigé
- **Sécurité** : les failles publiées dans zbus, zvariant et serde_json sont corrigées dans le terminal.

### Bon à savoir
- L'invite habituelle, avec le dossier et la branche, reste en place en SSH, dans tmux et dans les autres terminaux.

## 0.6

Tes fichiers à l'abri, tes fenêtres bien rangées, et des écrans externes sans histoire.

### Nouveau
- **Sauvegarde** : branche un disque ou une clé, choisis-le, c'est tout. La copie est chiffrée, reprend toute seule chaque heure et à chaque branchement, et garde les anciennes versions. Un fichier abîmé se retrouve tel qu'il était.
- **La grille** : tire une fenêtre vers le haut de l'écran et lâche-la dans une case. Au clavier : `Super` + `Ctrl` + `G`, puis encore pour la case suivante.
- **Sites en applis** : un site a son icône, sa fenêtre, ses propres comptes, et sa place dans le lanceur et l'Orbe.
- **Protection des écrans OLED** : après une minute sans rien toucher, la barre et le dock s'assombrissent. L'Orbe se déplace de quelques pixels, et l'écran s'éteint après cinq minutes. Un seul interrupteur dans Apparence Seda.
- **Les fenêtres retrouvent leur place** quand tu rebranches un écran, et l'écran revient sur l'espace qu'il montrait.
- **Choix du navigateur** au premier démarrage : Firefox, Brave, Chrome, Vivaldi, Zen ou Chromium.
- **Documents Word** : des polices aux mêmes dimensions que Calibri, Cambria, Arial et Times gardent la mise en page.

### Écrans externes
- **Meilleure fréquence d'office** : un écran externe démarre à sa fréquence la plus haute, même s'il conseille 60 Hz. Ton choix dans Réglages › Affichage reste toujours prioritaire, et il est retenu.
- **Câble ou carte trop faible** : si une fréquence est refusée, Seda essaie celle du dessous au lieu d'éteindre l'écran.
- L'écran du portable garde sa place. L'écran externe arrive à sa droite.

### Corrigé
- **Image figée** en débranchant un écran dupliqué : le portable restait accroché à l'écran absent.
- **Écran changé pendant la veille**, ou sur la même prise : Seda gardait les réglages de l'ancien.
- Un écran éteint après un échec ne l'est plus pour toujours : il a une nouvelle chance au branchement suivant.
- Une carte graphique qui répond trop tôt après un branchement est relue, jusqu'à trois fois.
- Sur un PC très chargé, brancher et débrancher vite pouvait fermer Discord, Steam et les autres applis X11.
- Une panne d'affichage ne fait plus tourner le processeur à fond.
- Après un débranchement, `Super` + `Maj` + `Alt` + flèche envoyait la fenêtre active nulle part jusqu'au prochain clic.
- **Sécurité** : deux failles publiées le 29 décembre dans des bibliothèques (zbus et zvariant) sont corrigées.

### À vérifier sur ton PC
- [ ] Sauvegarde : note ton code, laisse la première copie finir, puis ouvre une ancienne version
- [ ] Tire une fenêtre en haut de l'écran, puis essaie `Super` + `Ctrl` + `G`
- [ ] Ajoute un site, ferme sa fenêtre, rouvre-le : tu es toujours connecté
- [ ] Débranche puis rebranche l'écran externe : les fenêtres reviennent à leur place
- [ ] Branche l'écran externe, puis lis sa fréquence dans Réglages › Affichage
- [ ] `Super` + `P`, dupliquer, puis débranche le câble : le portable continue
- [ ] Mets en veille, débranche, réveille

## 0.5.2

L'Orbe retrouve sa fluidité.

### Corrigé
- **L'Orbe ne réagissait plus à la souris** : ni halo, ni grossissement, ni clic. Le bureau à icônes de COSMIC est posé au même niveau, et passait parfois devant selon l'ordre de démarrage. L'Orbe est désormais toujours devant.
- **L'Orbe et la roue saccadaient** : tout l'écran était redessiné à chaque mouvement. Seules les petites zones qui bougent le sont maintenant. Une image se calcule en 3 millisecondes environ, contre une centaine avant.

### Amélioré
- La roue est peinte à l'avance, pour s'ouvrir plus vite
- Les halos ont un dégradé plus fin, sans anneaux visibles
- Les icônes grossissent sans à-coup et restent nettes à l'arrêt
- Les raccourcis de la roue apparaissent en fondu
- La lettre des touches reste lisible quand la souris approche
- La roue ne choisit plus une appli toute seule parce que la souris était déjà dessus

### À vérifier sur ton PC
- [ ] Halo, grossissement et nom au centre en passant sur chaque icône de l'Orbe
- [ ] Super maintenu : la roue suit la souris sans retard
- [ ] Pareil après une mise en veille, et avec un écran externe

## 0.5.1

La version cyber. Trois nouveaux outils, l'historique du presse-papiers, et les corrections des premiers essais sur un vrai PC.

### Nouveau
- **Bulle** : ouvre un lien, un fichier ou un terminal dans un espace jetable. Clic droit dans Fichiers, adresse tapée dans le lanceur, ou `seda bulle <lien ou fichier>`.
- **Sentinelle** : quelle appli parle à quel serveur, en direct. Un interrupteur lui coupe Internet. En terminal : `seda reseau`.
- **Labo** : espace pentest isolé, avec les outils de Kali Linux et des cibles d'entraînement. S'installe à la demande. En terminal : `seda labo`.
- **Historique du presse-papiers** (`Super` + `V`) : textes, images et fichiers copiés. `Entrée` colle, l'épingle garde. En mémoire seulement, sans les mots de passe.
- **Une soixantaine d'outils de base** déjà installés : `ping`, `traceroute`, `dig`, `whois`, `nmap`, `tcpdump`, `htop`, `btop`, `vim`, `tmux`, `ripgrep`, `7z`, `ffmpeg`, Python, un compilateur… Une commande manque ? Le terminal dit quel paquet installer.

### Mieux
- **Orbe plus fluide.** Les halos montent peu à peu quand la souris approche, et les voisins s'éclairent un peu aussi. Icônes, lettres et fils grandissent en douceur. Au centre, l'heure et les noms se remplacent en fondu.
- **La roue aussi** : ses icônes prennent place à l'ouverture, et le choix glisse d'une direction à l'autre. Une touche répond toujours tout de suite.
- **Nouveau nom.** Le bureau en cercle s'appelle maintenant **l'Orbe**. `seda disposition orbe` marche, `toile` aussi.
- **Apparence Seda** : notre appli change de nom, pour ne plus la confondre avec la page Apparence des Réglages.

### Corrigé
- Fermer une appli ne fait plus perdre ce que l'on venait d'y copier
- Les conteneurs (Distrobox, podman) n'avaient pas Internet : il leur manquait un paquet
- **« Rétablir par défaut » revient à Seda**, plus au thème de COSMIC, même depuis les Réglages. Un thème de COSMIC déjà en place est réparé tout seul à la connexion.
- Un nom long comme « Apparence Seda » n'est plus coupé au centre de l'Orbe
- Nouveau bouton **Rétablir Seda** en bas d'Apparence Seda, et commande `seda retablir`.

### À vérifier
- [ ] Orbe : la souris fait le tour, les halos suivent sans à-coup
- [ ] Réglages → Bureau → Apparence → rétablir par défaut : Seda revient en une seconde ou deux
- [ ] `ping 1.1.1.1` marche sans rien installer
- [ ] `Super` + `V` : la liste s'ouvre, `Entrée` colle dans Firefox, l'éditeur et le terminal
- [ ] Un mot de passe copié depuis ton gestionnaire n'apparaît pas dans la liste
- [ ] Le magasin installe une appli, Discord par exemple
- [ ] Bulle : un lien s'ouvre, avec le bandeau violet. Un PDF aussi, sans Internet
- [ ] Bulle : dans le terminal jetable, `ls /home` ne montre pas tes fichiers
- [ ] Sentinelle : Firefox apparaît, avec le nom des sites. Coupé, il n'affiche plus rien. Rendu, il remarche
- [ ] Labo : l'installation va au bout, `nmap` marche, Juice Shop s'ouvre
- [ ] La police et les grands arrondis de Seda sont bien là après la mise à jour

---

## 0.5

La version de l'Orbe. C'est aussi la première qui arrive par une mise à jour, sans réinstaller.

### Nouveau

**Un bureau en cercle.** Huit applis, une par direction. Sur le bureau vide, elles sont posées sur la toile. Par-dessus les fenêtres, garder `Super` ouvre la roue. Chaque fil se règle : fixe, ou souple pour accueillir les applis ouvertes.

**Un lanceur** (`Super` + `Espace`). Applis, fichiers, calculs et réglages, au même endroit.

**Un centre de contrôle** (`Super` + `Maj` + `C`). Wi-Fi, Bluetooth, son, luminosité, énergie, silence et capture.

**Un centre de sécurité.** L'état du PC en une page, et chaque problème se corrige en un clic.

**L'empreinte digitale.** Pour déverrouiller l'écran et pour `sudo`, si le PC a un lecteur reconnu.

**L'aperçu rapide.** `Espace` sur un fichier : image, vidéo, PDF, texte ou dossier. Les PDF et vidéos sont lus par un programme enfermé.

### Corrigé
- `Alt Gr` marche dans la fenêtre du mot de passe Wi-Fi (le `@`)
- Le magasin d'applis installe vraiment
- Redémarrer la clé d'essai ne reste plus bloqué sur un écran noir

### Liste d'essai

Coche ce qui marche. Pour le reste, note ce que tu as fait et prends une photo.

**Orbe** (Apparence Seda → Disposition)
- [ ] Les huit applis s'affichent, l'heure est au centre
- [ ] `Super` + `Z`, `E`, `D`, `C`, `X`, `W`, `Q`, `A` ouvrent chacune la bonne appli
- [ ] `Super` gardée ouvre la roue, relâcher ouvre l'appli choisie, `Échap` annule
- [ ] La même touche une deuxième fois va plus loin (Fichiers → Documents)
- [ ] Un appui bref sur `Super` montre toujours toutes les fenêtres
- [ ] Une appli ouverte revient devant au lieu de s'ouvrir deux fois
- [ ] Discord ouvert prend la place d'un fil souple, puis la rend
- [ ] Clic droit sur un fil : on peut changer l'appli
- [ ] Taper une lettre sur le bureau vide ouvre la recherche

**Lanceur et centre de contrôle**
- [ ] Une appli, un fichier et un calcul (`12*7`) se trouvent
- [ ] Les boutons de la barre ouvrent bien les deux volets
- [ ] Wi-Fi, Bluetooth, volume et luminosité répondent
- [ ] Le micro et la capture d'écran marchent

**Sécurité**
- [ ] Les états affichés sont justes (chiffrement, pare-feu, Secure Boot)
- [ ] Un bouton « corriger » demande le mot de passe et règle le problème
- [ ] Empreinte : enregistrer un doigt, puis verrouiller et déverrouiller

**Fichiers**
- [ ] `Espace` montre une photo, un PDF, une vidéo et un dossier
- [ ] Les flèches passent au suivant, `Espace` ferme

**Corrections**
- [ ] `@` dans le mot de passe Wi-Fi
- [ ] Une appli s'installe depuis le magasin (Discord par exemple)
- [ ] Après la mise à jour, le menu de démarrage propose une version plus ancienne

---

## 0.4
Installateur avec chiffrement du disque, mises à jour signées, retour en arrière au démarrage, écrans de démarrage et de connexion Seda, Alt+Tab en images.

## 0.3
Huit couleurs, transitions Cube, Vague de soie et Carrousel, terminal zsh, explorateur en Galerie et en Colonnes, compatibilité matérielle élargie.

## 0.2
Nouvelle identité, modes Soie noire et Aube, deux dispositions du bureau.

## 0.1
Première image d'essai : gestes, raccourcis, socle de sécurité.
