"""Contrôles du format de traces en mémoire Windows, sans DLL ni film."""

from io import StringIO
import json
from pathlib import Path
import runpy
import unittest

analyse = runpy.run_path(str(Path(__file__).with_name("analyser-windows.py")))["analyse"]


def load(rows):
    def stream(items):
        return StringIO("\n".join(map(json.dumps, items)))

    index = {str(i): [i, "pixels"] for i in range(200)}
    frames = [{"media": f, "sha256": f, "images": index} for f in films]
    return analyse(stream(frames), stream(rows))


films = [f"{c}-{h}.mp4" for c in (264, 265) for h in (1080, 2160)]


class WindowsTrace(unittest.TestCase):
    def setUp(self):
        def sample(film, trial, player):
            h = int(film[4:8])
            trace = (["@s 0 0 0"] if player == "Rust" else
                     [f"@i 0 0 I420 {h * 16 // 9} {h}", "@m 0", "drain 0 1"])
            return dict(mode="video", player=player, media=film, sha256=film,
                        trial=trial, lines=trace + ["fin 1 1 1"])

        self.rows = [sample(f, t, p) for f in films for t in (1, 2, 3) for p in ("VLC", "Rust")]

    def test_arrival_after_end_and_missing_frames(self):
        r = load(self.rows)[0]
        self.assertEqual((r["frames_at_end"], r["frames_after_wait"]), (0, 1))
        self.assertEqual(r["missing"], list(range(1, 200)))

    def test_missing_and_duplicate(self):
        for rows in (self.rows[:-1], self.rows + self.rows[:1]):
            with self.assertRaises(ValueError):
                load(rows)

    def test_different_source(self):
        self.rows[0]["sha256"] = "different"
        with self.assertRaises(ValueError):
            load(self.rows)

    def test_invalid_end(self):
        for value in ("drain 1 2", "drain 1 0", "no signal"):
            self.rows[0]["lines"][2] = value
            with self.assertRaises(ValueError):
                load(self.rows)


if __name__ == "__main__":
    unittest.main()
