<p align="center"><img src="docs/img/logo-banniere.png" alt="ARGUS — veille des récits publics" width="640"></p>

# ARGUS — veille des récits et rumeurs publics

ARGUS surveille ce qui se publie sur le Cameroun (presse, flux RSS, YouTube, Telegram, médias étrangers), regroupe les publications qui racontent la même histoire, repère celles qui se propagent, et aide une équipe d'analystes à les qualifier, à y répondre par des démentis officiels et à alerter les bonnes personnes.

C'est un **seul programme** écrit en Rust (un binaire, une base SQLite, une interface web embarquée). Aucun service d'IA étranger n'est nécessaire : le regroupement par le sens tourne en local. Une IA locale ou en ligne peut être branchée, au choix, depuis l'interface.

![Tableau de bord](docs/img/02-tableau-de-bord.png)

## Ce qu'il fait

| Besoin | Ce que fait ARGUS |
|---|---|
| Voir ce qui se publie | Lit en continu la presse camerounaise et étrangère, YouTube, Telegram et des publications envoyées par un tiers. Page « Flux en direct » avec graphiques qui bougent en temps réel. |
| Comprendre les récits | Regroupe les publications par le sens (modèle d'embeddings multilingue local) en **récits**, suit leur propagation d'un média à l'autre. |
| Situer | Région, ville et média d'origine de chaque publication (lieux cités, sinon pays du média), carte du Cameroun par région. |
| Repérer le suspect | Détection de reprises coordonnées, score de fiabilité de chaque média (calculé sur vos qualifications), images réutilisées par d'autres médias. |
| Décider | Qualification des récits (vrai, faux, trompeur, à vérifier), démentis officiels avec **validation par une seconde personne**, historique des actions. |
| Alerter | E-mail, SMS, WhatsApp, Telegram ; rapport PDF quotidien et hebdomadaire. |
| Savoir ce que dit l'étranger | Médias étrangers qui parlent du Cameroun, pays cités, ton, résumé et traduction par IA. |
| Aller vite | Recherche plein texte, filtres dynamiques par thème, pays, région, média, origine. |
| Apprendre | Le classifieur s'entraîne sur vos qualifications et affiche un score « IA » quand il est fiable. |
| Exploiter | Réglages dans l'interface (aucun fichier à éditer), sauvegardes chiffrées, journal d'audit infalsifiable, page Système. |

## Essai rapide, sans double authentification

Pour voir ARGUS tourner en deux minutes, sans application d'authentification :

```bash
git clone git@github.com:Kernel-X0/ARGUS.git && cd ARGUS
cargo build --release
mkdir -p data
ARGUS_PASSWORD='Essai-Argus-2026!' ./target/release/argus adduser admin admin --db data/argus.db
./target/release/argus serve --db data/argus.db --no-2fa
```

Ouvrez <http://127.0.0.1:8080> et connectez-vous avec `admin` et le mot de passe ci-dessus : **le champ « code à 6 chiffres » n'apparaît pas**. (La commande `adduser` affiche quand même un QR code : ignorez-le.)

- `--no-2fa` est **réservé à l'essai** : ARGUS refuse de démarrer si l'adresse d'écoute n'est pas `127.0.0.1`. Ne l'utilisez jamais en production.
- Mot de passe exigé : 12 caractères minimum, au moins trois types de caractères (minuscules, majuscules, chiffres, symboles).
- Sans le modèle de regroupement par le sens, ARGUS regroupe par le vocabulaire (moins fin). Pour l'installer (environ 460 Mo, une seule fois) : `./target/release/argus model install --db data/argus.db`.
- La première collecte démarre toute seule quelques secondes après le lancement.
- Pour revenir à la sécurité normale : relancez **sans** `--no-2fa` (la connexion demande alors le code de l'application d'authentification, enregistrée avec le QR code de `adduser`).

## Démarrage normal (avec double authentification)

```bash
cargo build --release                       # compile le binaire (target/release/argus)
./target/release/argus model install        # une fois : télécharge le modèle de regroupement (environ 460 Mo)
ARGUS_PASSWORD='Un-mot-de-passe-solide-2026' ./target/release/argus adduser admin admin --db data/argus.db
./target/release/argus serve --db data/argus.db
```

Ouvrez <http://127.0.0.1:8080> et connectez-vous avec le compte et le code à 6 chiffres de l'application d'authentification (le QR code est affiché à la création du compte).

La première collecte démarre seule quelques secondes après le lancement ; ensuite les médias directs sont relus toutes les 3 minutes et un cycle complet toutes les 15 minutes (`--every`).

## Documentation

- [Guide d'utilisation](docs/guide-utilisateur.md) : chaque écran, avec captures.
- [Installation, lancement et exploitation](docs/exploitation.md) : ligne de commande, Docker et HTTPS, réglages, sauvegardes, sécurité.
- [Architecture](docs/architecture.md) : modules, flux de données, base de données, API.
- [Le modèle MiniLM](docs/minilm.md) : architecture, entraînement, données associées, qualité, affinage.
- [Apprentissage automatique en Rust](docs/apprentissage-automatique.md) : ce qui tourne déjà, ce qui est possible, ce qui ne l'est pas.

## Tests

```bash
cargo test                                   # tests unitaires (regroupement, géographie, sauvegardes, journal…)
node tools/e2e.mjs http://127.0.0.1:8080 admin 'mot de passe'    # test navigateur réel (Chromium), 34 étapes
node tools/load.mjs http://127.0.0.1:8080 admin 'mot de passe'   # test de charge
node tools/screens.mjs http://127.0.0.1:8080 admin 'mot de passe' docs/img   # régénère les captures de la doc
```

## Principes

- **Contenus publics uniquement.** ARGUS ne lit que ce qui est publié ouvertement ; il ne contourne aucun blocage et signale les flux qu'il ne peut pas lire.
- **Pseudonymat par défaut.** Les comptes de réseaux sociaux sont remplacés par des pseudonymes irréversibles et les signatures d'articles ne sont pas conservées, sauf activation explicite dans Réglages › Général.
- **Une IA ne décide jamais.** Les résultats de l'IA sont étiquetés comme tels ; qualifier et démentir restent des actes humains, le démenti exigeant deux personnes.
- **Aucun secret en clair.** Mots de passe et clés saisis dans l'interface sont chiffrés dans la base et ne sont jamais renvoyés à l'écran.
