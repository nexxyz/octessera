#!/usr/bin/env python3
import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from package_device_bundle import IMAGE_ONLY, SHARED_FROM_ORANGE  # noqa: E402

IMAGE_INSTALL = HERE.parents[1] / "tools/pi-image/stage4-octessera/02-setup-service/00-run.sh"


class RaspberryBundle(unittest.TestCase):
    def test_an_update_brings_the_shared_files_a_flashed_raspberry_gets(self):
        """The Raspberry image installs these Orange-tree files; its update bundle must carry the same
        ones, apart from the files the bundle never ships (no Octessera name, or image-only)."""
        installed = set(re.findall(r'"\$SHARED_FILES/([^"]+)"', IMAGE_INSTALL.read_text(encoding="utf-8")))
        shipped = {path for path in installed if "octessera" in path and not path.startswith(IMAGE_ONLY)}
        self.assertTrue(shipped)
        self.assertEqual(sorted(SHARED_FROM_ORANGE), sorted(shipped))


if __name__ == "__main__":
    unittest.main()
