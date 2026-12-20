# Apprentissage automatique en Rust : ce qui est fait, ce qui est possible

**Réponse courte : oui, et ARGUS en fait déjà.** Le calcul tourne dans le même binaire, sur processeur, sans Python ni service externe.

## Ce qui tourne déjà

| Fonction | Technique | Où |
|---|---|---|
| Regroupement des publications par le sens | **Réseau de neurones** pré-entraîné (transformeur MiniLM multilingue, 384 dimensions) exécuté avec la bibliothèque **candle** (inférence pure Rust) ; similarité cosinus et seuils réglés sur un jeu étiqueté | `embed.rs`, `narrative.rs` |
| Score « IA » (faux ou trompeur) | **Régression logistique** écrite à la main sur les embeddings, avec régularisation, poids par récit (un récit compte une fois) et **validation croisée par groupes** : chaque récit est prédit par un modèle qui ne l'a jamais vu. Les scores ne s'affichent qu'avec 5 récits par catégorie et 70 % de précision mesurée | `classifier.rs` |
| Apprentissage continu | Le modèle se réentraîne à chaque qualification d'un récit et à chaque démenti validé ; il apprend donc **votre** définition du trompeur | `classifier.rs`, page Apprentissage |
| Images reprises par d'autres médias | **Empreinte perceptuelle** dHash 64 bits (réduction à 9×8 pixels, comparaison des voisins) et distance de Hamming | `images.rs` |
| Fiabilité des médias, reprises coordonnées | Statistique simple (part de récits faux sur les récits qualifiés ; titres quasi identiques de plusieurs médias dans l'heure) | `web.rs`, `narrative.rs` |
| Thèmes, pays, lieux | Règles et annuaires (pas d'apprentissage) | `nlp.rs` |

Choix délibéré : avec quelques dizaines ou centaines de récits qualifiés, un modèle linéaire sur de bons embeddings est plus fiable et plus explicable qu'un gros réseau, et il s'entraîne en moins d'une seconde.

## Ce que l'écosystème Rust permet

| Besoin | Outil Rust | Remarque |
|---|---|---|
| Exécuter un modèle de langage ou de vision pré-entraîné | `candle` (déjà utilisé), `ort` (ONNX Runtime), `burn` | possible sur CPU ; GPU avec l'option CUDA de candle |
| Modèles classiques (SVM, forêts, k-means, arbres) | `linfa`, `smartcore` | suffisants pour la plupart des tâches tabulaires |
| Entraîner ou affiner un réseau | `candle` (autograd), `burn` | possible, mais plus manuel que PyTorch |
| Segmentation en jetons | `tokenizers` (déjà utilisé) | la même bibliothèque que Hugging Face |
| Détection de langue | `whatlang`, `lingua` | léger |

**Limites honnêtes** : l'écosystème d'entraînement est moins riche qu'en Python (peu de recettes toutes faites, pas d'équivalent de la bibliothèque `transformers` pour l'affinage). La pratique courante est donc : *entraîner ou affiner en Python si besoin, exporter les poids (`safetensors` ou ONNX), exécuter en Rust* — ce que fait déjà ARGUS pour MiniLM.

## Améliorations réalistes pour ARGUS

Classées par rapport gain / effort :

1. **Thèmes par similarité sémantique** *(faible effort, gain immédiat).* Aujourd'hui 247 articles sur 369 sont « sans thème » car la classification repose sur des mots-clés. On peut décrire chaque thème par quelques phrases types, calculer leur embedding avec le modèle déjà chargé, et affecter un article au thème le plus proche (au-dessus d'un seuil). Aucun nouveau modèle, aucune donnée à étiqueter ; les corrections des analystes pourraient ensuite l'affiner.
2. **Détection d'anomalies de volume** *(faible).* Moyenne mobile et écart-type par région et par thème pour signaler « 4 fois plus de publications que d'habitude », en complément des alertes sur les récits.
3. **Reconnaissance d'entités** (personnes, organisations, lieux) *(moyen).* Un modèle NER multilingue exécuté avec candle remplacerait l'annuaire de lieux et alimenterait des fiches « acteurs ».
4. **Ton envers le Cameroun et ses forces** *(moyen).* Un modèle de sentiment multilingue local, au lieu de passer par une IA en ligne.
5. **Étiquettes d'images** *(moyen).* Un modèle type CLIP (candle) pour décrire ou rechercher des images sans API externe, avec un traitement par lots en tâche de fond.
6. **Regroupement par densité** (HDBSCAN) *(moyen).* Pour découvrir des récits émergents au lieu d'attendre qu'une publication ressemble à un récit existant.
7. **Affinage du modèle de regroupement sur vos données** *(élevé).* À faire hors ligne (Python), puis exporter les poids vers ARGUS ; à envisager quand plusieurs milliers de paires de publications seront étiquetées.

## Ce qu'il ne faut pas attendre

- Un modèle ne **prouve** rien : le score « IA » est un signal de priorisation, jamais un verdict ; la qualification reste humaine.
- Sans suffisamment de récits qualifiés des deux côtés, le classifieur reste volontairement éteint plutôt que d'afficher des scores trompeurs.
- Le français camerounais, les langues locales et l'argot (camfranglais) sont moins bien couverts par les modèles multilingues généraux ; la qualité s'évalue sur vos données (`argus model eval`).
