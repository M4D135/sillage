"""Vérifier le dossier de mesures sans lecteur ni téléchargement."""
from pathlib import Path
from resultats import compare, read, seek, eng, modes, keys

def verifier():
    dossier = Path(__file__).resolve().parent
    contexte = read("provenance")
    assert set(contexte["films_sha256"]) == set(keys)
    lignes, bilan = compare()
    for ligne in lignes:
        for lib in eng:
            assert 0 < ligne[lib]["images"] <= 400
    for mode in modes:
        for lib in eng:
            stat = bilan[mode][lib]
            print(mode, lib, stat["images"], "images,",
                  round(1000 * stat["cpu_s"] / stat["images"], 3), "ms CPU/image")
    qualite = read("qualite")
    assert len(qualite) == 16
    assert sum(c["vibe"]["images"] for c in qualite.values()) == 531
    for codec in ("h264", "hevc"):
        assert sum(c["codec"] == codec for c in qualite.values()) == 8
    for nom, cas in qualite.items():
        assert cas["url"].endswith("/" + nom + ".zip")
        assert cas["url"].startswith("https://www.itu.int/")
        assert len(cas["archive_sha256"]) == 64
        for lib in ("vibe", "vlc_format_impose"):
            mesure = cas[lib]
            ok = (mesure["code"] == 0 and mesure["octets"] > 0
                  and mesure["md5_yuv"] == cas["md5_attendu"])
            if lib != "vibe":
                ok = ok and mesure["avcodec"] and mesure["demux"]
            assert mesure["conforme"] == ok
            if not ok:
                print(lib, nom, "sans sortie" if not mesure["octets"] else "écart")
    for lib in ("vibe", "vlc_format_impose"):
        print(lib, sum(x[lib]["conforme"] for x in qualite.values()), "sur 16")
    commandes = seek()
    for lib in eng:
        print(lib, commandes[lib])
        for codec in ("264", "265"):
            for essai in read("navigation")[codec][lib]:
                for cible, _, image, attente, _ in essai["etapes"][5:]:
                    if attente:
                        assert image in (cible, cible+1) and 0 < attente <= 3000000
        total = valides = 0
        for n in (2, 6, 8):
            son = read("audio")[str(n)][lib]
            assert son["code"] == 0 and son["trames"] == 15360
            assert sorted(son["ordre"]) == list(range(n))
            assert len(son["ecarts_par_canal"]) == n
            assert son["canaux_valides"] == son["ecarts_par_canal"].count(0)
            total += son["trames"] * n
            valides += son["canaux_valides"]
        formats = read("formats")
        assert len({x["format"] for x in formats}) == 10
        for cas in formats:
            r = cas[lib]
            assert r["lisible"] == (r["code"] == 0 and r["images"] > 0)
        print(lib, total, "échantillons,", valides, "canaux conformes,",
              sum(r[lib]["lisible"] for r in formats), "formats ouverts")
    assert len((dossier / "passages.jsonl").read_text().splitlines()) == 32

if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Exécuter sans l’option -O de Python.")
    verifier()
