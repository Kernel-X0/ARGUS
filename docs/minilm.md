# Le modèle d'embeddings (MiniLM) : architecture, données, usage dans ARGUS

ARGUS comprend le sens des textes grâce à un modèle de phrases **local** : `sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2`. Aucune publication ne quitte la machine pour être vectorisée. Cette page décrit le modèle, ce qu'on sait de son entraînement, la façon dont ARGUS l'utilise, comment on mesure sa qualité, et comment l'affiner sur vos propres décisions.

## 1. Identité

| | |
|---|---|
| Nom | `paraphrase-multilingual-MiniLM-L12-v2` (projet Sentence-Transformers) |
| Licence | Apache 2.0 (usage commercial et institutionnel permis) |
| Langues déclarées | 50 et plus, dont français, anglais, arabe, espagnol, portugais, allemand, russe, chinois, turc… |
| Tâche | transformer une phrase ou un paragraphe en un vecteur de 384 nombres ; deux textes de sens proche donnent des vecteurs proches |
| Fichiers dans ARGUS | `config.json`, `tokenizer.json` (9 Mo), `model.safetensors` (470 641 600 octets ≈ 117,7 millions de paramètres en 32 bits), dossier `data/models/minilm-l12-multilingual/` |
| Source du téléchargement | dépôt public Hugging Face, trois requêtes GET (`argus model install`) |

## 2. Architecture

Le fichier `config.json` livré avec le modèle donne l'architecture exacte (c'est un `BertModel`) :

| Élément | Valeur |
|---|---|
| Couches d'encodeur (Transformer) | **12** |
| Taille cachée (`hidden_size`) | **384** |
| Têtes d'attention | 12 (32 dimensions par tête) |
| Couche intermédiaire (réseau feed-forward) | 1 536, activation GELU |
| Positions | absolues apprises, 512 au maximum |
| Vocabulaire | **250 037** jetons |
| Dropout | 0,1 (attention et couches cachées), actif seulement à l'entraînement |
| Normalisation | LayerNorm, ε = 1e-12 |
| Longueur de texte gardée | **128 jetons** (réglage `max_seq_length` du modèle de phrases ; le reste est coupé) |

D'où viennent les 118 millions de paramètres : la table des mots pèse 250 037 × 384 ≈ 96 M (plus de 80 % du modèle), les 12 couches environ 21 M (≈ 1,8 M chacune : attention 4 × 384², réseau feed-forward 2 × 384 × 1 536), le reste ≈ 0,2 M. Le modèle est donc *large par son vocabulaire multilingue, petit par sa profondeur* : c'est ce qui le rend rapide sur processeur.

**Tokenisation.** Le vocabulaire est celui de XLM-RoBERTa (SentencePiece, découpage en sous-mots, `tokenizer.json`), ce qui permet de traiter des dizaines de langues et les mots rares ou inconnus en les décomposant. Les phrases d'un lot sont complétées par des jetons `<pad>` (identifiant 1) et un masque d'attention les ignore.

**De jetons à un vecteur de phrase.** C'est la partie « Sentence » du modèle (`1_Pooling` dans le dépôt) :

```
texte → jetons (≤ 128) → 12 couches Transformer → 1 vecteur de 384 par jeton
      → moyenne des vecteurs des vrais jetons (le masque exclut le remplissage)  → vecteur de phrase (384)
      → normalisation à la longueur 1 (étape ajoutée par ARGUS)
```

Avec des vecteurs de longueur 1, le **produit scalaire est la similarité cosinus** : 1 = même sens, 0 = rien en commun. C'est la mesure utilisée partout dans ARGUS (`embed::cos`).

## 3. Comment il a été entraîné (ce qu'on sait, et ce qu'on ne sait pas)

La fiche officielle du modèle ne détaille pas les données. Ce qui est documenté par le projet Sentence-Transformers : c'est la **version multilingue** de `paraphrase-MiniLM-L12-v2`, « entraînée sur des données parallèles pour plus de 50 langues ».

La méthode correspondante est la **distillation multilingue** (Reimers et Gurevych, EMNLP 2020, *Making Monolingual Sentence Embeddings Multilingual using Knowledge Distillation*) :

1. un modèle **professeur** monolingue (anglais) produit de bons vecteurs de phrases de paraphrases ;
2. un modèle **élève** multilingue apprend à produire, pour une phrase source *et pour sa traduction*, le même vecteur que le professeur donne à la phrase anglaise ;
3. résultat : des phrases de même sens tombent au même endroit de l'espace, quelle que soit la langue.

Données : des paires de phrases traduites (corpus parallèles), pour la phase multilingue ; pour le professeur, des corpus de paraphrases et de similarité de phrases en anglais. **Le détail exact des corpus n'est pas dans la fiche officielle et je ne l'ai pas vérifié ici** : consultez le dépôt Hugging Face et l'article ci-dessus avant de le citer dans un document officiel.

Ce que le modèle **n'a pas vu** (conséquences directes pour ARGUS) :
- aucune donnée spécifique au **Cameroun** : noms de lieux, de partis, d'unités, sigles (Mindef, BIR, MRC…) lui sont peu familiers ;
- peu ou pas de **camfranglais**, de langues locales ou d'argot ;
- aucune **étiquette de désinformation** : il mesure la proximité de sens, pas la vérité ;
- des textes courts (phrases) : au-delà de 128 jetons, la fin est ignorée ; ARGUS n'envoie donc que le titre et le début du résumé.

## 4. Ce que fait ARGUS avec

### Préparation du texte (`embed::post_text`)
Le titre est nettoyé (`clean_title` : retrait de l'étiquette « Cameroun : » en tête et du nom du média en queue, qui fausseraient la proximité), puis suivi des 240 premiers caractères du résumé : `Titre. Résumé…`.

### Calcul
Bibliothèque **candle** (Rust, sans Python), sur processeur, en nombres à virgule flottante 32 bits, par lots de 16 textes. Les vecteurs sont rangés tels quels (BLOB de 384 × 4 octets) dans la base.

### Usages

| Usage | Détail |
|---|---|
| **Regroupement en récits** | une publication rejoint un récit si le cosinus avec le centre du récit est ≥ 0,70, ou ≥ 0,58 avec confirmation du vocabulaire (≥ 0,35) ; sans modèle : vocabulaire seul (≥ 0,42). Le centre est la moyenne glissante des vecteurs du récit |
| **Démentis proches** | cosinus entre le récit et chaque démenti validé (seuil plus bas : ce n'est qu'une suggestion) |
| **Classifieur « IA »** | une régression logistique apprend, sur ces vecteurs, ce que vos analystes ont qualifié de faux ou trompeur |
| **Thèmes par le sens** | chaque thème est décrit par quelques phrases types (`src/themes.rs`) ; un article prend le thème dont une phrase est la plus proche, **par rapport à la moyenne de ce thème** (voir plus bas) |
| **Recherche des reprises** | proximité entre titres, vocabulaire et sens |

### Thèmes par le sens : ce qui a été réglé
Première tentative : un vecteur moyen par thème. Résultat mauvais : « Sport » et « Diplomatie » (décrits avec des mots très généraux) attiraient presque tout. Deux corrections :

1. un vecteur **par phrase type** (on retient la phrase la plus proche) et non une moyenne qui est un flou vaguement proche de tout ; les mots « Cameroun » et « camerounais » sont retirés des phrases types, car tous les articles les contiennent ;
2. chaque score est **centré sur la moyenne du thème** sur les 400 derniers articles (enregistrée dans la base, clé `themes_mu_v1`) : un thème large doit faire mieux que son propre niveau habituel. Un article reçoit au plus deux thèmes, au-dessus d'un seuil de 0,13 et à moins de 0,04 du meilleur ; sinon aucun, plutôt qu'un thème faux.

Mesure sur les 600 derniers articles (`argus themes`) : sans thème **382 → 167** (les règles de mots-clés seules laissaient 382 articles sans thème) ; répartition équilibrée (aucun thème au-dessus de 80 articles sur 600 contre 296 pour les Sports avant correction). L'accord avec les règles de mots-clés est de 48 % ; ce chiffre est à lire avec prudence : les règles sont elles-mêmes imparfaites, et un article peut légitimement avoir plusieurs thèmes. **Aucun jeu d'articles étiquetés à la main n'a servi à valider les thèmes** : lire quelques dizaines de résultats et corriger les phrases types est la meilleure façon de progresser. Le seuil et la marge se règlent dans `themes.rs`.

## 5. Données associées dans le projet

| Donnée | Où | Contenu |
|---|---|---|
| Jeu d'évaluation du regroupement | `tools/regroupement-eval.tsv` | **34 paires** écrites à la main (français et anglais) : `1` même histoire, `0` histoires différentes |
| Phrases types des thèmes | `src/themes.rs` | 9 thèmes, 3 à 7 phrases chacun |
| Qualifications des analystes | table `narratives` (`status`, `note`, `qualified_by`) | alimentent le classifieur et l'export d'entraînement |
| Démentis validés | table `refutations` | exemples « faux » du classifieur |
| Vecteurs | `posts.emb`, `narratives.emb`, `refutations.emb` | 384 nombres par ligne |
| Modèle du classifieur | `meta.clf_model` | poids de la régression logistique |
| Moyennes par thème | `meta.themes_mu_v1` | calibration décrite ci-dessus |

À la date de rédaction, la base ne contient **aucun récit qualifié** : le classifieur est donc éteint et il n'existe pas encore de données d'affinage.

## 6. Mesurer la qualité

```bash
argus model eval tools/regroupement-eval.tsv --db data/argus.db
```

Résultat actuel sur les 34 paires (meilleur seuil, balayage de 0 à 1) :

| Méthode | Seuil | F1 | Précision | Rappel |
|---|---|---|---|---|
| **Embeddings (MiniLM)** | 0,59 | **0,81** | 0,81 | 0,81 |
| Vocabulaire seul | 0,27 | 0,71 | 0,67 | 0,75 |

À lire avec prudence : 34 paires, c'est un test de bon sens et non une mesure fiable (l'incertitude est grande), et le meilleur seuil est choisi sur ces mêmes paires. En production, le seuil de regroupement (0,70) est volontairement **plus strict** que le meilleur seuil mesuré : une fusion à tort gonfle un récit et peut déclencher une fausse alerte, alors qu'un récit coupé en deux se rattrape. Pour une mesure sérieuse, il faut quelques centaines de paires annotées par vos analystes.

Il n'y a pas, dans cette session, de mesure de vitesse : le calcul se fait sur processeur, par lots de 16, et un cycle de collecte complet prend environ 100 s en tout.

## 7. L'affiner sur vos décisions

**À faire seulement quand les données existent.** Affiner un modèle de 118 millions de paramètres sur peu d'exemples le dégrade (il « oublie » ses langues). Il faut au minimum quelques centaines de paires de chaque sorte, issues de récits **qualifiés**. Qualifier des récits *est* le travail d'annotation (les publications détachées à la main ne sont pas encore exportées).

### Procédure

```bash
# 1. exporter les paires issues de vos décisions
argus export-pairs --db data/argus.db --out paires.tsv
#    label<TAB>texte A<TAB>texte B   (même format que le jeu d'évaluation)
#    1 = deux publications d'un même récit qualifié ; 0 = deux publications de récits qualifiés différents

# 2. affiner (Python, hors d'ARGUS ; pip install sentence-transformers)
python3 tools/finetune/finetune.py paires.tsv --out modele-affine
#    perte contrastive en ligne, 2 époques, taux d'apprentissage 1e-5, 20 % des paires gardées pour vérifier

# 3. comparer AVANT d'installer : mêmes paires d'évaluation, modèle actuel puis modèle affiné
argus model eval tools/regroupement-eval.tsv --db data/argus.db

# 4. installer (l'ancien modèle est conservé dans models/minilm-l12-multilingual.avant)
argus model install --from modele-affine --db data/argus.db

# 5. recalculer tout ce qui est dans l'ancien espace de vecteurs (publications, démentis, thèmes), puis réentraîner
argus regroup --yes --db data/argus.db          # puis « Réentraîner » dans Apprentissage
```

Précautions :
- l'étape 5 est **obligatoire** : mélanger des vecteurs de deux modèles rend les comparaisons absurdes. Les centres des récits déjà qualifiés restent dans l'ancien espace ; faites la bascule quand aucun récit qualifié récent n'est encore actif ;
- le script n'a **pas été exécuté** dans cette session (aucune bibliothèque d'apprentissage installée ici, carte graphique de 2 Go) : à tester sur une machine équipée, ou sur processeur avec un petit nombre de paires ;
- toujours garder un jeu d'évaluation **à part**, jamais utilisé pour l'affinage ;
- revenir en arrière : remplacer `models/minilm-l12-multilingual` par le dossier `.avant`, puis refaire l'étape 5.

### Autres façons de l'améliorer sans l'affiner
- **Corriger les phrases types** des thèmes après relecture des résultats ;
- **Ajouter des paires** au jeu d'évaluation (`label<TAB>A<TAB>B`) à chaque erreur de regroupement constatée ;
- **Ajuster les seuils** `EMB_JOIN`, `EMB_ASSIST`, `LEX_ASSIST` (`narrative.rs`) avec ce jeu enrichi ;
- **Changer de modèle** (par exemple un modèle de plus grande taille) : même procédure d'installation, mais plus lent et plus lourd.

## 8. Limites et risques

- Le sens n'est pas la vérité : deux textes de même sens peuvent être l'un vrai, l'autre faux.
- Les vecteurs de textes très courts (titres de trois mots) sont peu fiables.
- Les titres de journaux de même gabarit (« Reportages exclusifs du samedi… ») se ressemblent entre eux par la forme et non par le fond.
- Biais : un modèle entraîné surtout sur des corpus généraux et occidentaux comprend moins bien les réalités locales. Mesurer sur vos données avant de s'y fier.
