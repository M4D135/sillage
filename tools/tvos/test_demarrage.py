import json
import unittest

from demarrage import LONG, ROOT, validate


class ControleDemarrage(unittest.TestCase):
    def setUp(self):
        lines = (ROOT / "tvos-demarrage-18.jsonl").read_text().splitlines()
        self.rows = list(map(json.loads, lines))

    def test_serie_et_ecarts_conserves(self):
        groups = validate(self.rows)
        self.assertEqual(len(self.rows), 45)
        self.assertTrue(any(row["late_frames"] for row in
                            groups["rapide", "264-1080.mp4", "paced"]))

    def test_passage_manquant_ou_duplique(self):
        for rows in (self.rows[:-1], self.rows + self.rows[:1]):
            with self.assertRaises(ValueError):
                validate(rows)

    def test_demarrage_incompatible(self):
        self.rows[0]["first_us"] = self.rows[0]["wall_s"] * 1e6
        with self.assertRaises(ValueError):
            validate(self.rows)

    def test_perte_de_priorite(self):
        self.rows[0]["interactive_qos"] = False
        with self.assertRaises(ValueError):
            validate(self.rows)

    def test_checkpoint_continu_manquant(self):
        next(row for row in self.rows if row["media"] == LONG)["checkpoints"].pop()
        with self.assertRaises(ValueError):
            validate(self.rows)

    def test_pixels_uhd(self):
        row = next(row for row in self.rows
                   if row["mode"] == "verify" and row["media"] == "265-2160.mp4")
        row["rgb_crc32"] = "00000000"
        with self.assertRaises(ValueError):
            validate(self.rows)
