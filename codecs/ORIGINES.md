# Décodeurs intégrés à Sillage

Les deux bibliothèques sont des versions locales modifiées. Les versions des paquets indiquent leur base amont. Les manifestes privés utilisent uniquement les bibliothèques, sans les exemples ni leurs dépendances graphiques. Les exemples `annexb_avc` et `annexb_hevc` sont des ajouts de Sillage. Les 62 fichiers Rust des deux dossiers `src` ont été repris des paquets vérifiés. Les README et les textes MIT et Apache-2.0 de chaque projet sont conservés à l’identique. Les références aux exemples et aux commandes dans ces deux README concernent les dépôts d’origine.

| Base amont et révision | Empreinte SHA-256 du paquet Cargo |
|---|---|
| [rust_h264 0.6.1](https://github.com/roticv/rust_h264/tree/64363352b2796624da4d86b7b4ee3ff2ba9f69e7) · [MIT](avc/LICENSE-MIT) · [Apache-2.0](avc/LICENSE-APACHE) | `49a852e1544c48fba7d072620420c602f195092e3774655584ef5e4e6fd056a9` |
| [rust_h265 0.5.0](https://github.com/roticv/rust_h265/tree/81ac0ad248ce9e7edd74a7410db0daa147d68d25) · [MIT](hevc/LICENSE-MIT) · [Apache-2.0](hevc/LICENSE-APACHE) | `136c8cbd70fc2e95b3d40a089a06f8af6a5d913aae29954ef26faf78369773f6` |

## 31 décembre 2026 · Décodage par blocs

Les noyaux SIMD traitent un bloc entier par appel, avec un seul contrôle des limites du plan. Ils refusent les cas qu’ils ne couvrent pas, comme les bords de l’image et plus de huit bits par échantillon. Le calcul par échantillon prend alors le relais. L’AVX2 est utilisé quand le processeur le propose. Voir les [mesures sur le Spark](../PLATEFORMES.md#décodage-par-blocs-série-sur-le-spark).

H.264, dans `avc/src`

- Prédiction, `partition.rs`, `inter_pred.rs` et `simd/{avx2,neon,x86,scalar}.rs`. Chaque partition est interpolée directement dans l’image. La seconde liste y est moyennée au passage.
- Macroblocs inter, `inter_mb.rs`, `decode_cabac.rs` et `decode_cavlc.rs`. Les tranches P et B partagent un même chemin, piloté par des tables. Les voisins sont repérés une fois par macrobloc. Un macrobloc immobile se copie ou se mélange d’un seul tenant, poids implicites compris.
- Résidus, `reconstruct.rs`, `residual.rs`, `pps.rs` et `simd/transform.rs`. Les facteurs d’échelle sont calculés une fois par PPS. Les transformées ajoutent deux blocs à la fois sur 16 bits. Les transformées sur 32 bits traitent les sommes de coefficients trop grandes et les profondeurs supérieures.
- CABAC, `cabac.rs`. La carte des coefficients et les niveaux partagent un moteur dont les contextes viennent d’une table calculée à la compilation.
- Filtre, `deblock.rs`. Seize octets par macrobloc remplacent quatre-vingts. Les forces des quatre bords d’une direction se calculent ensemble, par masques. Les noyaux NEON et SSE2 travaillent sur place.
- Mémoire, `decoder.rs`, `dpb.rs` et `threading.rs`. Les plans et les tables se remplissent rangée par rangée, juste avant le décodage. Le décodeur annonce au processeur les lignes de référence des macroblocs suivants.

HEVC, dans `hevc/src`

- `blocks.rs`, `x86/` et `neon/`. Interpolation, moyenne des deux listes, transformées inverses de 8 × 8 à 32 × 32 et filtre de luminance, en AVX2 et en NEON. Le filtre des chromas, les décalages SAO et l’ajout des résidus ont aussi leurs noyaux AVX2.
- `inter_pred.rs`. La seconde prédiction d’un bloc bidirectionnel est moyennée ligne par ligne avec la première.

Dans les deux `nal.rs`, la recherche des octets anti-émulation écarte d’un coup les tranches de 64 octets qui n’en contiennent pas.

Trois défauts sont corrigés.

- En HEVC, la seconde passe d’un filtre sur deux axes sature au lieu de replier. Un résultat pouvait atteindre 33 150 et donnait alors du noir.
- En H.264, une image dont seule la dernière tranche est intra garde le mouvement de ses autres tranches pour le mode direct des images B suivantes.
- En H.264, une tranche qui décode à nouveau des macroblocs, comme dans un flux abîmé, les reprend à neuf.

Les tests comparent les noyaux à une écriture directe de la norme ou au calcul par échantillon. `random_slices.rs` décode 124 flux aux données aléatoires couvrant la syntaxe CABAC, avec les empreintes du décodeur précédent, corrigé du troisième défaut. Modifications écrites et mesurées avec Claude Code. Les licences MIT et Apache-2.0 des deux décodeurs restent applicables.

## 30 décembre 2026 · Priorité des images H.264

- AVC, `avc/src/threading.rs`. Le lecteur peut indiquer au décodeur parallèle une fonction à appeler avant chaque image sur le fil qui la décode. La fonction est choisie à la mise en file. Elle reste facultative et le décodeur ne dépend d’aucune API de gestion des priorités. Un test utilise un flux à plusieurs tranches par image puis désactive la fonction.

## 30 décembre 2026 · Bords des images H.264

- AVC, `avc/src/inter_pred.rs`. Pour les blocs dont le mouvement dépasse le bord, une fenêtre locale réplique les dernières colonnes et lignes utiles avant de réutiliser les noyaux de prédiction du reste de l’image. Calcul par échantillon conservé si la fenêtre ne tient pas. Contrôles différentiels sur la luminance, les chromas, les champs et les vecteurs extrêmes. Proposition de Claude Code revue et intégrée dans Sillage.

## 30 décembre 2026 · Prédiction HEVC en Rust

La série 25 intègre la [variante Intra mesurée séparément dans la série 24](../LECTURE-4K.md#essais-complémentaires-hors-classement). Les blocs de 4, 8, 16 et 32 pixels ont des chemins spécialisés pour la prédiction, les références voisines et l’ajout direct des résidus. Six tests comparent notamment les sorties aux calculs scalaires et contrôlent les limites des écritures. Les quatre fichiers modifiés sont `cu_tree.rs`, `inter_pred.rs`, `intra_pred.rs` et `shared.rs`. Les licences MIT et Apache-2.0 du décodeur d’origine restent applicables.

## 30 décembre 2026 · Passage du H.264 progressif au décodage parallèle

Dans [le décodeur ordonné](avc/src/decoder.rs), Sillage termine l’image à la frontière entre deux images progressives. [Le décodeur parallèle](avc/src/threading.rs) reprend les paramètres SPS et PPS et le tampon des images de référence. Les images déjà terminées conservent leurs métadonnées et le lecteur rétablit l’ordre de présentation. Les flux entrelacés restent sur le décodeur initial. Les tests comparent les trois plans et les dates avant et après le changement.

## 30 décembre 2026 · Interpolation diagonale H.264

Dans [le chemin NEON](avc/src/simd/neon.rs), le filtre vertical à six coefficients utilise des entiers signés de 16 bits. Pour chaque bloc de seize pixels, les six dernières lignes suffisent au calcul de la diagonale et du quart de pixel associé. Le décalage et la saturation sont vérifiés face à la version scalaire, notamment sur les [64 combinaisons de lignes extrêmes](avc/src/simd/mod.rs). Les licences et les attributions d’origine restent applicables.

## 30 décembre 2026 · Décodage des coefficients 4K

- H.264, `avc/src/cabac.rs`. Pour les coefficients résiduels, un registre de 64 bits permet de lire 48 bits à chaque recharge. Une table de 256 lignes de huit octets donne les quatre intervalles possibles et les deux états suivants. À la fin du bloc, le lecteur restitue les mots lus en avance. La voie à 16 bits traite les états initiaux hors plage et sert de référence aux tests.
- H.264, `neighbor.rs`, `slice_context.rs`, `decode_cabac.rs` et `decode_cavlc.rs`. La prédiction consulte directement les types des macroblocs voisins. Elle évite une allocation à la taille de l’image pour chaque macrobloc intra.
- H.264, `residual.rs` et `decode_cabac.rs`. Seuls les coefficients de luminance présents sont remis à l’échelle. Une valeur continue seule remplit le bloc. La première passe 8 × 8 ignore les lignes nulles, en conservant le terme d’arrondi. Les tranches P et B partagent la reconstruction des blocs inter codés. Ces adaptations H.264 reprennent des propositions de Claude Code vérifiées sur les corpus des décodeurs et les films.
- HEVC, `hevc/src/cabac.rs` et `cabac_tables.rs`. Une lecture indexée par état précède le choix du quartile. La table de production occupe 2 Kio. Les tests comparent chaque transition et la position du lecteur avec le calcul précédent, qui utilise une table de 8 Kio.

Les [mesures de décodage seul](../mesures/decode-20.jsonl) distinguent les variantes expérimentales et les deux références. Le [protocole Mac](../LECTURE-4K.md) précise les limites de ces mesures.

## 30 décembre 2026 · Restitution UHD sur Mac

- H.264, `avc/src/picture_sync.rs`. Un lecteur en attente enregistre la première ligne dont il a besoin. L’écrivain publie toujours sa progression. Il prend le verrou pour réveiller les lecteurs quand la première demande est satisfaite. Une vérification sous verrou après inscription évite de manquer un réveil. Un test couvre plusieurs demandes simultanées, dont deux pour la même ligne et une au-delà de la fin de l’image.
- H.264, `avc/src/threading.rs`, et HEVC, `hevc/src/decoder.rs` et `parallel.rs`. Le lecteur peut initialiser chacun des fils permanents de décodage. Sur le bureau macOS, il demande la même classe de service que pour le fil qui prépare les images. Sans initialisation particulière, les appels existants conservent leur comportement.
- HEVC, `hevc/src/inter_pred.rs`. Sur AArch64 avec NEON, la seconde passe verticale des filtres à quatre et huit coefficients traite quatre échantillons signés à la fois. Deux sommes sur 32 bits précèdent le décalage de six bits. Cette voie exige une largeur multiple de quatre et vérifie l’étendue de la source avant les lectures SIMD. Le test différentiel inclut des pas impairs, les deux extrêmes signés et des sentinelles autour de la sortie.

## 30 décembre 2026 · Interpolation HEVC

La fonction `fractional_row` de `hevc/src/inter_pred.rs` utilise les opérations NEON de Rust sur AArch64. Pour les phases fractionnaires des tables 8-12 et 8-13, le signe de chaque coefficient est fixe. Le calcul élargit les octets lors des produits et additionne ou soustrait les termes sur seize bits. La somme des valeurs absolues est bornée par 112 × 255. Les accès vérifient la portée du dernier coefficient et la largeur complète avant de lire les vecteurs.

Les autres architectures, les échantillons de 10 et 12 bits et les largeurs non multiples de huit conservent le calcul générique. La passe verticale sur les intermédiaires signés de 16 bits garde ses accumulateurs de 32 bits. Le test `fractional_axes_match_signed_scalar_without_padding` contrôle les deux axes, les adresses décalées, toutes les phases fractionnaires et les bords sans marge. Le test de deux passes reste actif. Voir les [résultats sur les films](../DEMARRAGE.md).

## Modifications locales du 29 décembre 2026

- AVC, `cabac.rs`, `decoder.rs` et `dpb.rs`. La table CABAC de 8 Kio fournit les transitions, le décalage et la plage déjà renormalisée du symbole le moins probable. Un test de seuil donne le décalage du symbole le plus probable. Évite une copie quand une image ne sert pas de référence et ne requiert aucune opération de gestion de la mémoire.
- AVC, `inter_pred.rs` et `simd/neon.rs`. Interpolation des chromas sur un seul axe, pondérations implicites et cas neutres. La suggestion du Spark sous Glimmer a été adaptée au noyau NEON existant. Les positions aux bords conservent le calcul par échantillon.
- AVC, `slice_context.rs` et `deblock.rs`. Écriture directe des macroblocs sans mouvement et sans résidu en 8 bits 4:2:0 progressif, avec contrôles des références et des poids. Les index identiques ne demandent qu’une recherche de référence. Le filtre évite les arêtes internes sans coefficients dont la force est nulle.
- HEVC, `cabac.rs` et `cabac_tables.rs`. Même précalcul de la plage et du décalage dans les entrées de 64 bits de la table des transitions. Les deux bibliothèques vérifient ces changements contre leur calcul de référence.
- HEVC, `inter_pred.rs`. Copie directe des échantillons entiers en 8 bits à l’intérieur des plans. Moyenne directe lorsque les deux références restent immobiles et que les deux poids sont implicites et égaux. Le chemin conserve les attentes de fin de filtrage des lignes de référence.
- HEVC, `sao.rs`. Filtrage par bande sur les échantillons contigus et calcul des voisins uniquement si nécessaire, avec une contribution d’Antigravity adaptée pour saturer les additions.

### 30 décembre 2026 · H.264 en parallèle

- Dans `avc/src/deblock.rs`, `decoder.rs`, `dpb.rs` et `mv_pred.rs`, le décodeur publie les quatre indicateurs de mouvement quasi nul par macrobloc avec les lignes de référence terminées. Une prédiction spatiale directe peut les consulter sans attendre l’image complète. Cela concerne les références progressives à tranche unique avec inférence 8×8. La prédiction temporelle et les cas sans indicateur continuent de consulter la table complète.
- Dans `avc/src/threading.rs`, les images progressives à tranche unique qui ne servent pas de référence évitent une seconde allocation des plans. Le filtrage des arêtes reste actif. Un test différentiel vérifie les quatre coins, les deux listes de prédiction et l’abandon d’une image. Le lecteur Mac utilise `with_spatial_rows(false)` pour éviter le surcoût observé en lecture 4K à vitesse normale. Sur tvOS la publication par ligne reste active. Les deux modes sont confrontés au décodeur série sur le corpus amont. Voir les [mesures AVC](../AVC-CHAMBRE.md).

### Sillage 0.16, essais sur PC

- Dans `avc/src/simd/x86.rs`, le filtrage diagonal H.264 par SSE2 conserve les six sommes horizontales non arrondies. Une seule nouvelle ligne est filtrée à chaque descente. Le mélange au quart de pixel et la saturation finale suivent le calcul scalaire.
- Dans `avc/src/simd/mod.rs`, un test compare les cinq positions fractionnaires concernées pour quatre géométries, jusqu’au dernier octet accessible avec un pas de sortie différent de la largeur. Les licences et les attributions du décodeur restent inchangées.

### Sillage 0.15

Les bases et les licences restent celles du tableau ci-dessus. Les adaptations portent sur les fichiers suivants.

- Dans `avc/src/inter_pred.rs`, `avc/src/simd/{mod,neon,scalar,x86}.rs`, `avc/src/slice_context.rs` et `avc/src/mv_pred.rs`, la compensation de mouvement luminance fractionnaire traite des blocs complets de largeurs 4, 8 et 16 en NEON (fenêtre glissante verticale, filtres horizontaux à deux chargements `vext`/`vextq`, passe séparable 2D, pondérations unidirectionnelles et bidirectionnelles vectorisées, écriture directe en mémoire avec pas de ligne et réutilisation verticale chroma 1D). Un test différentiel (`sillage_v15_block_and_weights_match_scalar`) couvre ces noyaux contre la référence scalaire. Les blocs hors limites et les autres architectures conservent leur repli sûr.
- Dans `avc/src/decode_cabac.rs`, la pondération s’applique à la partition utile. Dans `avc/src/cabac.rs`, le rechargement du registre lit une paire big-endian (avec test sur paires complètes, partielles et absentes) et `get_cabac_bypass_bits` groupe les lectures de contournement (MVD et suffixes Exp-Golomb des résiduels), vérifié par le test différentiel `avc_bypass_bits_matches_loop`.
- Dans `avc/src/deblock.rs`, deux prédictions uniformes permettent une seule comparaison du mouvement par bord sans ignorer les coefficients non nuls, `QpMemo` passe à un cache direct à 4 entrées et les paramètres d’arêtes uniformes 8/10 bits (`LANES == 4`) sont précalculés en table `const`.
- Dans `avc/src/threading.rs`, un pool persistant de fils de travail remplace la création d’un fil par image.
- Dans `hevc/src/inter_pred.rs`, la première passe du filtre bidimensionnel conserve des lignes contiguës à la largeur du bloc, et l’arrondi/moyenne bidirectionnelle 8 bits (`PixelSink::done`, `bi_average_row`) utilise des noyaux NEON sans branchement. Dans `hevc/src/residual_coding.rs`, la table 2D `group` des sous-blocs est remplacée par un masque de bits `u64`.

Les [comparaisons YUV](../mesures/plans-15.jsonl) portent sur le code lié au lecteur M5. Les corpus amont restent externes.

### Sillage 0.14

- En AVC, `cabac.rs` sélectionne une fois par bloc la table des niveaux supérieurs à un. La lecture unaire conserve le contexte localement et écrit son état final une fois. Le décalage et la recharge des lectures de contournement sont partagés. Ces changements adaptent une proposition de Glimmer sur le Spark. Le calcul principal des transitions est inchangé.
- En HEVC, `cabac.rs` décode deux bits de contournement par deux lectures successives et reprend la division groupée dès trois bits. Le test différentiel de la version précédente vérifie la position et les registres du lecteur.
- Dans `deblock.rs`, chaque mot de 64 bits rassemble les forces des deux moitiés de quatre arêtes de luminance. Le filtre traite les arêtes actives dans l’ordre initial. Les deux orientations ont chacune leur parcours. Le filtre écrit les deux côtés ensemble lorsque les deux sont modifiables. Le test compare les positions et les deux forces à des lectures indépendantes.
- Dans `sao.rs`, le calcul des plans utiles par rangée reprend une proposition d’Antigravity. La copie inclut les voisins verticaux et diagonaux, ainsi que toutes les rangées en présence de blocs protégés. Le chemin NEON traite les contours 8 bits par groupes de seize échantillons, avec une addition saturée et un test différentiel contre la formule scalaire. Les autres profondeurs conservent leur chemin générique.
- En HEVC, `cu_tree.rs` construit sur la pile les candidats à la fusion jusqu’à l’indice demandé. Le plafond de cinq vient de l’en-tête de tranche. Dans les tests unitaires, chaque sélection est comparée à celle de la liste complète. Dans `sao.rs`, les corrections de bande 8 bits utilisent aussi NEON, avec vérification des 32 origines de bande, des saturations et des fins de ligne.
- En HEVC, `residual_coding.rs` spécialise le même calcul pour les transformations 8 bits sans matrice de mise à l’échelle, contournement, adaptation Rice persistante, alignement CABAC ou précision étendue. Un test différentiel compare les coefficients et l’état du décodeur arithmétique sur 384 entrées.
- En AVC, `mv_pred.rs` calcule la médiane des deux composantes par minimum et maximum. Deux voisins de référence zéro et de même mouvement donnent directement la médiane, avant la correction par le bloc colocalisé. Dans `slice_context.rs`, une prédiction spatiale écrite à l’identique sur les seize blocs évite une seconde comparaison. Dans `decoder.rs` et `decode_cabac.rs`, un macrobloc sauté d’une image vierge conserve les différences de mouvement déjà nulles. Les tranches complémentaires les remettent à zéro explicitement.
- Dans le filtre AVC `deblock.rs`, deux arêtes de chrominance à huit échantillons partagent les seize voies du même calcul si les paramètres sont identiques. Les indices de quantification différents, les plans tronqués et les profondeurs supérieures gardent leur chemin individuel. Le test différentiel couvre les deux directions. La carte des coefficients significatifs dans `cabac.rs` utilise directement la position pour les contextes linéaires. Les tables des blocs 8×8 et des coefficients continus en 4:2:2 restent actives.
- Dans le filtre AVC, un macrobloc inter sans résidu, de mouvement uniforme, peut aussi être ignoré en entier si chaque voisin présent à gauche ou en haut a les mêmes propriétés, les mêmes références, les mêmes POC et les mêmes vecteurs. Les tests comparent les arêtes ignorées au calcul normal des forces de bord.

### Sillage 0.13

- En AVC, `deblock.rs` et `slice_context.rs` conservent une prédiction unique quand les deux listes et les deux vecteurs sont identiques sur les seize blocs. Les autres macroblocs stockent seize prédictions. Les deux tables de POC restent développées pour la prédiction temporelle.
- Les changements du filtre, adaptés de la proposition d’Antigravity, portent sur les forces de bord entre macroblocs uniformes sans résidu, la réutilisation des paramètres de quantification et les paramètres Cb/Cr. La mémoïsation reste locale à une invocation pour un type de pixel et deux décalages de chrominance fixes.
- En HEVC, `decoder.rs` copie une plage contiguë par plan quand le recadrage est uniquement vertical. Le chemin par lignes reste actif si la largeur change. Le test couvre le monochrome, le 4:2:0, le 4:2:2 et le 4:4:4.
- Dans `cabac.rs`, une adaptation de la proposition de Glimmer sur le Spark traite directement les lectures de zéro ou un bit. Deux à quatre bits peuvent être lus sans recharge quand le bit sentinelle reste dans les seize bits de poids faible. Le test différentiel vérifie aussi la position et les registres de fin.

### Sillage 0.12

- En HEVC, `cabac.rs` recharge les registres par paires d’octets, avec remplissage par zéro lorsqu’un octet manque.
- Les sources du décodeur AVC retenu restent identiques à celles de la 0.11. Les variantes de recharge CABAC et de déquantification des coefficients chromatiques introduisaient un surcoût mesuré. Les résultats des [32 essais isolés](../mesures/avc-isolation-12.jsonl) et le correctif exploratoire `tools/residus/avc-essai-12.patch` restent disponibles dans le dépôt.
- En HEVC, `residual_coding.rs` permute à la compilation les cinq tables de contextes selon les trois ordres de parcours. Dans un groupe, chaque décision écrit à l’indice courant et seule une décision positive fait avancer cet indice. La position zéro reste implicite quand les quinze autres positions d’un groupe intérieur codé sont nulles.
- Dans `inter_pred.rs`, la proposition d’Antigravity pour les bords réplique les extrémités et copie la partie intérieure sur huit bits. Les plans incomplets et les profondeurs supérieures gardent la lecture scalaire. Quand les deux références désignent exactement la même image et que leurs vecteurs coïncident, la prédiction double sans pondération se réduit à une prédiction simple. Les tests comparent les bords et les arrondis aux formules scalaires. La copie des blocs entiers choisit sa largeur avant la boucle de lignes.
- Dans `sao.rs`, les plans dont les cinq corrections sont nulles ne nécessitent aucun filtrage. Cette adaptation d’une piste du Spark attend la lecture des trois plans, car Cr hérite du type et de la direction de Cb avant de recevoir ses propres corrections. Une copie de référence reste nécessaire pour les voisins des autres blocs.

### Sillage 0.11

- En AVC, `decoder.rs` et `decode_cabac.rs` gardent le contexte entre macroblocs séquentiels, isolent la prédiction des blocs sautés et évitent de recopier des métadonnées aussitôt remplacées. Une image sans usage comme référence garde les identifiants nécessaires au filtre et économise les deux tableaux de prédiction temporelle. Le décodeur refuse une promotion incohérente en référence en cours d’image.
- En AVC, `slice_context.rs` exploite les vecteurs directs déjà nuls et partage le calcul des références hors MBAFF. Dans `chroma.rs`, les deux plans partagent les mêmes voisins hors MBAFF. Un bloc avec seulement un coefficient constant reçoit directement cette valeur après arrondi.
- En AVC, `deblock.rs` calcule ensemble les quatre forces d’une arête et partage les paramètres de quantification des arêtes internes, à partir du travail d’Antigravity. Le test différentiel compare 4 096 vecteurs de quatre forces au calcul individuel.
- En AVC, `mv_pred.rs` court-circuite la recherche du second voisin lorsque le premier impose déjà un vecteur P nul. Pour une prédiction B directe spatiale, deux voisins de la même tranche qui donnent des références et vecteurs nuls dans les deux listes suffisent à fixer les deux médianes. `slice_context.rs` traite explicitement la pondération à parts égales. `deblock.rs` répartit chaque seuil entre les lignes du segment et évite les filtres à seuil nul. Le test différentiel compare les 625 combinaisons de quatre forces sur 52 indices, pour deux profondeurs et deux tailles de segments.
- En HEVC, `deblock.rs` évite des lectures de voisinage quand la force est nulle. Il laisse de côté les arêtes dont le seuil bêta est nul et les demi-arêtes protégées des deux côtés.
- En HEVC, `cabac.rs` groupe jusqu’à seize décisions équiprobables, avec une seule recharge possible. Le chemin bit à bit reste disponible pour les autres cas. Le test compare les bits, la plage, le registre et la position de lecture après 673 200 combinaisons.
- En HEVC, `residual_coding.rs` partage l’état des voisins entre la détection du groupe et la carte des coefficients. Pour les groupes sans reste à décoder, à échelle uniforme et sans contournement de la quantification, le décodeur calcule directement les niveaux et la parité du signe caché. Les autres cas conservent le traitement complet.

- En HEVC, le traitement des groupes à un coefficient dans `residual_coding.rs` reprend une proposition du Spark sous Glimmer, adaptée au décodeur local. Les groupes concernés n’ont pas de signe caché. Le calcul spécialisé conserve l’ordre des décisions CABAC et l’alignement du signe. Il exclut les matrices particulières, le contournement de la quantification, les coefficients élargis et l’adaptation persistante du paramètre de Rice.
- En HEVC, `decoder.rs` et `slice.rs` reconnaissent le cas où toutes les pondérations actives sont neutres. Pour chaque plan des deux listes, le poids doit être exactement la puissance de deux du dénominateur et le décalage doit être nul. Le test vérifie les arrondis des prédictions simple et double de 8 à 12 bits.

## Tests avec les corpus amont

`cargo test --release --locked` lance les tests de Sillage avec ses médias synthétiques. Les tests internes des bibliothèques demandent en plus les dossiers `testdata` correspondants, absents des paquets Cargo. Ces médias externes de validation restent hors du ZIP et du dépôt. Une commande `--workspace` exige aussi ces fichiers.

Pour reproduire le contrôle complet, depuis le dépôt, définir `corpus` vers un nouvel emplacement de travail et exécuter dans Bash les commandes suivantes. Elles vérifient les archives avant d’extraire les seuls dossiers de test. Laisser les liens absents avant exécution.

```bash
set -eu
mkdir "${corpus:?dossier de travail absolu}"
for c in 264 265; do
    if [ "$c" = 264 ]; then
        rev=64363352b2796624da4d86b7b4ee3ff2ba9f69e7
        hash=61ba756e4983541ed161b2bff6ed8ac032eb6715751a8013b805ead9f26cbe49
        path=avc
    else
        rev=81ac0ad248ce9e7edd74a7410db0daa147d68d25
        hash=45d3c7ad081d6615a557d5fa1def221649bd48b59ec4272b64962d5585df5bea
        path=hevc
    fi
    curl -fsSL "https://codeload.github.com/roticv/rust_h$c/tar.gz/$rev" -o "$corpus/$c.tar.gz"
    printf '%s  %s\n' "$hash" "$corpus/$c.tar.gz" | shasum -a 256 -c -
    mkdir "$corpus/$c"
    tar -xzf "$corpus/$c.tar.gz" -C "$corpus/$c" --strip-components=1 "rust_h$c-$rev/testdata"
    test ! -e "codecs/$path/testdata"
    ln -s "$corpus/$c/testdata" "codecs/$path/testdata"
done
RUST_H265_WPP_DIR="$corpus/265/testdata" cargo test --release --locked -p rust_h264 -p rust_h265 --lib -- --include-ignored --test-threads=2
unlink codecs/avc/testdata
unlink codecs/hevc/testdata
```

### Sillage 0.16, deuxième série sur PC et Spark

- Le calcul CABAC de `avc/src/cabac.rs` intègre le [correctif du Spark](../tools/residus/cabac-spark-16.patch). La copie du correctif sert à reproduire la série historique sur la révision indiquée dans [les essais](../PLATEFORMES.md).
- Dans `avc/src/simd/x86.rs`, le calcul des chromas conserve les paires de la ligne précédente pour les largeurs de quatre et huit pixels. La compilation SSSE3 regroupe les six coefficients des filtres axiaux par paires. Les tests comparent les bords sans marge avec les calculs scalaires.
- Dans `hevc/src/inter_pred.rs`, la première passe sur octets traite huit sorties par SSSE3 quand la cible le permet. La seconde passe verticale sur les sorties intermédiaires signées utilise SSE2 sur x86-64. Les autres tailles gardent le calcul existant. Les licences et auteurs restent inchangés.

### Moteur intégrable

- `hevc/src/sps.rs` conserve l’échelle des échantillons et le codage par trames que le VUI annonce, pour l’application qui restitue les images. Il en donne aussi la taille et le réordonnancement, et `hevc/src/pps.rs` indique si des images peuvent rester masquées. Ces lectures décident de l’emploi de la puce vidéo. Le décodage n’en dépend pas.
- `hevc/src/blocks.rs` contrôle la hauteur d’un bloc avant d’y ajouter les lignes du filtre. Les blocs acceptés restent les mêmes.

### 2 janvier 2027 · Mémoire du décodeur HEVC

- Dans `hevc/src/rowfilter.rs` et `hevc/src/sao.rs`, le décodage parallèle par image conserve pour le filtre SAO une rangée de blocs et ses deux lignes voisines. Un plan sans correction sur une rangée ne fournit que la ligne utile à la suivante. Le décodeur préserve les échantillons des blocs sans perte et PCM. Le test `streamed_sao_matches_whole_planes_across_skipped_rows_and_pcm` compare le résultat au filtrage sur les plans entiers pour les quatre formats de chrominance en 8, 10 et 12 bits.
- Dans `hevc/src/cabac_tables.rs` et `hevc/src/cabac.rs`, les 16 bits disponibles de chaque entrée contiennent les quatre décalages de renormalisation LPS. Le test `sillage_all_bin_transitions` compare les transitions au calcul de référence. Ces modifications conservent les licences du décodeur.

Sur Apple TV HD A8, deux lectures de 200 images HEVC 3 840 × 2 160 par version, en logiciel et avec sortie RGBA hors écran, donnent un pic résident moyen de **208,3 Mio** contre **240,6 Mio** pour `9687a9b`. La cadence passe de 7,13 à 7,19 images/s. Cet écart de vitesse est trop faible pour conclure sur deux passages. La cible de 25 images/s reste hors de portée de cette version sur cet appareil. Les 200 empreintes RGBA de la vidéo 4K et les 200 du 1080p correspondent aux références logicielles du Mac.
