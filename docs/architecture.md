# Architecture

## Vue d'ensemble

```
 sources publiques                          ARGUS (un seul processus Rust)                      analystes
┌──────────────────┐   HTTP    ┌───────────────────────────────────────────────────────┐
│ RSS, Google News │ ───────▶ │ collect.rs  lecture parallèle, reprises, retards       │
│ GDELT, YouTube   │          │     │                                                  │
│ Telegram, presse │          │     ▼                                                  │
│ étrangère        │          │  table wire (tout ce qui est lu)                       │      navigateur
│ POST /api/ingest │ ───────▶ │     │ filtre de pertinence (nlp.rs)                    │   ┌──────────────┐
└──────────────────┘          │     ▼                                                  │   │ ui/ (HTML,   │
                              │  table posts (pertinentes)                             │◀─▶│ JS, CSS,     │
 pages d'articles ◀────────── │     │ embed.rs (MiniLM local) → narrative.rs           │   │ SVG) en      │
 (images)                     │     ▼                                                  │   │ lecture seule│
                              │  récits + propagation + reprises coordonnées           │   └──────┬───────┘
                              │     │ classifier.rs (appris sur vos décisions)         │          │ JSON
 IA locale ou cloud ◀───────▶ │     ▼                                                  │          ▼
 (à la demande)    ai.rs      │  alerts.rs ─▶ e-mail, SMS, WhatsApp, Telegram          │   web.rs (axum) ──── SQLite (WAL)
                              │  report.rs / pdf.rs ─▶ rapports PDF                    │
                              └───────────────────────────────────────────────────────┘
```

Un **seul binaire** contient : le serveur web (axum), la collecte (tâches tokio), le calcul d'embeddings (candle, CPU), la base (SQLite embarquée), le générateur de PDF et l'interface (fichiers statiques inclus à la compilation). Aucun service externe n'est requis.

## Modules (`src/`)

| Fichier | Rôle |
|---|---|
| `main.rs` | ligne de commande, boucles de fond : collecte (3 min / `--every`), images, sauvegarde quotidienne |
| `web.rs` | routes HTTP, rôles, sessions, API JSON, en-têtes de sécurité |
| `collect.rs` | lecture des flux en parallèle (6 à la fois), reprise, délais croissants en cas d'échec, états de flux, extraction des images des flux, filtre « média étranger » |
| `nlp.rs` | jetons, vecteurs de termes, filtre de pertinence, annuaire d'environ 400 lieux (villes, départements, régions), pays cités, thèmes |
| `embed.rs` | modèle `paraphrase-multilingual-MiniLM-L12-v2` (384 dimensions) exécuté en local avec candle |
| `themes.rs` | thèmes par le sens : phrases types, score centré par thème, `argus themes` pour régler |
| `narrative.rs` | regroupement en récits, propagation, détection des reprises coordonnées |
| `classifier.rs` | régression logistique sur embeddings, entraînée par vos qualifications |
| `refutations.rs` | base de démentis, suggestions par similarité |
| `alerts.rs` | règles d'alerte et envois (SMTP, Twilio, Telegram, passerelle) |
| `report.rs`, `pdf.rs` | synthèse déterministe et écriture PDF (sans bibliothèque externe) |
| `images.rs` | images des articles : lecture, protection (adresses privées refusées), empreinte perceptuelle dHash 64 bits, détection de réutilisation |
| `ai.rs` | modèles de langage et de vision, deux protocoles (compatible OpenAI, Anthropic) |
| `settings.rs` | réglages saisis dans l'interface, secrets chiffrés (ChaCha20-Poly1305), clé `argus.key` |
| `ops.rs` | journal d'audit chaîné, sauvegardes chiffrées |
| `auth.rs` | Argon2id, TOTP (RFC 6238), rôles |
| `db.rs` | schéma, migrations, données initiales (médias, annuaire), purge |

Interface : `ui/index.html`, `app.js`, `map.js` (carte SVG des régions), `style.css`, polices embarquées. Aucune bibliothèque JavaScript : les graphiques (aires empilées, anneaux, histogrammes, carte de chaleur) sont dessinés en SVG par `app.js`.

## Flux de données

1. **Collecte.** Chaque flux est lu avec une nouvelle tentative et un délai croissant en cas d'échec. Chaque article est inscrit dans `wire` avec ses lieux cités, ses pays cités, ses thèmes, son image et son origine (`local` ou `foreign`). Pour les sources étrangères, seuls les articles qui nomment le Cameroun sont gardés.
2. **Pertinence.** Les règles de mots-clés (`keywords`) décident si l'article devient un **post** (table `posts`) ; les autres restent visibles sur le flux en direct, marqués « hors filtre ».
3. **Récits.** Un post rejoint un récit si le sens est proche (cosinus des embeddings ≥ 0,70, ou ≥ 0,58 avec confirmation du vocabulaire ≥ 0,35), sinon par le vocabulaire seul (≥ 0,42) quand le modèle est absent. Fenêtre de 72 h. Les seuils ont été réglés sur un petit jeu étiqueté (`tools/regroupement-eval.tsv`) et favorisent la précision : une fusion à tort gonflerait un récit et pourrait déclencher une fausse alerte.
4. **Signaux.** Propagation (nombre de médias, vitesse), reprise coordonnée (au moins 3 médias avec des titres quasi identiques en moins d'une heure), fiabilité des médias (qualifications passées), image déjà publiée ailleurs.
5. **Décision humaine.** Qualification, détachement, démenti validé par deux personnes. Chaque action va au journal d'audit et à l'historique du récit.
6. **Sorties.** Alertes selon le niveau, rapports PDF, tableau de bord, flux en direct.
7. **Temps réel.** La page « Flux en direct » interroge `/api/pulse` toutes les 5 s (une requête minuscule) ; un changement déclenche le rechargement des données et les graphiques glissent vers leurs nouvelles valeurs.

## Base de données (SQLite, mode WAL)

| Table | Contenu |
|---|---|
| `wire` | tout ce qui est lu (14 jours) : titre, lien, média, lieux, pays, thèmes, image, origine |
| `posts`, `narratives` | publications pertinentes, récits (centre, état, note, qualifié par) |
| `narrative_log` | historique des actions sur un récit |
| `refutations` | démentis, auteur, validateur |
| `outlets` | pays, ville, région des médias |
| `feed_status` | état de chaque flux (échecs, dernier succès) |
| `users`, `sessions`, `audit` | comptes, sessions, journal chaîné |
| `recipients`, `alert_log` | destinataires et alertes envoyées |
| `settings`, `ai_notes` | réglages (secrets scellés), résultats d'IA mis en cache |
| `images` | empreintes perceptuelles |
| `meta` | numéros de migration, modèle du classifieur |

Conservation : le flux brut 14 jours, les contenus bruts 12 mois, les récits qualifiés sont gardés.

## API JSON

Toutes les routes exigent une session, sauf `/api/login`, `/healthz` et `/api/ingest` (jeton). Les rôles sont vérifiés côté serveur. Principales routes :

| Domaine | Routes |
|---|---|
| Lecture | `/api/overview`, `/api/timeline`, `/api/feed`, `/api/facets`, `/api/pulse`, `/api/media`, `/api/region`, `/api/item`, `/api/abroad`, `/api/search`, `/api/img` |
| Récits | `/api/narrative/:id`, `…/qualify`, `/api/post/:id/detach`, `/api/classifier[/train]` |
| Démentis | `/api/refutations`, `/api/refutations/:id/validate` |
| Configuration | `/api/keywords`, `/api/sources`, `/api/outlets`, `/api/recipients`, `/api/alerts`, `/api/users` |
| Réglages et IA | `/api/settings[/test]`, `/api/ai/providers`, `/api/ai/test`, `/api/ai/models`, `/api/ai/narrative`, `/api/ai/item`, `/api/ai/image` |
| Exploitation | `/api/system`, `/api/audit`, `/api/audit/verify`, `/api/backups[/:name]`, `/api/reports[/:name]`, `/api/collect` |
| Entrée | `/api/ingest` |

## Choix de conception

- **Rust, un binaire** : déploiement trivial, pas d'interpréteur, mémoire maîtrisée, tout le code d'analyse testé avec `cargo test`.
- **SQLite** : une base d'un fichier, sauvegardable en une opération (`VACUUM INTO`), largement suffisante pour des dizaines de milliers de publications.
- **Embeddings locaux** : aucune donnée ne part chez un tiers pour regrouper.
- **L'IA générative est un outil de l'analyste, pas du pipeline** : elle n'est appelée qu'à la demande, ses résultats sont mis en cache et étiquetés.
- **Pseudonymat par défaut** : les comptes sociaux sont remplacés par une empreinte irréversible ; les signatures ne sont pas conservées sans activation explicite.
- **Interface sans dépendance** : aucun framework, aucun réseau de diffusion de contenu, tout est servi par ARGUS.

## Limites connues

- Les liens Google Actualités masquent l'article d'origine : pas d'image pour ces articles.
- Les thèmes sont détectés par mots-clés ; une grande part des articles reste « sans thème ».
- Le calcul d'embeddings tourne sur processeur ; un grand volume de publications nouvelles ralentit un cycle.
- Un seul processus, une seule base : pas de répartition sur plusieurs machines.
- YouTube peut refuser les lectures depuis certaines machines (HTTP 503) ; WhatsApp via Twilio dépend de l'approbation de l'expéditeur.
