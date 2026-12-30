# Sécurité

Aucun système n'est inviolable. Seda OS cherche à être difficile à attaquer et à limiter les dégâts.

## En place dans la 0.6

- **Démarrage** : shim et GRUB signés, Secure Boot peut rester activé.
- **Réseau** : pare-feu actif, connexions entrantes refusées par défaut.
- **Noyau** : adresses et journaux cachés aux utilisateurs, kexec et eBPF non privilégié bloqués.
- **Applis** : AppArmor actif, Flatpak pour isoler les applis, compte root verrouillé, `sudo` en Rust.
- **Disque** : chiffrement LUKS2 (Argon2id) coché d'office à l'installation. Seul `/boot` reste lisible.
- **Mises à jour** : correctifs de sécurité installés automatiquement, copie du système avant chaque mise à jour.
- **Paquets Seda** : dépôt signé par une clé qui ne quitte pas le PC de DeSpider. Le dépôt ne peut fournir que les trois paquets `seda-*`.
- **Fenêtre Mises à jour** : tourne sans droits. Elle ne peut que démarrer un service figé, sans lui passer de paramètre.
- **Fenêtre Sécurité** : même principe. Chaque bouton démarre une action figée, choisie dans une liste, après le mot de passe.
- **Empreinte digitale** : facultative, en plus du mot de passe et jamais à sa place. Le mot de passe reste demandé au démarrage et pour déchiffrer le disque.
- **Aperçu rapide** : les PDF et vidéos sont lus par un programme enfermé, sans réseau ni accès aux autres fichiers, arrêté s'il traîne.
- **Orbe** : ne lit que le nom des applis ouvertes, jamais leur contenu. Le compositeur reconnaît les touches et ne peut lancer que nos propres commandes.
- **Lanceur** : les recherches restent sur le PC. Une appli est lancée depuis son lanceur installé, sans passer par un shell.
- **Bulle** : espace bubblewrap sans aucun droit, dossier personnel vide en mémoire, environnement effacé, mémoire limitée. L'accès à l'écran est marqué « isolé » : pas de capture, pas de clavier virtuel, pas de fenêtre par-dessus les autres. Le réseau est à part, et les adresses privées y sont interdites. Si une seule de ces protections manque, rien ne s'ouvre.
- **Sentinelle** : la fenêtre lit sans aucun droit. Couper passe par un petit service qui n'a que le droit de régler le réseau, reconnaît chacun par le noyau, et ne touche qu'aux applis de celui qui demande. Les noms de serveurs viennent de la mémoire du PC : aucune demande n'est envoyée.
- **Labo** : conteneur sans droits sur le PC, qui ne voit que `~/Labo`. Les cibles vivent sur un réseau fermé, et ne sont visibles que de ce PC.
- **Dépôts** : clé vérifiée par son empreinte complète. System76 ne fournit que le bureau, Mozilla que Firefox.
- **Gestes** : le service n'a accès qu'aux pavés tactiles, jamais aux claviers. Il ne passe jamais par un shell.
- **Apparence Seda** : n'accepte que des valeurs connues, n'écrit que dans le dossier de réglages de la personne, ne lance aucun autre programme.
- **Sauvegarde** : chiffrée sur le disque externe par [restic](https://restic.net), avec un code de près de 150 bits tiré au hasard. Ni les noms ni le contenu des fichiers n'y sont lisibles. Le code reste aussi sur le PC, lisible par toi seul, pour que les copies se fassent sans rien demander. Tout tourne sans privilèges, et le disque n'est jamais formaté.
- **Sites en applis** : un profil Firefox séparé par site, lisible par toi seul. Seules les adresses web sont acceptées, et l'icône n'est gardée que si c'est une vraie image PNG.
- **Presse-papiers** : l'historique reste en mémoire, jamais sur le disque. Une appli Flatpak ou une bulle ne peut pas le lire.
- **Terminal** : un texte collé ne peut pas s'exécuter seul, un programme ne peut pas lire le presse-papiers, une commande précédée d'une espace n'est pas enregistrée.
- **Compilation** : les programmes COSMIC modifiés sont figés à un commit exact et compilés sans privilèges, dans un système isolé.
- **Impression** : `cups-browsed` est absent, à cause de ses failles de 2024.
- **Code** : Rust sans bloc `unsafe` dans nos programmes, dépendances figées, `cargo audit` à chaque envoi.

## Limites connues

- `/boot` n'est pas chiffré : quelqu'un qui a le PC en main peut modifier l'initrd et piéger la phrase de passe.
- Une ancienne copie du système garde ses anciennes failles : n'y reste que le temps de réparer.
- La clé d'essai lance l'installateur sans mot de passe.
- Les ISO ont une somme SHA-256, mais pas encore de signature.
- Le mot de passe de la clé d'essai (`seda`) est public : il sert à essayer la connexion et le verrouillage, pas à protéger des données.
- Nos versions de cosmic-comp, cosmic-files, cosmic-greeter et cosmic-panel ne suivent pas les correctifs de System76 : il faut les reprendre et publier un paquet Seda.
- Une empreinte se copie plus facilement qu'un bon mot de passe ne se devine : ne l'active pas pour `sudo` si ton PC est exposé.
- Une appli de la session non isolée peut lire les mouvements du pavé tactile.
- **Presse-papiers** : l'historique ignore les copies que ton gestionnaire marque comme secrètes, et celles faites depuis la fenêtre d'un gestionnaire connu. Un mot de passe copié depuis un site ou une note y entre comme le reste : efface-le avec `Suppr`.
- **Bulle** partage le noyau et la carte graphique avec le reste : elle arrête un piège ordinaire, pas une faille du noyau. Pour un vrai logiciel malveillant, prends une machine virtuelle. Quand sa fenêtre est devant, elle peut lire le presse-papiers : n'y laisse pas de mot de passe.
- **Sentinelle** coupe les applis lancées depuis le bureau. Un programme lancé dans un terminal suit le terminal. Une appli coupée peut envoyer un tout premier message pendant les quelques millisecondes où elle démarre. Une appli non isolée pourrait demander à être rendue : c'est un outil pour reprendre la main, pas une prison.
- **Labo** : il peut atteindre ton réseau local tant qu'Internet y est branché, car un pentest en a besoin. L'image vient de Kali Linux sur Docker Hub.
- Audit CIS et fuzzing restent à faire.

## Signaler une faille

Utilise l'onglet **Security** du dépôt GitHub (« Report a vulnerability »), pas un ticket public.
