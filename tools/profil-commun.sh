# À charger avec source, commun à profil-films.sh et profil-spark.sh.
# Un profil sans correspondance ne produit aucune erreur. Compter les fonctions
# qu'il ne couvre pas : zéro sous Linux. Sur Mac, l'éditeur de liens retire du
# programme d'apprentissage les fonctions inutilisées, qui restent sans
# compteurs. Une autre cible que celle de l'apprentissage perd les fonctions
# génériques sur un type de la bibliothèque standard.
compiler_avec_profil() {
    local log=$1 c
    shift
    SILLAGE_PROFILE_CHECK=1 cargo build --locked --release "$@" 2> "$log" || {
        grep -A9 '^error' "$log" | head -60 >&2
        return 1
    }
    for c in rust_h264 rust_h265 vibe_lib_core; do
        echo "$c, fonctions absentes du profil : $(grep -c "^warning: $c\..*no profile data available" "$log" || true)"
    done
    echo "Fonctions modifiées depuis l'apprentissage : $(grep -c 'hash mismatch' "$log" || true)"
}
