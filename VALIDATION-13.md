# Sillage 0.13.0 · validation du 29 décembre 2026

**Avec fenêtre et son, Sillage gagne les douze duels de CPU stabilisé contre libVLC 3.0.24. En mémoire, il en gagne un sur douze.** Ces résultats concernent quatre mires synthétiques de huit secondes sur un MacBook Air M5. Les deux lecteurs décodent la vidéo par logiciel.

| Résultat de la deuxième série | Fenêtre et son | Mémoire RV32 |
|---|---:|---:|
| Duels gagnés en CPU stabilisé | 12/12 | 1/12 |
| Duels gagnés en CPU total | 12/12 | 12/12 |
| Mires gagnées sur la médiane de CPU stabilisé | 4/4 | 1/4 |
| Images remises par Sillage | 2 400/2 400 | 2 400/2 400 |
| Images en retard d’au moins 40 ms | 0 | 14 |
| Plus grand retard de présentation côté lecteur | 1,5 ms | 199,417 ms |

[Validation précédente](VALIDATION-12.md) · [Empreintes des exécutables](mesures/provenance-13.json) · [Pixels et dates](mesures/pixels-13.json) · [Dépendances et licences](TIERS.md)

Chaque duel oppose les deux lecteurs sur une même mire au même numéro de tour. Les trois temps de chaque case sont exprimés en secondes CPU. Un écart négatif des médianes favorise Sillage. Le temps total comprend le chargement des greffons et le démarrage du lecteur. Il ne suffit donc pas à établir une avance pendant la lecture. Le banc relève le CPU cumulé avec `ps` au centième de seconde. Un écart de cet ordre reste fragile.

## Fenêtre et son

[32 lectures](mesures/fenetre-13.jsonl) · [Vérification stricte](mesures/bilan-av-13.md) · [Empreintes des MP4 avec son](mesures/mires-av-12.json)

| Mire | Sillage, trois essais | libVLC, trois essais | Gains | Écart des médianes | Total médian Sillage / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,44 / 0,57 / 0,56 | 0,65 / 0,67 / 0,65 | 3/3 | -13,8 % | 0,957 / 3,870 |
| H.265 720p | 0,60 / 0,63 / 0,53 | 0,79 / 0,80 / 0,73 | 3/3 | -24,1 % | 0,946 / 3,680 |
| H.264 1080p | 0,66 / 0,67 / 0,87 | 0,92 / 0,88 / 1,09 | 3/3 | -27,2 % | 1,062 / 3,258 |
| H.265 1080p | 0,89 / 0,78 / 0,86 | 1,63 / 1,07 / 1,06 | 3/3 | -19,6 % | 1,306 / 3,225 |

Pour chaque fichier, les lecteurs alternent l’ordre de passage. Une lecture de chauffe par lecteur précède les trois duels. Le banc mesure de 0,6 s à 7,4 s après le signal de départ. Sur les passages mesurés, l’écart maximal aux bornes et à la durée prescrites est de 20,38 ms pour une tolérance de 50 ms. La charge moyenne sur une minute au départ varie de 8,55 à 24,86.

Les pistes vidéo sont remultiplexées sans réencodage avec une piste AAC stéréo synthétique de 375 Hz à 48 kHz, à très faible niveau. Le banc vérifie l’écran interne et les haut-parleurs du Mac avant chaque essai. Sillage compte 2 400 présentations sur surface partagée et 4 608 000 trames stéréo remises à la sortie, sans image sautée, sous-alimentation audio ni perte d’horodatage audio. La [relecture des surfaces](mesures/surfaces-13.txt) contrôle hors chronométrage les pixels des 800 images sur trois surfaces en rotation. Ces compteurs ne mesurent ni la lumière de la dalle ni le signal acoustique.

Le témoin externe utilise la vue AppKit et l’audio de libVLC. Son compteur de présentation s’arrête à 167 images et son compteur interne dépasse le nombre d’images de la source. Le banc vérifie aussi la position finale (7829 à 7948 ms), la visibilité, les tampons audio joués et les pertes déclarées. Ces compteurs ne permettent pas de certifier la présentation physique des 200 images de libVLC.

## Sortie RV32 en mémoire

[48 lectures](mesures/perf-13.jsonl) · [Cadence, mémoire et retards](mesures/bilan-13.md)

| Mire | Sillage, trois essais | libVLC, trois essais | Gains | Écart des médianes | Total médian Sillage / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,40 / 0,43 / 0,37 | 0,43 / 0,41 / 0,35 | 1/3 | -2,4 % | 0,487 / 2,746 |
| H.265 720p | 0,84 / 0,78 / 0,75 | 0,67 / 0,74 / 0,74 | 0/3 | 5,4 % | 0,962 / 4,896 |
| H.264 1080p | 1,26 / 1,20 / 1,27 | 1,22 / 1,11 / 0,95 | 0/3 | 13,5 % | 1,510 / 4,891 |
| H.265 1080p | 1,81 / 1,85 / 1,73 | 1,21 / 1,58 / 1,59 | 0/3 | 14,6 % | 2,033 / 6,076 |

Le banc mesure de la présentation 10 à la présentation 185 et vérifie une cadence comprise entre 24 et 26 images par seconde. Il alterne les positions de Sillage 0.12, Sillage 0.13 et libVLC. Une chauffe accélérée par lecteur précède les trois rotations à vitesse normale. La charge au départ varie de 10,30 à 18,71. Avec libVLC, le rappel de présentation est invoqué de 199 à 200 fois par lecture. Sillage vérifie les dates des 200 images en plus de leur nombre.

Le pic mémoire médian de Sillage est inférieur à celui de libVLC sur les quatre mires. Les 14 retards proviennent tous du premier passage HEVC 1080p. Le plus grand atteint 199,417 ms. Le lecteur a remis les 200 images dans l’ordre pendant ce passage, y compris les images en retard.

### Évolution face à la version 0.12 sur le même banc

| Mire | Écart CPU stabilisé | Écart du pic mémoire | Pic mémoire 0.13 en Mio |
|---|---:|---:|---:|
| H.264 720p | -7,0 % | -7,8 % | 70,9 |
| H.265 720p | -3,7 % | -17,7 % | 67,9 |
| H.264 1080p | 1,6 % | -0,9 % | 134,6 |
| H.265 1080p | 1,1 % | -16,7 % | 126,4 |

## Ce qui a changé

Le lecteur compare deux lignes de 64 pixels à la fois, puis transfère les seuls groupes de 16 × 2 pixels qui changent. La comparaison porte sur les trois plans YUV. La [mesure des zones modifiées](mesures/zones-13.txt) donne en HEVC 1080p une surface moyenne de 24,1 % contre 37,0 % avec les groupes de 64 × 2. Le gain de surface ne se traduit pas proportionnellement en temps CPU. Le lecteur réutilise des vecteurs vides via un canal de retour non bloquant, limité à douze tampons de 1 Mio chacun. Les images denses conservent le repli sur le transfert complet.

En AVC, les macroblocs à mouvement uniforme stockent une seule prédiction. Le filtre partage des calculs de bord et de chrominance. En HEVC, le lecteur regroupe les copies de lignes contiguës et simplifie certains décodages de deux à quatre bits. Les [origines des changements](codecs/ORIGINES.md) précisent les contributions d’Antigravity et de Glimmer. Les variantes M5 des deux lecteurs Rust ont été entraînées sur les mêmes quatre clips distincts des mires mesurées.

## Décodeurs à un fil

[Première série](mesures/decodeurs-13.jsonl) · [Deuxième série](mesures/decodeurs-13-bis.jsonl) · Protocole dans `tools/residus/README.md` du dépôt complet

Les deux séries de 96 passages totalisent 24 décodages par version et par mire. La vérification préalable compare les 200 images de chaque flux au CRC32 YUV de la sortie logicielle de FFmpeg. Les mesures suivantes excluent la conversion RGB, l’audio, la présentation et le calcul du CRC. Le tableau donne les médianes de toutes les lectures des deux séries. La charge au départ varie de 9,04 à 51,26.

| Mire | CPU 0.12 en s | CPU 0.13 en s | Écart | CRC32 YUV |
|---|---:|---:|---:|---|
| H.264 720p | 0,4846 | 0,4667 | -3,7 % | 090dfea7 |
| H.265 720p | 0,4632 | 0,4637 | 0,1 % | 3975daf9 |
| H.264 1080p | 1,0137 | 1,0422 | 2,8 % | 3994242e |
| H.265 1080p | 0,9882 | 1,0331 | 4,5 % | de6be7cb |

Sur les deux séries séparées, le HEVC 720p évolue de 4,6 % puis 1,7 %, et le HEVC 1080p de 6,0 % puis 3,1 %. Les deux séries montrent donc un surcoût HEVC isolé. Le H.264 1080p varie de 7,8 % puis -0,1 %. Les mesures du lecteur complet intègrent aussi la conversion et la réutilisation des tampons.

### Séparer les effets de CABAC et du recadrage

Un [essai supplémentaire de 96 passages](mesures/isolation-hevc-13.jsonl) alterne les quatre combinaisons des deux changements HEVC, sans optimisation guidée par profil. Les médianes de CPU sont en secondes sur douze décodages par case. Le contrôle YUV précède les mesures. Les deux colonnes intermédiaires n’activent qu’un changement à la fois.

| Mire | Base 0.12 | CABAC seul | Recadrage seul | Les deux |
|---|---:|---:|---:|---:|
| HEVC 720p | 0,9484 | 0,9359 | 0,9271 | 0,9222 |
| HEVC 1080p | 2,0392 | 2,0318 | 2,0045 | 2,0372 |

Sans profil, l’ensemble coûte 2,8 % de moins en 720p et 0,1 % de moins en 1080p. Les mesures sur les bibliothèques liées aux lecteurs M5 restent celles à retenir pour les exécutables livrés. Les charges et les conditions de compilation diffèrent. On ne peut attribuer la régression à une seule fonction sur ces résultats.

## Essais antérieurs et limites

- Le [pilote en mémoire](mesures/perf-13-pilotmem.jsonl) utilise les quatre mires sans chauffe et le profil de compilation de la 0.12. Les fonctions modifiées n’ont pas toutes pu utiliser ce profil. L’essai utilise une priorité de décodage plus élevée. Il perd les quatre duels et dépasse 40 ms de retard sur chaque mire. Cette priorité a été retirée. Le [pilote AVC isolé](mesures/decodeurs-13-pilote.jsonl) précède la reconstruction complète du profil.
- La [première série en mémoire](mesures/perf-13-essai1.jsonl) donne [2/12 en CPU stabilisé et 12/12 en CPU total](mesures/bilan-13-essai1.md), avec 2 400 images et aucun retard d’au moins 40 ms. La seconde a été lancée après une baisse de charge du Mac. Les deux séries utilisent les mêmes exécutables.
- La [première série avec fenêtre et son](mesures/fenetre-13-essai1.jsonl) donne douze temps CPU favorables, mais échoue au contrôle des bornes. Le troisième passage de libVLC en HEVC 720p commence sa mesure à 0,67453 s. Le banc entier a été rejoué sans changer les seuils. Aucune paire de la première série ne remplace un résultat de la deuxième.

## Tests

- [Lecteur avec interface](mesures/desktop-13.txt), 153 tests. [Sans interface](mesures/core-13.txt), 136 tests. Ces configurations ont des tests communs.
- [Codecs](mesures/tests-codecs-13.txt), 519 tests, corpus amont inclus. [Clippy avec interface](mesures/clippy-desktop-13.txt) et [sans interface](mesures/clippy-core-13.txt).
- Les deux audits, [arm64](mesures/liaisons-13-arm64.txt) et [M5](mesures/liaisons-13.txt), recensent les services macOS liés au lecteur. Il s’agit d’un moteur logiciel Rust. Les outils de mesure externes ne sont pas livrés dans le ZIP.
- La [matrice fonctionnelle](parite/ecarts.tsv) reste le repère pour les écarts avec VLC et libVLC. Ces mesures n’impliquent aucune parité générale.

## Reproduire les vérifications

Le contrôle strict avec fenêtre réussit. Celui en mémoire échoue. Les [contre-épreuves](mesures/controles-13.txt) vérifient que des résultats altérés en mémoire sont rejetés, notamment une égalité CPU, une image manquante, une borne décalée ou une série incomplète. Retirer `--exiger-12` et `--exiger-gain` pour afficher les mêmes mesures sans exiger une victoire sur chaque duel.

```bash
cargo fmt --check -p sillage
cargo clippy --release --locked -p sillage --all-targets --no-deps -- -D warnings
cargo clippy --release --locked -p sillage --all-targets --no-default-features --no-deps -- -D warnings
cargo test --release --locked
cargo test --release --locked --no-default-features
cargo build --release --locked --bins --examples
cargo build --release --locked --bin sillage --message-format json | target/release/examples/audit
target/release/examples/surface
target/release/examples/bilan < mesures/perf-13.jsonl
target/release/examples/bilan --exiger-12 --exiger-gain < mesures/perf-13.jsonl
target/release/examples/bilan_av --exiger-12 < mesures/fenetre-13.jsonl
```

Le [protocole des codecs](codecs/ORIGINES.md) couvre les corpus supplémentaires et les tests longs. Les commandes suivantes utilisent le dépôt complet, avec les outils de laboratoire absents du ZIP. Définir les chemins absolus `ffmpeg` vers FFmpeg 9.0, `app` vers la copie vérifiée de VLC.app, `avant` vers l’exemple `perf` M5 de la version 0.12 reconstruite depuis `74b0a65` avec le même script de profilage, et `d` vers un dossier vide pour les mesures. Les commandes supposent le répertoire de compilation par défaut.

```bash
mkdir "$d/mires"
python3 tools/mires-perf.py "$ffmpeg" "$d/mires"
bash tools/profiler-m5.sh "$ffmpeg" "$d/m5"
root="$app/Contents/MacOS"
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/perf-vlc tools/perf-vlc.c -lvlc
SILLAGE_TEMOIN=Sillage12 SILLAGE_BASELINE="$avant" SILLAGE_PERF="$d/m5/perf-m5" SILLAGE_CHECK="$d/m5/sillage-m5" \
    python3 tools/comparer-perf.py "$app" "$d/mires" > "$d/passages.jsonl"
target/release/examples/bilan --exiger-12 --exiger-gain < "$d/passages.jsonl"
```

Sur ce Mac, le second banc crée les quatre MP4 sonorisés. Il ouvre les deux lecteurs à tour de rôle sur l’écran Retina interne et utilise les haut-parleurs intégrés à 48 kHz. Il vérifie la configuration avant chaque ouverture. Lancer uniquement dans cet environnement, en conservant le volume du système.

```bash
bash tools/mires-av.sh "$ffmpeg" "$d/mires" "$d/son"
clang -O2 -Wall -Wextra -Werror -fobjc-arc -framework AppKit -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/fenetre-vlc tools/fenetre-vlc.m -lvlc
python3 tools/fenetre.py "$app" "$d/son" "$d/m5/sillage-m5" > "$d/av.jsonl"
target/release/examples/bilan_av --exiger-12 < "$d/av.jsonl"
```

La relecture des surfaces se lance avec `SILLAGE_TEST_MIRES="$d/son" cargo test --release --locked --lib decoded_frames_roundtrip -- --nocapture`. Le protocole des flux élémentaires dans `tools/residus/README.md` utilise les bibliothèques Rust correspondant aux lecteurs M5. Les outils externes sont conservés dans le dépôt et exclus du paquet.
