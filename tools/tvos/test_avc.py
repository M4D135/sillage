import unittest

import avc


class ControleAVC(unittest.TestCase):
    def setUp(self):
        self.rows = avc.load("tvos-avc-17.jsonl")
        self.long_trial = next(r for r in self.rows if r["media"] == avc.LONG)

    def test_complet(self):
        groups = avc.series(self.rows)
        self.assertEqual(len(groups), len(avc.PLAN))
        self.assertEqual(len(avc.host(avc.load("avc-mac-17.jsonl"))), 4)

    def test_un_retard_suffit(self):
        groups = avc.series(self.rows)
        self.assertTrue(avc.on_time_1080(groups))
        groups[avc.LONG, "priorite-visible", "paced"][1]["late_frames"] = 1
        self.assertFalse(avc.on_time_1080(groups))

    def test_pts_reinitialises(self):
        self.long_trial["pts_crc32"] = "8e483309"
        with self.assertRaisesRegex(ValueError, "PTS"):
            avc.series(self.rows)

    def test_horloge_decalee(self):
        self.long_trial["checkpoints"][7]["wall_s"] += 1
        with self.assertRaisesRegex(ValueError, "horloge"):
            avc.series(self.rows)

    def test_mesure_defavorable_supprimee(self):
        filtered = [r for r in self.rows if r["build"] != "long1"]
        with self.assertRaisesRegex(ValueError, "manquantes"):
            avc.series(filtered)

    def test_retard_non_signale(self):
        self.long_trial["late_frames"] += 1
        with self.assertRaisesRegex(ValueError, "Bilan"):
            avc.series(self.rows)

    def test_priorite_refusee(self):
        r = next(r for r in self.rows if r["build"] == "long4" and r["mode"] == "paced")
        r["interactive_qos"] = False
        with self.assertRaisesRegex(ValueError, "Priorité"):
            avc.series(self.rows)

    def test_ordre_mac(self):
        rows = avc.load("avc-mac-17.jsonl")
        rows[0], rows[1] = rows[1], rows[0]
        with self.assertRaisesRegex(ValueError, "Contrôle Mac"):
            avc.host(rows)
