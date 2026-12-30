import unittest

from analyser import decode, group, stats


class Timing(unittest.TestCase):
    def test_duplicates_do_not_replace_missing_or_change_deadlines(self):
        r = stats([[0, 0, 0], [1, 80_000, 40_000], [1, 150_000, 40_000], [3, 160_000, 120_001]])
        self.assertEqual((r["unique"], r["repeats"], r["late"], r["max_us"]), (3, 1, 1, 40_000))
        self.assertEqual(r["missing"][0], 2)
        self.assertEqual(r["fixed_late"], 2)

    def test_early_first_picture_and_clock_correction(self):
        r = stats([[0, 0, 900_000], [1, 85_000, 85_000], [2, 92_000, 90_000]])
        self.assertEqual((r["max_us"], r["fixed_max_us"], r["late"]), (2000, 45000, 0))

    def test_fixed_grid_uses_frame_number_and_includes_early_frames(self):
        events = [[5, 0, 0], [7, 30_000, 30_000], [7, 500_000, 30_000], [18, 535_000, 535_000]]
        r = stats(events)
        for sample in [r, group([dict(r, events=events)])]:
            self.assertEqual(sample["fixed_abs_median_us"], 15_000)
            self.assertEqual(sample["fixed_abs_p95_us"], 50_000)
            self.assertEqual(sample["fixed_abs_max_us"], 50_000)
            self.assertEqual(sample["fixed_max_us"], 15_000)
            self.assertEqual((sample["fixed_late"], sample["fixed_early"]), (0, 1))

    def test_pairing_vlc_and_rust(self):
        base = dict(media="264-1080.mp4", mode="video")
        a = decode(dict(base, player="Rust"), ["@s 0 0 65", "@s 40000 40000 80000", "fin 2 2 2"], {})
        b = decode(dict(base, player="VLC"), ["@i 999 a I420 1920 1080", "@m 1064",
                   "@i 40999 b I420 1920 1080", "@m 80999", "fin 2 2 4"], {"a": [0], "b": [1]})
        self.assertEqual(a["events"], b["events"])
        self.assertEqual(group([a, b])["late"], 2)

    def test_no_invented_image_or_date(self):
        for lines in [["@m 9"], ["@i 7 a I420 1920 1080", "@m 8"],
                      ["@i 7 b I420 1920 1080", "@v 9 10 11"],
                      ["@i 7 b I420 1920 1080", "@i 8 b I420 1920 1080"]]:
            with self.assertRaises(ValueError):
                decode(dict(media="265-1080.mp4", mode="son", player="VLC"), lines, {"b": [1]})

    def test_lost_and_reordered(self):
        with self.assertRaises(ValueError):
            stats([[0, 0, 0], [1, -1, 40000]])
        self.assertEqual(stats([[1, 0, 0], [0, 1, 2]])["backwards"], 1)


if __name__ == "__main__":
    unittest.main()
