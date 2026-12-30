# Sillage 0.12.0 · validation du 29 décembre 2026

**Le HEVC 720p sur un fil consomme 8,4 % de CPU en moins que dans la 0.11. Le seuil de douze victoires en lecture stabilisée face à libVLC 3.0.24 reste ouvert.** Les résultats du dernier banc M5 figurent ci-dessous. Les deux modes utilisent le décodage logiciel.

| Sur 12 duels par mode | En mémoire | Fenêtre et son |
|---|---:|---:|
| CPU inférieur en lecture stabilisée | 1/12 | 9/12 |
| CPU inférieur du lancement à la fin | 12/12 | 12/12 |
| Images remises par Sillage | 2 400/2 400 | 2 400/2 400 |
| Retard maximal de présentation côté lecteur | 25,276 ms | 3,758 ms |

Le CPU du processus entier inclut l’initialisation de libVLC et de ses greffons. Il ne démontre pas à lui seul un gain pendant la lecture. Les deux contrôles stricts échouent dès qu’un seul duel est à égalité, défavorable ou ne respecte pas les critères de restitution. Les séries antérieures sont conservées plus bas.

[Version précédente](VALIDATION-11.md) · [Profils et empreintes des exécutables](mesures/provenance-12.json) · [Pixels et dates](mesures/pixels-12.json)

## HEVC 720p sur un fil

La série précédente donnait 0,523 s sur la 0.11 contre 0,459 s sur la 0.10 à un fil. Cette inversion ne se reproduit pas systématiquement. Dans une première reprise alternée de six passages par version, les médianes étaient de 0,3364 et 0,3546 s. Il faut donc distinguer le résultat mesuré d’une attribution causale à un changement de code.

Chaque cellule de temps représente le CPU médian en secondes de douze décodages complets sur un seul fil. L’écart compare la version 0.12 aux deux lecteurs précédents. Une valeur négative correspond à moins de CPU.

| Mire | 0.10 | 0.11 | 0.12 | Écart face à 0.10 | Écart face à 0.11 | CRC32 YUV |
|---|---:|---:|---:|---:|---:|---|
| H.264 720p | 0,7551 | 0,6545 | 0,6506 | -13,8 % | -0,6 % | 090dfea7 |
| H.265 720p | 0,8765 | 0,8550 | 0,7830 | -10,7 % | -8,4 % | 3975daf9 |
| H.264 1080p | 1,6324 | 1,4113 | 1,4025 | -14,1 % | -0,6 % | 3994242e |
| H.265 1080p | 2,0031 | 1,9005 | 1,7433 | -13,0 % | -8,3 % | de6be7cb |

Sur les douze comparaisons HEVC 720p entre la 0.12 et la 0.11, 12 donnent l’avantage à la 0.12.

Le banc de [144 décodages](mesures/decodeurs-12.jsonl) alterne les six permutations des trois versions, deux fois chacune. La charge moyenne sur une minute au départ varie de 44,11 à 89,84. L’extraction du flux ne réencode pas les images. Pour chaque version et chaque mire, le contrôle préalable compare les 200 images YUV à la sortie logicielle de FFmpeg. Les mesures suivantes excluent le calcul du CRC, la conversion RGB, l’horloge de présentation et la sortie audio. Elles incluent la création et la fin du processus. Les témoins 0.10 et 0.11 sont reconstruits depuis `650968a` et `67ed868`. Les trois versions utilisent deux vidéos de 512 × 288 pixels avec rotation et bruit pour guider la compilation. La 0.12 ajoute pour son second essai deux clips à 24 images/s de 864 × 480 avec deux objets mobiles sur fond fixe. Aucune des quatre mires mesurées ne sert à l’entraînement. Les versions sont comparées avec leurs profils respectifs.

## Sortie RV32 en mémoire

[48 passages](mesures/perf-12.jsonl) · [Bilan du CPU, de la mémoire, de la cadence et des retards](mesures/bilan-12.md)

| Mire | Sillage, trois essais | libVLC, trois essais | Gains | Écart des médianes | Total médian Sillage / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,50 / 0,55 / 0,54 | 0,51 / 0,49 / 0,51 | 1/3 | 5,9 % | 0,664 / 3,711 |
| H.265 720p | 0,71 / 0,65 / 0,66 | 0,66 / 0,60 / 0,58 | 0/3 | 10,0 % | 0,824 / 3,940 |
| H.264 1080p | 1,06 / 1,11 / 1,16 | 1,03 / 0,95 / 1,03 | 0/3 | 7,8 % | 1,332 / 4,475 |
| H.265 1080p | 1,39 / 1,79 / 1,69 | 1,31 / 1,51 / 1,48 | 0/3 | 14,2 % | 1,997 / 5,531 |

Le banc alterne Sillage 0.12, libVLC et Sillage 0.11 sur quatre MP4 de huit secondes à 25 images/s. Un passage accéléré prépare chaque lecteur avant les mesures. Les trois suivants sont à vitesse normale. Le lecteur Rust restitue un tampon RV32 emprunté. Le témoin utilise les callbacks de libVLC, avec allocation et libération par image comme dans le banc précédent. Le témoin désactive la suppression d’images en retard et le saut d’images. Le décodage reste logiciel dans les deux lecteurs. La sortie ne comporte ni son ni fenêtre.

Les valeurs de chaque duel sont les secondes CPU entre les présentations 10 et 185. En mémoire, libVLC gagne sur les quatre médianes de CPU stabilisé. Le pic mémoire médian de Sillage est inférieur sur les quatre mires. Sillage rend les 2 400 images attendues, avec un retard maximal de 25,276 ms. La cadence est comprise entre 24,99 et 25,01 images/s. Les callbacks de libVLC signalent entre 199 et 200 présentations par lecture. On mesure jusqu’à la présentation 185 et on conserve les variations du nombre total. La charge au début des passages varie de 8,06 à 24,25.

## Fenêtre et sortie audio

[32 passages](mesures/fenetre-12.jsonl) · [Contrôles par duel](mesures/bilan-av-12.md) · [Empreintes des mires avec son](mesures/mires-av-12.json)

| Mire | Sillage, trois essais | libVLC, trois essais | Gains | Écart des médianes | Total médian Sillage / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,72 / 0,75 / 0,75 | 0,79 / 0,77 / 0,78 | 3/3 | -3,8 % | 1,218 / 4,972 |
| H.265 720p | 0,67 / 0,66 / 0,67 | 0,79 / 0,79 / 0,79 | 3/3 | -15,2 % | 1,079 / 4,024 |
| H.264 1080p | 1,39 / 1,51 / 1,36 | 1,47 / 1,46 / 1,43 | 2/3 | -4,8 % | 2,125 / 5,389 |
| H.265 1080p | 1,85 / 1,89 / 1,58 | 1,82 / 1,83 / 1,85 | 1/3 | 1,1 % | 2,523 / 6,191 |

CPU inférieur sur 9/12 en lecture stabilisée et 12/12 sur le processus entier. Contrôles de restitution réussis sur 12/12.

La vidéo d’origine est remultiplexée sans réencodage avec une piste AAC stéréo à très faible niveau, un sinus synthétique de 375 Hz à 48 kHz. Les quatre contrôles hors chronométrage vérifient les empreintes des images et de leurs dates ainsi que le CRC32 audio `3950ca79`. Chaque lecteur ouvre une fenêtre de 1 280 × 720 ou 1 920 × 1 080 pixels sur l’écran intégré. La sortie audio utilise les haut-parleurs internes. Aucune commande ne règle le volume du système. La comparaison porte sur les processus avec leurs sorties natives, sans accélération matérielle du décodage.

Chaque fichier bénéficie d’une lecture de chauffe par lecteur à vitesse normale, puis de trois duels avec ordre alterné. On mesure le CPU entre 0,6 s et 7,4 s après la première présentation Rust ou le signal de lecture de libVLC. Les points de départ diffèrent légèrement. Les sondes vérifient le décalage temporel de chaque relevé au seuil de 50 ms. Les médianes sont favorables à Sillage sur 3/4 mires. La charge au départ varie de 14,98 à 90,11.

Pour les douze passages mesurés, Sillage remet les 2 400 images au système par surface partagée. Les journaux confirment 4 608 000 trames stéréo sans image sautée ni sous-alimentation audio. Le retard maximal au choix de l’image est de 3,758 ms.

Le [contrôle de relecture](mesures/surfaces-12.txt) hors chronométrage compare les pixels BGRA des trois surfaces tournantes à la sortie RGB du lecteur pour les 800 images des quatre mires. Il couvre la copie intégrale et les mises à jour partielles.

Le témoin indépendant utilise une vue AppKit et la sortie audio native de libVLC. Son compteur de présentations s’arrête entre 167 et 168 images avant la fin effective de lecture. Le compteur de décodage peut aussi dépasser 200. Le contrôle utilise donc l’état de fin, la présence de la vue, sa taille, la position atteinte, les tampons audio joués et les pertes déclarées. Ces compteurs ne certifient pas 200 présentations physiques de libVLC. Pour les deux lecteurs, il faudrait des capteurs pour mesurer le délai réel entre lumière et son.

## Interprétation et portée

Les deux séries relèvent avec `ps` le temps CPU cumulé de tous les fils au centième de seconde. Un écart de l’ordre du centième est fragile. La colonne finale emploie `wait4` pour additionner les temps utilisateur et système sur tout le processus. Elle inclut le chargement des greffons du témoin, la préparation des images et l’arrêt. Les lots anticipés peuvent chevaucher les bornes du relevé stabilisé. Le premier lot contient une image. La limite double jusqu’à 24 images, contre 16 en 0.11. Le lecteur transmet aussi un lot lorsque le délai de préparation expire ou que le budget de 32 Mio serait dépassé. La présentation et le décodage échangent un lot à la fois sur un canal sans réserve. Sur macOS le fil de décodage local demande la classe de qualité de service utilisateur `USER_INITIATED`. Le CPU du serveur de fenêtres et celui des services audio du système ne sont pas inclus. Ces résultats ne prédisent ni l’autonomie ni la consommation sur d’autres vidéos ou machines.

Les [modifications des codecs](codecs/ORIGINES.md) portent notamment sur CABAC, le traitement des coefficients, la prédiction de mouvement et les corrections SAO. La fenêtre utilise les mises à jour successives des blocs YUV. Une boucle d’événements native attend les échéances audio. À taille identique, la copie BGRA alimente une réserve d’au plus cinq surfaces. Le chemin logiciel classique assure le redimensionnement et sert de repli.

Les essais exploratoires restent accessibles. La [première série en mémoire](mesures/perf-12-alpha.jsonl) ne gagne qu’un duel stabilisé sur douze selon son [bilan](mesures/bilan-12-alpha.md). En fenêtre, les essais avec [softbuffer](mesures/fenetre-12-alpha.jsonl), les [premières surfaces partagées](mesures/fenetre-12-beta.jsonl) puis la [boucle native](mesures/fenetre-12-delta.jsonl) couvrent chacun deux mires seulement. Les deux derniers essais exploratoires ont réutilisé un profil antérieur partiellement incompatible. Ils ont guidé le développement. Les profils des séries complètes ont été reconstruits.

Le premier essai complet a donné 2/12 [en mémoire](mesures/bilan-12-essai1.md) et 3/12 [avec fenêtre et son](mesures/bilan-av-12-essai1.md) en lecture stabilisée. Les deux scores étaient de 12/12 sur tout le processus. Les [48 lectures en mémoire](mesures/perf-12-essai1.jsonl), les [32 lectures avec sorties natives](mesures/fenetre-12-essai1.jsonl), les [144 décodages à un fil](mesures/decodeurs-12-essai1.jsonl) et leurs [empreintes](mesures/provenance-12-essai1.json) sont conservés.

Le HEVC 720p à un fil passe alors de 0,9445 s en 0.10 et 0,8992 s en 0.11 à 0,8406 s en 0.12. En revanche, la variante AVC consomme davantage de CPU que la 0.11 sur les deux résolutions. Les [32 mesures AVC complémentaires](mesures/avc-isolation-12.jsonl) sans profil sur le 720p donnent des médianes de 0,639 s pour la 0.11, 0,669 s avec la modification CABAC seule, 0,654 s avec la modification chromatique seule et 0,674 s avec les deux. Les écarts varient selon le tour. Le second essai conserve donc les sources AVC de la 0.11. Il cumule aussi les blocs modifiés depuis la dernière utilisation de chaque surface partagée et adapte l’entraînement du compilateur. Ces changements simultanés et les variations de charge empêchent d’attribuer tous les gains à une seule cause.

Une deuxième série complète, avec les mêmes binaires que les tableaux ci-dessus, conserve la [lecture en mémoire](mesures/perf-12-essai2.jsonl) et la [lecture en fenêtre](mesures/fenetre-12-essai2.jsonl). Elle remporte [1/12 en mémoire](mesures/bilan-12-essai2.md) et [12/12 avec fenêtre et son](mesures/bilan-av-12-essai2.md) pour le CPU stabilisé. Le CPU total est inférieur sur les 24 duels. Les contrôles stricts échouent dans les deux modes. Les charges au départ ont varié de 31,38 à 147,05 en mémoire et de 12,52 à 67,79 en fenêtre. En mémoire, 198 images du dernier HEVC 1080p dépassent 40 ms de retard, avec un maximum de 5,710 s et une cadence de 14,43 images/s. La 0.11 atteint 21,67 images/s au même tour. Une image H.264 1080p est également en retard. En fenêtre, une seule image du premier H.264 720p est sautée. Le total est de 2 399 images et 4 608 000 trames stéréo sans sous-alimentation audio. La dernière série reprend les quatre fichiers et les deux modes en entier après une baisse de charge. Aucune paire individuelle n’est remplacée.

- Les [tests avec interface](mesures/desktop-12.txt) passent (152) ainsi que les [tests sans interface](mesures/core-12.txt) (135). Ces deux suites se recouvrent.
- Les [tests des codecs](mesures/tests-codecs-12.txt) passent (515), y compris les essais longs. Les vérifications Clippy [avec](mesures/clippy-desktop-12.txt) et [sans interface](mesures/clippy-core-12.txt) traitent les avertissements comme des erreurs.
- Les contrôles de liaisons [arm64](mesures/liaisons-12-arm64.txt) et [M5](mesures/liaisons-12.txt) ne relèvent que des bibliothèques macOS. Le [détail des dépendances](TIERS.md) distingue le code Rust du lecteur des services natifs et des outils externes.
- Le lecteur reste expérimental. Les 8 484 repères et 97 correspondances partielles de la [matrice](parite/ecarts.tsv) ne constituent pas une certification de parité avec VLC. Cette version ne crée aucune capacité matérielle HEVC sur A8.

## Reproduire les vérifications

Depuis la racine du dépôt, ces commandes utilisent le lecteur arm64 standard. Les deux commandes portant `--exiger-12` renvoient le code 1 sur les données livrées. Retirer cette option et `--exiger-gain` pour afficher les bilans sans imposer de seuil de performance.

```bash
cargo fmt --check -p sillage
cargo clippy --release --locked -p sillage --all-targets --no-deps -- -D warnings
cargo clippy --release --locked -p sillage --all-targets --no-default-features --no-deps -- -D warnings
cargo test --release --locked
cargo test --release --locked --no-default-features
cargo build --release --locked --bins --examples
cargo build --release --locked --bin sillage --message-format json | target/release/examples/audit
target/release/examples/surface
target/release/examples/bilan < mesures/perf-12.jsonl
target/release/examples/bilan --exiger-12 --exiger-gain < mesures/perf-12.jsonl
target/release/examples/bilan_av --exiger-12 < mesures/fenetre-12.jsonl
```

Le [protocole des codecs](codecs/ORIGINES.md) couvre les corpus supplémentaires et les tests longs. Les commandes suivantes utilisent le dépôt complet, avec les outils de laboratoire absents du ZIP. Définir les chemins absolus `ffmpeg` vers FFmpeg 9.0, `app` vers la copie vérifiée de VLC.app, `avant` vers l’exemple `perf` M5 de la version 0.11 reconstruite depuis `67ed868` avec le même script de profilage, et `d` vers un dossier vide pour les mesures. Les commandes supposent le répertoire de compilation par défaut.

```bash
mkdir "$d/mires"
python3 tools/mires-perf.py "$ffmpeg" "$d/mires"
bash tools/profiler-m5.sh "$ffmpeg" "$d/m5"
root="$app/Contents/MacOS"
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/perf-vlc tools/perf-vlc.c -lvlc
SILLAGE_TEMOIN=Sillage11 SILLAGE_BASELINE="$avant" SILLAGE_PERF="$d/m5/perf-m5" SILLAGE_CHECK="$d/m5/sillage-m5" \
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
