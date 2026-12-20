# Guide d'utilisation

ARGUS s'utilise dans un navigateur. Trois rôles existent :

| Rôle | Peut |
|---|---|
| **lecteur** | consulter tous les écrans. |
| **analyste** | en plus : qualifier les récits, créer des démentis, gérer mots-clés, sources et destinataires d'alertes, demander une analyse par IA. |
| **admin** | en plus : valider les démentis écrits par d'autres, créer des comptes, régler la plateforme (Réglages), voir le journal et les sauvegardes. |

Les boutons **FR / EN** et **CYAN** (palette de couleurs) sont en haut à droite. Les écrans s'adaptent aux téléphones.

## Connexion

![Connexion](img/01-connexion.png)

Nom d'utilisateur, mot de passe, puis code à 6 chiffres de l'application d'authentification. Après plusieurs échecs, la connexion est ralentie. Les sessions expirent d'elles-mêmes.

## Tableau de bord

![Tableau de bord](img/02-tableau-de-bord.png)

- **Colonne de gauche** : *Situation* (état des alertes et indice de tension de 0 à 100), *Activité* (un barreau par jour ou par heure, la partie claire étant ce qui est retenu par l'analyse), *Régions* et *Villes les plus citées*.

- **La carte** : cliquez une **ville** pour zoomer dessus. Une fiche s'ouvre avec le nombre de publications et de médias sur 7 jours, la courbe par jour, les images des articles, les thèmes, les pays cités avec la ville et les dernières publications. « Dossier complet » ouvre la liste entière ; Échap ou un clic sur le fond de carte dézoome.
- **Balayage** : un faisceau fait un tour toutes les 9 secondes. Chaque ville citée par la presse sur la période s'illumine d'un anneau quand le faisceau passe dessus ; plus l'anneau est grand, plus la ville est citée.
- **Pays voisins** : le tracé des pays autour du Cameroun, en pointillés, avec leur nom.

![Zoom sur une ville](img/20-zoom-ville.png)
- **Centre** : la carte du Cameroun. Chaque région est colorée et porte son nombre de publications ; les villes sont cliquables et un clic ouvre le panneau de la région. Les boutons du haut activent ou masquent les pays voisins, les villes, la grille, le balayage, la couleur par région et le fond clair. Un avertissement signale les sources en panne.
- **Machine à remonter le temps** (sous la carte) : fait revivre la carte heure par heure sur 24 h ; « EN DIRECT » revient au présent. Les quatre compteurs du bas : publications, récits suivis, sources, récits à qualifier.
- **Colonne de droite** : *Récits à traiter*, classés par propagation. Chaque carte indique la région, le niveau (faible, moyen, élevé), le nombre de publications et de sources, la reprise coordonnée éventuelle et, quand le classifieur est fiable, un score « IA ».
- **Bandeau du bas** : les titres des récits qui défilent.
- **Période** : 24 h ou 7 jours (boutons dans *Activité*).

### Un récit en détail

![Détail d'un récit](img/03-recit-detail.png)

Un clic sur un récit ouvre sa fiche : publications dans l'ordre, premier média, vitesse de propagation, proximité de chaque publication avec le récit, démentis proches proposés, historique des actions et, à la demande, **l'analyse par IA** (résumé, affirmations vérifiables, signaux d'alerte, éléments à vérifier). Un analyste peut :

- **qualifier** le récit : vrai, faux, trompeur ou à vérifier, avec une note ;
- **détacher** une publication qui n'a rien à y faire ;
- rédiger ou rattacher un **démenti**.

Chaque qualification nourrit le classifieur (page Apprentissage) et le score de fiabilité des médias.

### Une région

![Région](img/04-region.png)

Les publications de la région, par ville, avec la provenance de chacune (lieu cité, sinon pays du média).

## Flux en direct

![Flux en direct](img/05-flux-en-direct.png)

Toutes les publications lues, avant même le filtre de pertinence. La page se met à jour **toute seule** : un battement léger interroge le serveur toutes les 5 secondes et, dès qu'un article arrive, les chiffres, les barres, les anneaux et la courbe glissent vers leurs nouvelles valeurs (le voyant « EN DIRECT » indique l'âge de la dernière mise à jour).

- **Évolution par thème** : aires empilées par thème dans le temps ; la ligne en tirets est celle des médias étrangers ; le point qui pulse est l'instant présent. Survolez pour le détail.
- **Répartition** : origine des médias, plateformes, pertinence.
- **Heure de publication** (heure du Cameroun) et **médias les plus actifs** : histogrammes.
- **Classification par thème** : Défense, Sécurité, Politique, Économie, Santé, Sport, Société, Infrastructures et climat, Diplomatie. Un clic filtre le flux.
- **Thèmes par région** : carte de chaleur ; un clic filtre sur le thème et la région.
- **Aperçus en direct** : mosaïque des dernières images.
- **Filtres** : origine (camerounais / étranger), thèmes, pays cités, régions, médias, plateformes. Les compteurs se recalculent à chaque clic. S'ajoutent la période, « Avec image » et « Pertinents seulement ».

### Une publication, au niveau atomique

![Publication](img/06-publication-atomique.png)

La fiche d'une publication donne : l'identité du média, la provenance et sa base (déclarée ou déduite de l'adresse web), l'image, les publications qui portent la même image, la chronologie exacte (publication, détection, délai), le contenu, le thème, les doublons de titre ailleurs, le récit auquel elle appartient, l'historique du média et l'état de son flux. Deux boutons font appel à l'IA configurée : **décrire l'image**, et **résumer et traduire** (avec le ton employé envers le Cameroun).

## Regard de l'étranger

![Regard de l'étranger](img/07-regard-etranger.png)

Ce que disent les médias basés hors du Cameroun (BBC, RFI, France 24, Jeune Afrique, The Africa Report, Al Jazeera, recherches Google Actualités en anglais et en français). Seuls les articles qui parlent du Cameroun sont gardés. Pays des médias, sujets abordés, dernières publications ; le bouton de droite filtre le flux en direct sur ces seuls médias. Le pays d'un média inconnu peut être corrigé par un analyste (« Pays non précisé »).

## Réglages (administrateur)

![Réglages](img/08-reglages.png)

Tout se règle ici, **sans fichier** : serveur d'e-mail, Twilio (SMS et WhatsApp) ou passerelle SMS, jeton Telegram, clé YouTube, jeton d'entrée des publications, affichage des signatures, adresse publique. Chaque groupe a un bouton **Tester**. Les mots de passe et clés sont chiffrés ; une fois enregistrés, la case reste vide avec la mention « déjà renseigné ». Laisser vide ne change rien.

### Intelligence artificielle

![Modèles d'IA](img/09-reglages-ia.png)

Ajoutez autant de modèles que voulu : **Ollama** ou **LM Studio** (sur la machine, rien ne sort), **OpenAI**, **Anthropic**, **Mistral**, **Groq**, **OpenRouter** ou tout serveur compatible OpenAI. « Lister les modèles » interroge le serveur, « Tester » vérifie qu'il répond. Choisissez un modèle pour les textes et un pour les images (« Comprend les images »). L'IA n'est appelée que lorsqu'un analyste clique, et ne reçoit que le texte ou l'image concernés.

## Apprentissage

![Apprentissage](img/10-apprentissage.png)

Montre où en est le classifieur : nombre de récits qualifiés par catégorie, précision mesurée par validation croisée, et les récits à qualifier en priorité (ceux qui lui apprendraient le plus). Les scores « IA » n'apparaissent que lorsqu'il y a au moins 5 récits de chaque catégorie **et** une précision d'au moins 70 %. « Réentraîner » le relance.

## Recherche

![Recherche](img/11-recherche.png)

Recherche plein texte sans tenir compte des accents ni de la casse, sur les titres et résumés ; tous les mots saisis doivent apparaître. Raccourci : `/`.

## Démentis

![Démentis](img/12-dementis.png)

Les réponses officielles. Un démenti est écrit par un analyste puis **validé par une autre personne** : tant qu'il est « en attente de validation », il n'est ni proposé sur les récits ni utilisé pour entraîner le classifieur. Un auteur ne peut pas valider son propre texte.

## Rapports

![Rapports](img/13-rapports.png)

Rapports PDF (hebdomadaire automatique, quotidien, ou à la demande) : situation, récits, régions, médias. Le rapport quotidien part par e-mail aux destinataires qui l'ont demandé.

## Sources et alertes

![Sources et alertes](img/14-sources-alertes.png)

- **Mots-clés suivis** : ce qui rend une publication pertinente.
- **Flux supplémentaires** : un flux RSS ou une chaîne YouTube (`UC…`) à ajouter.
- **Alertes** : destinataires (e-mail, SMS, WhatsApp, Telegram), niveau minimal (moyen, élevé, propagation), rapport quotidien. Une alerte ne contient que le titre et des compteurs, jamais le texte des publications.

## Comptes, Système, Journal (administrateur)

![Comptes](img/15-comptes.png)
![Système](img/16-systeme.png)

La page **Système** résume la santé : âge de la dernière collecte, flux qui répondent, regroupement par le sens ou par le vocabulaire, IA configurée, espace disque, sauvegardes et état du journal. Les **sauvegardes chiffrées** se lancent et se téléchargent d'ici.

![Journal](img/17-journal.png)

Le **Journal** garde chaque action sensible (connexion, qualification, validation, réglage, sauvegarde). Chaque ligne contient l'empreinte de la précédente : modifier ou supprimer une ligne passée est détecté et signalé sur la page Système.

## Sur téléphone

![Tableau de bord mobile](img/18-mobile-tableau.png)
![Flux mobile](img/19-mobile-flux.png)
