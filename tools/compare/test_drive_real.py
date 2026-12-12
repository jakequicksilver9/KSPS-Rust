"""Offline tests of drive_real's screen readers on saved grabs of the real game.

    python -m unittest test_drive_real      # in tools/compare (Windows or WSL)

The grabs are game imagery, so they are not tracked: they are read from
captures/ (dataroot). Without them the tests skip; KSPS_REQUIRE_DATA=1 makes
a skip a failure.
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dataroot    # noqa: E402
import drive_real  # noqa: E402
import wincap      # noqa: E402

# Pause menu grabs: path under captures/ -> highlighted row. The CONTINUE
# grabs span the highlight's pulse, median colour (195,162,0) in 52_pause to
# (241,239,91) in viewscan1; the old fixed band (r > 190, 120 < g < 200,
# b < 90) read None on the bright ones.
PAUSE = {
    "compare/live/l0-unlock/52_pause.png": 0,
    "compare/live/l0-unlock/53_d1.png": 1,
    "compare/live/l0-unlock/53_d2.png": 2,
    "compare/live/l0-unlock/53_d3.png": 3,
    "compare/live/l0-unlock/53_d4.png": 4,
    "compare/mirror/now.png": 0,
    "compare/mirror/viewscan1.png": 0,
    "compare/rename-check/real/00000.png": 0,
    "compare/rename-check/real/00001.png": 0,
    "live/camera/sebastian/shots/precheck.png": 0,
}
BRIGHT = ["compare/mirror/viewscan1.png", "compare/rename-check/real/00001.png"]

BOAT = {
    "compare/live/l0-unlock/04_g.png": "career",
    "compare/live/l0-unlock/18_career.png": "career",
    "compare/live/l0-unlock/33_b.png": "career",
    "compare/live/l0-unlock/09_fs.png": "freesurf",
    "compare/live/l0-unlock/17_boat.png": "freesurf",
    "compare/live/l0-unlock/22_out.png": "freesurf",
}

# Not a pause menu and not a boat menu: demo, loading, surfer select, beach
# maps, rides (Sebastian's yellow sand included), and the two frames an earlier
# cut of pause_row_rgb took for a pause menu.
OTHER = [
    "compare/live/l0-unlock/00_now.png",
    "compare/live/l0-unlock/01_ret.png",
    "compare/live/l0-unlock/15_boat.png",
    "compare/live/l0-unlock/10_map.png",
    "compare/live/l0-unlock/54_bs.png",
    "compare/live/l0-unlock/50_wavehouse.png",
    "compare/live/l0-unlock/80_sebastian.png",
    "compare/gfx-sebastian/real/00006.png",
    "compare/gfx-sebastian/real/00008.png",
    "compare/real_sebastian_probe_turn_snaps/0046221_t006_Left_d-1_0pre.png",
    "compare/live/l0-unlock/35_b.png",      # SAVE / LOAD: a yellow row over white rows
    "compare/live/l0-unlock/36_slot.png",
    "compare/bells-attract/ours/00141.png", # the viewer, text overlay in the rows
]


def load(rel):
    """(rgb, w, h) of a grab under captures/, or a skip when it is not there."""
    path = os.path.join(dataroot.captures(), *rel.split("/"))
    if not os.path.exists(path):
        why = "grab not present: " + path
        dataroot.skip(why)                  # raises under KSPS_REQUIRE_DATA=1
        raise unittest.SkipTest(why)
    return wincap.read_png(path)


def is_highlight(r, g, b):
    return r > 140 and g > 110 and b < min(r, g) - 60


def recolour(rgb, w, row, fn):
    """The frame with the highlight pixels of pause row `row` mapped through fn."""
    out = bytearray(rgb)
    yc = drive_real.PAUSE_ROW_Y[row]
    for y in range(yc - 12, yc + 13):
        for x in range(150, 490):
            o = (y * w + x) * 3
            if is_highlight(*out[o:o + 3]):
                out[o:o + 3] = bytes(fn(*out[o:o + 3]))
    return bytes(out)


class PauseRowTest(unittest.TestCase):
    def test_reads_the_highlighted_row(self):
        for rel, row in PAUSE.items():
            self.assertEqual(drive_real.pause_row_rgb(*load(rel)), row, rel)

    def test_bright_grabs_are_bright(self):
        """The fixtures do hold the phase the old band missed (g > 200)."""
        for rel in BRIGHT:
            rgb, w, h = load(rel)
            yc = drive_real.PAUSE_ROW_Y[0]
            gs = sorted(rgb[(yc * w + x) * 3 + 1] for x in range(200, 440)
                        if is_highlight(*rgb[(yc * w + x) * 3:(yc * w + x) * 3 + 3]))
            self.assertGreater(gs[len(gs) // 2], 200, rel)

    def test_any_pulse_brightness(self):
        """Each row's highlight recoloured from dim amber up to the brightest
        yellow that is not white: still that row."""
        for rel in ["compare/live/l0-unlock/52_pause.png", "compare/live/l0-unlock/53_d1.png",
                    "compare/live/l0-unlock/53_d4.png"]:
            rgb, w, h = load(rel)
            row = PAUSE[rel]
            for k in (0.78, 1.0):
                scaled = recolour(rgb, w, row, lambda r, g, b: (int(r * k), int(g * k), int(b * k)))
                self.assertEqual(drive_real.pause_row_rgb(scaled, w, h), row, (rel, k))
            for peak in ((230, 215, 60), (249, 247, 94), (255, 255, 130), (255, 255, 165)):
                def to_peak(r, g, b):
                    t = min(1.0, max(r, g) / 200.0)   # keep the glyph edges darker
                    return tuple(int(c * t) for c in peak)
                lit = recolour(rgb, w, row, to_peak)
                self.assertEqual(drive_real.pause_row_rgb(lit, w, h), row, (rel, peak))

    def test_other_screens_read_none(self):
        for rel in OTHER + list(BOAT):
            self.assertIsNone(drive_real.pause_row_rgb(*load(rel)), rel)

    def test_small_or_missing_frame(self):
        self.assertIsNone(drive_real.pause_row_rgb(None, 640, 480))
        self.assertIsNone(drive_real.pause_row_rgb(bytes(320 * 240 * 3), 320, 240))


class PauseRowSteadyTest(unittest.TestCase):
    def steady(self, seq, **kw):
        it = iter(seq)
        return drive_real.pause_row_steady(lambda: next(it), sleep=lambda s: None, **kw)

    def test_two_agreeing_reads(self):
        self.assertEqual(self.steady([4, 4]), 4)

    def test_a_miss_is_read_again(self):
        self.assertEqual(self.steady([None, 1, None, 1, 1]), 1)

    def test_a_change_between_reads_is_not_believed(self):
        self.assertEqual(self.steady([0, 1, 1]), 1)

    def test_never_steady(self):
        self.assertIsNone(self.steady([None] * 10))
        self.assertIsNone(self.steady([0, 1, 0, 1], tries=4))


class BoatMenuTest(unittest.TestCase):
    def test_reads_career_and_freesurf(self):
        for rel, name in BOAT.items():
            self.assertEqual(drive_real.boat_menu_rgb(*load(rel)), name, rel)

    def test_other_screens_read_none(self):
        for rel in OTHER + list(PAUSE):
            self.assertIsNone(drive_real.boat_menu_rgb(*load(rel)), rel)


# Beach maps: the boat's, and the pause menu's BEACH SELECT map from BELLS NIGHT.
# Both pass the ocean test as saved; the ring fallback is reached only by the
# land-sided tests below.
MAPS = [
    "compare/live/l0-unlock/54_bs.png",
    "live/pausecheck/after_bs.png",
]


class ScreenTest(unittest.TestCase):
    def test_beach_maps(self):
        for rel in MAPS:
            self.assertEqual(drive_real.screen_rgb(*load(rel)), "beach", rel)

    def test_boat_menus_are_not_maps(self):
        for rel in BOAT:
            self.assertEqual(drive_real.screen_rgb(*load(rel)), "menu", rel)

    def test_pause_menus_and_rides_are_not_maps(self):
        for rel in list(PAUSE) + OTHER:
            if rel in MAPS:
                continue
            self.assertNotEqual(drive_real.screen_rgb(*load(rel)), "beach", rel)

    def land_sided(self, keep_ring):
        """after_bs.png with the strip the ocean test reads (x 560..620, y 40..360)
        painted land-coloured; the ring's green pixels are kept or painted too."""
        rgb, w, h = load("live/pausecheck/after_bs.png")
        out = bytearray(rgb)
        land = bytes((107, 101, 61))        # Australia in this grab, at (540, 290)
        for y in range(0, 400):
            for x in range(0, 640):
                o = (y * w + x) * 3
                r, g, b = out[o:o + 3]
                ring = g > 180 and r < 120 and b < 120
                strip = 560 <= x < 620 and 40 <= y < 360
                if (ring and not keep_ring) or (strip and not ring):
                    out[o:o + 3] = land
        return bytes(out), w, h

    def test_land_sided_map_is_read_by_its_ring(self):
        """The ring fallback: with land where the ocean test looks, the ring alone
        says 'beach' (the grab as saved passes the ocean test and never gets there)."""
        rgb, w, h = self.land_sided(keep_ring=True)
        self.assertEqual(drive_real.ring_spot_rgb(rgb, w, h), 5)     # BELLS / BELLS NIGHT
        self.assertEqual(drive_real.screen_rgb(rgb, w, h), "beach")
        self.assertEqual(drive_real.screen(FakeDisplay(rgb, w, h)), "beach")

    def test_land_sided_map_without_a_ring_is_a_menu(self):
        rgb, w, h = self.land_sided(keep_ring=False)
        self.assertIsNone(drive_real.ring_spot_rgb(rgb, w, h))
        self.assertEqual(drive_real.screen_rgb(rgb, w, h), "menu")
        self.assertEqual(drive_real.screen(FakeDisplay(rgb, w, h)), "menu")


class FakeDisplay:
    """Stands in for drive_real.Display: one fixed frame."""
    def __init__(self, rgb, w, h):
        self.frame = (rgb, w, h)

    def find(self, name):
        return name

    def grab_rgb(self, win):
        return self.frame


class SurferKeysTest(unittest.TestCase):
    def test_moves_are_accepted(self):
        self.assertEqual(drive_real.surfer_keys("Right  Left right"), ["Right", "Left", "right"])
        self.assertEqual(drive_real.surfer_keys(""), [])

    def test_confirm_and_other_keys_are_refused(self):
        for bad in ("j", "J", "Right J", "Return", "Left space", "Escape", "g", "Up"):
            with self.assertRaises(ValueError, msg=bad):
                drive_real.surfer_keys(bad)


if __name__ == "__main__":
    unittest.main()
