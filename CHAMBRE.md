# Sillage sur l’Apple TV HD de Chambre

**30 décembre 2026 · AppleTV5,3 · A8 · tvOS 26.6.1**

[**Suite des essais H.264 sur Chambre**](AVC-CHAMBRE.md) · Lecture continue en 1080p et mesures 4K. Les chiffres ci-dessous décrivent la campagne précédente.

[Comparatif par vidéo](CHAMBRE.html) · [Données brutes](mesures/tvos-chambre-16.jsonl) · [Binaires mesurés et bibliothèques liées](mesures/tvos-banc-16.json) · [Protocole reproductible](tools/tvos/README.md)

Sur les deux films 720p au premier plan, **Sillage respecte 25 images/s sur six passages**. Le banc a remis 1 200 images dans l’ordre sans retard de 40 ms ou plus. Le pire retard 720p atteint 11,7 ms. **Le HEVC 1080p atteint également 25 images/s, sans retard de 40 ms sur 600 images**, avec un démarrage médian de 1,53 s. Le H.264 1080p demeure trop lent. La 4K a été décodée intégralement, avec une cadence très inférieure au temps réel. La supériorité CPU sur VLC reste à démontrer.

Le test porte sur le décodage logiciel de fichiers MP4 et la conversion en mémoire RV32. L’écran de progression indique le nombre d’images traitées. Le banc ne joue ni le film sur HDMI ni le son pendant la mesure CPU. La sortie audio, l’interface de lecture, la synchronisation avec l’écran et le direct sur tvOS restent à valider. L’A8 ne gagne aucune capacité matérielle HEVC avec ce port.

## Comparaison au premier plan

Médianes de trois passages par média, sauf la 4K avec un seul passage exploité par codec et lecteur. Le témoin utilise libVLC 3.0.23 Vetinari du [kit tvOS VideoLAN](https://download.videolan.org/pub/cocoapods/prod/TVVLCKit-3.7.3-319ed2c0-79128878.tar.xz). Les essais Mac de la [version 0.15](VALIDATION.md) utilisent libVLC 3.0.24.

Le tableau retient la livraison unitaire du HEVC 1080p. La section sur la réserve détaille les autres essais. Les deux programmes cumulent le temps CPU de leurs fils entre les rappels 10 et 185. À 25 images/s, ces 175 intervalles durent sept secondes. Le compteur « retards » concerne Sillage et cumule tous les essais. L’origine temporelle est la première image prête. Le délai de démarrage est donc mesuré à part.

| Film | i/s Rust | i/s libVLC | CPU Rust | CPU libVLC | Retards Rust | Rappels libVLC par passage |
|---|---:|---:|---:|---:|---:|---|
| H.264 720p | 25,00 | 25,02 | 4,30 s | 3,26 s | 0 / 600 | 199, 199, 199 |
| HEVC 720p | 25,00 | 25,15 | 4,84 s | 4,86 s | 0 / 600 | 199, 201, 201 |
| H.264 1080p | 22,04 | 25,32 | 10,52 s | 5,99 s | 581 / 600 | 200, 202, 200 |
| HEVC 1080p | 25,01 | 23,93 | 10,32 s | 9,54 s | 0 / 600 | 199, 188, 192 |
| H.264 2160p | 4,74 | — | 47,26 s | — | 197 / 200 | 142 |
| HEVC 2160p | 8,30 | 14,18 | 39,72 s | 18,47 s | 198 / 200 | 206 |

**Aucune victoire CPU comptabilisée sur ces séries.** Sillage livre 200 images horodatées à chaque passage. Le témoin RV32 signale des rappels de présentation sans PTS individuels. Son compteur peut dépasser 200 ou rester en dessous, même si le compteur de pertes interne indique zéro. On ne peut pas en déduire le nombre d’images distinctes. Les chiffres disponibles sont indicatifs. À 142 rappels, le second repère CPU manque. Le premier relevé HEVC 4K de libVLC a été écarté car un préfixe de console empêchait de récupérer sa ligne JSON complète. Le passage de remplacement est indiqué ci-dessus.

Avant le réglage du HEVC 1080p, la cadence du milieu du film atteignait 25,91 images/s pendant le rattrapage. Elle ne suffit pas à valider le temps réel. En 720p, le premier rappel médian du banc Rust arrive après 850 ms en H.264 et 812 ms en HEVC. Les pics mémoire médians du processus sont respectivement de 75,6 et 82,1 Mio.

## Effet du deuxième fil de décodage

Mesures de débit maximal en arrière-plan sur les mêmes fichiers, sans attente de présentation et avant réglage de la réserve. Les mesures CPU portent ici sur le décodage vidéo entier. Trois passages par case, tri des PTS conservé.

| Film | Débit initial | Deux fils | CPU initial | CPU deux fils |
|---|---:|---:|---:|---:|
| H.264 720p | 24,87 i/s | 29,46 i/s | 8,49 s | 9,11 s |
| HEVC 720p | 21,90 i/s | 36,08 i/s | 9,53 s | 9,52 s |
| H.264 1080p | 9,86 i/s | 11,80 i/s | 20,97 s | 22,36 s |
| HEVC 1080p | 9,64 i/s | 16,44 i/s | 21,43 s | 21,88 s |

Le deuxième fil accélère le rendu des quatre fichiers, avec un coût CPU supérieur dans trois cas. Les classes de priorité, le régime de fonctionnement de la puce et les conditions du système peuvent changer entre exécutions. Aucune mesure énergétique n’a été faite.

## Horloge et réserve

Le lancement sans activation de la TV permet les mesures courtes. Il expire pour les longs décodages. Les premières demandes de premier plan ont été refusées par tvOS pendant la veille. Les lectures complètes en 4K ont ensuite eu lieu sur Chambre réveillée.

- **Initial** désigne le banc sur le moteur de départ avec un fil de décodage en 720p et 1080p.
- **Parallèle** active sur tvOS deux fils à partir de 720p pour les fichiers locaux. Le direct conserve son chemin. L’AVC entrelacé reste séquentiel.
- **Réserve** prépare au plus 16 images en 720p, puis utilise des lots de quatre. Cette version a servi aux essais 4K, sans changer la file UHD.
- **Mach** partage avec macOS l’attente monotone et la priorité du fil de décodage. En arrière-plan, les six passages 720p présentent 782 retards sur 1 200 images. Les relevés distinguent les images déjà tardives à leur arrivée et les réveils tardifs après une image prête. Le mode visible mesure le même exécutable. Les 1 200 images sont alors à l’heure selon le seuil de 40 ms. Il faut donc distinguer les deux conditions d’exécution.

### Réglage 1080p sur les films au premier plan

| Variante HEVC | Démarrage médian | RSS médian | CPU vidéo total médian | Retards sur 600 |
|---|---:|---:|---:|---:|
| Jusqu’à 7 images au départ | 540 ms | 117,6 Mio | 13,18 s | 413 |
| 24 images puis 5 lots de 4 | 1 325 ms | 159,8 Mio | 12,81 s | 4 |
| 28 images puis 5 lots de 4 | 1 545 ms | 158,9 Mio | 12,88 s | 5 |
| 24 images puis 6 lots de 4 | 1 407 ms | 170,4 Mio | 12,90 s | 2 |
| **24 images puis livraison unitaire** | **1 525 ms** | **153,5 Mio** | **12,90 s** | **0** |

Le réglage retenu plafonne la préparation initiale à 24 images ou 72 Mio avec une échéance vérifiée à chaque image après une seconde de préparation. Ensuite, le producteur peut déposer jusqu’à 24 images en attente, une par une. Le pire retard constaté est de 29,63 ms. La réserve déplace une partie du décodage avant le dixième rappel. Le gain de CPU vidéo total entre la première et la dernière variante est d’environ 2 %. Ce résultat concerne ces extraits de huit secondes. Il ne valide ni le direct prolongé ni tous les profils HEVC.

En H.264 1080p, préparer 24 images au départ laisse 453 retards sur 600 et porte le premier rappel médian à 1 458 ms contre 746 ms. Le lecteur garde le démarrage court. Les chiffres 720p et H.264 1080p du comparatif proviennent de la variante Mach. La variante finale modifie seulement la file HEVC 1080p et ajoute le numéro de l’image la plus tardive au relevé.

## Contrôles de fidélité

Le banc vérifie les dimensions et chaque PTS de 0 à 7 960 000 µs, par pas de 40 000 µs. Les six films ont les mêmes empreintes RGB24 et PTS sur Apple TV et Mac. Le contrôle audio porte sur 384 000 couples stéréo par film, à 48 kHz. L’empreinte des dates vaut `8e483309`, celle du signal décodé `3950ca79`. Ces contrôles sont indépendants des mesures de cadence. Les empreintes de contrôle ne prouvent pas la conformité de tous les profils des codecs.

Les prises de vues et leur attribution sont décrites dans [TIERS.md](TIERS.md). Les quatre fichiers avec son de la campagne Mac sont identifiés par [leur SHA-256](mesures/film-av-15.json). Les références de couleur 1080p et 2160p sont reprises du [contrôle 0.15](mesures/pixels-film-15.json). Les anciennes mires synthétiques 720p du 29 décembre et les prises de vues 720p du 30 décembre sont deux corpus différents.

La variante de transformation inverse HEVC proposée par Glimmer a été [testée séparément sur Mac](tools/residus/README.md). Aucun des six cas n’a amélioré la médiane CPU. Elle reste hors du lecteur et des mesures tvOS.


## État de la campagne

La campagne conserve **124 relevés**, dont six références Mac et quatre essais témoins interrompus avant le 185ᵉ rappel. Le contrôle automatique rejette une cadence universelle de 25 images/s. Le 1080p H.264 et la 4K restent ouverts. Les trois contrôles indépendants de l’horodatage, de la couleur et de l’audio passent sur les six films.

Les tests du paquet Sillage donnent 159 succès avec interface et 140 sans fonctionnalités par défaut. Les huit tests du contrôleur de mesures passent. Le formatage et Clippy ont été vérifiés sur les cibles de travail. Les mesures sur Mac du [comparatif 0.15](COMPARATIF.html) restent historiques. Le binaire Mac distribué localement n’a pas été remplacé.

L’application éphémère et le témoin ont été retirés. Une interrogation de la liste des applications de Chambre a confirmé l’absence du paquet de développement. Aucune autre télévision ni application de production n’a été modifiée.
