# Sécurité

Aucun système n'est inviolable. Seda OS cherche à être difficile à attaquer et à limiter les dégâts.

## En place dans la 0.4

- **Démarrage** : shim et GRUB signés, Secure Boot peut rester activé.
- **Réseau** : pare-feu actif, connexions entrantes refusées par défaut.
- **Noyau** : adresses et journaux cachés aux utilisateurs, kexec et eBPF non privilégié bloqués.
- **Applis** : AppArmor actif, Flatpak pour isoler les applis, compte root verrouillé, `sudo` en Rust.
- **Disque** : chiffrement LUKS2 (Argon2id) coché d'office à l'installation. Seul `/boot` reste lisible.
- **Mises à jour** : correctifs de sécurité installés automatiquement, copie du système avant chaque mise à jour.
- **Paquets Seda** : dépôt signé par une clé qui ne quitte pas le PC de DeSpider. Le dépôt ne peut fournir que les trois paquets `seda-*`.
- **Fenêtre Mises à jour** : tourne sans droits. Elle ne peut que démarrer un service figé, sans lui passer de paramètre.
- **Dépôts** : clé vérifiée par son empreinte complète. System76 ne fournit que le bureau, Mozilla que Firefox.
- **Gestes** : le service n'a accès qu'aux pavés tactiles, jamais aux claviers. Il ne passe jamais par un shell.
- **Apparence** : n'accepte que des valeurs connues, n'écrit que dans le dossier de réglages de la personne, ne lance aucun autre programme.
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
- Nos versions de cosmic-comp, cosmic-files et cosmic-greeter ne suivent pas les correctifs de System76 : il faut les reprendre et publier un paquet Seda.
- Une appli de la session non isolée peut lire les mouvements du pavé tactile.
- `RUSTSEC-2026-0724` (déni de service dans zbus) touche encore l'accessibilité de la fenêtre Apparence, faute de version corrigée chez COSMIC. Détails dans `.cargo/audit.toml`.
- Audit CIS et fuzzing restent à faire.

## Signaler une faille

Utilise l'onglet **Security** du dépôt GitHub (« Report a vulnerability »), pas un ticket public.
