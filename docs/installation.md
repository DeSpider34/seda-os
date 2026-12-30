# Installer Seda OS

Compte environ une demi-heure, dont dix minutes devant l'écran.

> **Sauvegarde tes fichiers avant de commencer.** Effacer un disque ne se rattrape pas, et Seda est encore expérimental.

## Ce qu'il te faut

- Un PC 64 bits Intel ou AMD, 4 Go de mémoire, 25 Go de disque libres
- Une clé USB de 8 Go ou plus. **Elle sera effacée**, sauf avec Ventoy si elle est déjà prête
- Le chargeur branché

## 1. Préparer la clé

Récupère `seda-os-0.6-amd64.iso` : dans les [Releases](../../../releases) si la version y est, sinon [construis-la](developpement.md).

Vérifie qu'elle est arrivée intacte, avec le fichier `.sha256` fourni à côté :

```sh
sha256sum -c seda-os-0.6-amd64.iso.sha256
```

Puis mets-la sur la clé avec l'outil de ton choix :

| Outil | Comment |
|---|---|
| [Ventoy](https://www.ventoy.net) | Copie simplement le fichier `.iso` sur la clé |
| [balenaEtcher](https://etcher.balena.io) | Choisis l'image, la clé, puis Flash |
| [Rufus](https://rufus.ie) (Windows) | Choisis l'image. S'il pose la question, prends le mode **DD** |

## 2. Démarrer dessus

1. Éteins le PC, branche la clé, rallume.
2. Appuie plusieurs fois sur la touche du menu de démarrage : `F9` chez HP, `F12` chez Dell, Lenovo et Acer, `Échap` ou `F8` chez Asus.
3. Choisis la clé USB.
4. Au bout d'un moment, l'écran de connexion apparaît. Mot de passe de la clé d'essai : **seda**.

Secure Boot peut rester activé. Avec Ventoy, il demande d'enregistrer sa clé la première fois.

![Écran de connexion](images/connexion.webp)

**Tu es dans Seda, et rien n'a été écrit sur ton disque.** Essaie le Wi-Fi, le son, l'écran. Ouvre un terminal et tape `seda materiel` : il te dit ce qui est reconnu.

## 3. Lancer l'installateur

Clique sur **Installer Seda**, dans la fenêtre de bienvenue ou dans le dock.

![Fenêtre de bienvenue](images/installation/00-bienvenue.webp)

Choisis ta langue.

![Choix de la langue](images/installation/01-bienvenue.webp)

## 4. Emplacement et clavier

Paris et le clavier français sont déjà choisis. Change-les si besoin.

![Emplacement](images/installation/02-emplacement.webp)

![Clavier](images/installation/03-clavier.webp)

## 5. Le disque

C'est l'étape importante. Vérifie d'abord le **nom et la taille du disque**, tout en haut.

![Partitions, avec le chiffrement coché](images/installation/04-partitions.webp)

| Choix | Quand le prendre |
|---|---|
| **Effacer le disque** | Seda sera seul sur ce disque. Tout ce qui s'y trouve disparaît |
| **Installer à côté** | Tu gardes Windows ou un autre Linux. Proposé seulement si un système est trouvé |
| **Remplacer une partition** | Tu as déjà préparé une place |
| **Partitionnement manuel** | Tu sais exactement ce que tu veux |

### Le chiffrement

**Chiffrer le système** est coché : garde-le. Sans la phrase de passe, ton disque est illisible, même sorti du PC.

- Choisis une phrase longue mais facile à retenir : quatre ou cinq mots au hasard.
- Elle est demandée à chaque démarrage.
- **Personne ne peut la récupérer.** Écris-la et range-la en lieu sûr, loin du PC.

### À côté de Windows

1. Dans Windows, note ta clé de récupération BitLocker, puis désactive BitLocker.
2. Désactive aussi le démarrage rapide (Options d'alimentation).
3. Redémarre Windows une fois, puis reviens ici.

## 6. Ton compte

Ton nom, le nom du PC, et un mot de passe différent de la phrase du disque. Il servira à te connecter et à autoriser les changements du système.

![Création du compte](images/installation/05-utilisateurs.webp)

## 7. Relire, puis installer

Dernier arrêt : jusqu'ici, rien n'a été écrit. Relis la partie **Partitions**, puis clique sur **Installer**.

![Résumé avant installation](images/installation/06-resume.webp)

L'installation prend quelques minutes.

![Installation en cours](images/installation/07-installation.webp)

## 8. Premier démarrage

1. Redémarre, et retire la clé quand le PC s'éteint.
2. Tape ta **phrase de passe**, puis connecte-toi avec ton **mot de passe**.

   ![Phrase de passe au démarrage](images/phrase.webp)

3. La fenêtre de bienvenue te propose le mode, la couleur et la disposition.
4. Ouvre **Mises à jour** (les deux flèches, dans le dock) et installe tout.

![Le bureau de Seda](images/orbe.webp)

Prends deux minutes pour lire les [raccourcis](raccourcis.md) : c'est là que Seda devient vraiment rapide.

## En cas de souci

| Problème | Essaie |
|---|---|
| La clé n'apparaît pas au démarrage | Un autre port USB, ou réécris la clé |
| Écran noir après le menu | Redémarre et choisis l'entrée **Affichage de secours** |
| Écran externe bloqué à 60 Hz | Choisis la fréquence dans Réglages › Affichage. Si elle manque, essaie un autre câble ou une autre prise |
| Pas de Wi-Fi | Branche ton téléphone en USB et partage sa connexion, puis fais les mises à jour |
| L'installateur ne voit pas le disque | Dans le BIOS, passe le stockage de RAID ou RST à **AHCI**. Attention, un Windows déjà installé peut ne plus démarrer |
| Une mise à jour a cassé quelque chose | Touche `Échap` à l'allumage, puis « Restaurer une version plus ancienne ». [Voir le menu](images/demarrage.webp) |
| Phrase de passe refusée | Vérifie `Verr. Maj` et la disposition du clavier |

Toujours bloqué ? Ouvre un ticket avec le résultat de `seda materiel` et une photo de l'écran.
