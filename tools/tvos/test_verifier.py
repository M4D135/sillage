import copy
import unittest

import verifier as v


class Controle(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.series = v.read(v.ROOT / "tvos-chambre-16.jsonl")

    def test_complet(self):
        self.assertEqual(v.validate(self.series), sum(map(len, self.series.values())))

    def test_pas_de_doublon(self):
        d = copy.deepcopy(self.series)
        series = next(iter(d.values()))
        series.extend(series)
        with self.assertRaises(ValueError):
            v.validate(d)

    def test_pas_de_media_manquant(self):
        with self.assertRaises(ValueError):
            v.validate({k: r for k, r in self.series.items() if "2160" not in k[0]})

    def test_fidelite(self):
        row = self.series["265-720.mp4", "mach", "verify"][0]
        for field, value in (("frames", 199), ("rgb_crc32", "00000000"), ("pts_crc32", "ffffffff"),
                             ("sha256", ""), ("size", [1280, 719]), ("audio", None)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                v.check({**row, field: value})

    def test_delai_et_cpu(self):
        row = self.series["264-720.mp4", "mach", "paced"][0]
        for fields in ({"cpu_10_185_s": -1}, {"cpu_10_185_s": row["cpu_s"] + 1},
                       {"late_frames": 0, "max_late_us": 40000}, {"rss_bytes": float("nan")}):
            with self.subTest(fields=fields), self.assertRaises(ValueError):
                v.check({**row, **fields})

    def test_cadence(self):
        row = {"frames": 200, "late_frames": 0, "fps_10_185": 25}
        self.assertTrue(v.realtime(row))
        self.assertFalse(v.realtime({**row, "late_frames": 1}))
        self.assertFalse(v.realtime({**row, "fps_10_185": 24.7}))
        self.assertFalse(v.realtime({**row, "frames": 199}))

    def test_témoin_incomplet(self):
        row = self.series["265-1080.mp4", "libVLC", "paced"][0]
        self.assertTrue(row["incomplete"])
        self.assertFalse(v.complete(row))
        with self.assertRaises(ValueError):
            v.check({**row, "cpu_10_185_s": 0.1})

    def test_compteurs(self):
        row = {"frames": 200, "unlocked": 200, "lost_pictures": 0}
        self.assertTrue(v.complete(row))
        for fields in ({"frames": 201}, {"frames": 199}, {"lost_pictures": 1}, {"unlocked": 201}):
            self.assertFalse(v.complete({**row, **fields}))
