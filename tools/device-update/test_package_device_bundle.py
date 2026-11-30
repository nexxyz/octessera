#!/usr/bin/env python3
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from package_device_bundle import IMAGE_ONLY, IMAGE_TREES, PROFILES, RETIRED_LIST, SHARED_FROM_ORANGE, STAGED_FILES, package_bundle, root_files  # noqa: E402

RASPBERRY = "raspberry-pi-zero-2w"
ORANGE = "orange-pi-zero-2w"
IMAGE_INSTALL = HERE.parents[1] / "tools/pi-image/stage4-octessera/02-setup-service/00-run.sh"


class RaspberryBundle(unittest.TestCase):
    def test_an_update_brings_the_shared_files_a_flashed_raspberry_gets(self):
        """The Raspberry image installs these Orange-tree files; its update bundle must carry the same
        ones, apart from the files the bundle never ships (no Octessera name, or image-only)."""
        installed = set(re.findall(r'"\$SHARED_FILES/([^"]+)"', IMAGE_INSTALL.read_text(encoding="utf-8")))
        shipped = {path for path in installed if "octessera" in path and not path.startswith(IMAGE_ONLY)}
        self.assertTrue(shipped)
        self.assertEqual(sorted(SHARED_FROM_ORANGE), sorted(shipped))


class DeviceBundle(unittest.TestCase):
    def setUp(self):
        self.work = Path(tempfile.mkdtemp(prefix="octessera-bundle-test-"))

    def tearDown(self):
        shutil.rmtree(self.work, ignore_errors=True)

    def test_no_bundle_still_ships_a_retired_file(self):
        """An update removes the retired files, so neither board may still own one."""
        for profile in PROFILES:
            owned = {name for name, _, _ in root_files(HERE.parents[1], profile)}
            retired = (HERE.parents[1] / RETIRED_LIST).read_text(encoding="utf-8").split()
            self.assertTrue(retired)
            self.assertFalse(owned & {f"root/{relative}" for relative in retired}, profile)


    def test_packager_rejects_a_retired_path_that_leaves_the_root(self):
        repo = self.work / "repo"
        for relative in ("LICENSE", "NOTICE", f"{IMAGE_TREES[ORANGE]}/etc/hostname", *STAGED_FILES[ORANGE].values()):
            (repo / relative).parent.mkdir(parents=True, exist_ok=True)
            (repo / relative).write_text("fixture", encoding="utf-8")
        (repo / RETIRED_LIST).write_text("etc/../../evil", encoding="utf-8")
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        subprocess.run(["git", "-C", str(repo), "add", "-A"], check=True)
        runtime = self.work / "runtime"
        runtime.mkdir()
        for name in ("octessera-pi", "octessera-runtime.json", "SHA256SUMS"):
            (runtime / name).write_bytes(b"fixture")
        with self.assertRaisesRegex(ValueError, "plain relative path"):
            package_bundle(runtime, self.work / "out", repo, ORANGE, "v1.1.0", "1.1.0")

    def test_packager_carries_only_octessera_files_from_each_image_tree(self):
        runtime = self.work / "runtime"
        runtime.mkdir()
        for name in ("octessera-pi", "octessera-runtime.json", "SHA256SUMS"):
            (runtime / name).write_bytes(b"fixture")
        modes = {}
        for profile in (RASPBERRY, ORANGE):
            with zipfile.ZipFile(package_bundle(runtime, self.work / profile, HERE.parents[1], profile, "v1.1.0", "1.1.0")) as archive:
                modes[profile] = {info.filename[5:]: (info.external_attr >> 16) & 0o777 for info in archive.infolist() if info.filename.startswith("root/")}
        for profile in (RASPBERRY, ORANGE):
            self.assertEqual(modes[profile]["etc/systemd/system/octessera.service"], 0o644)
            self.assertEqual(modes[profile]["usr/lib/systemd/system-shutdown/octessera-oled-off"], 0o755)
            self.assertEqual(modes[profile]["usr/local/sbin/octessera-show-hold-apply"], 0o755)
            self.assertEqual(modes[profile]["usr/local/lib/octessera/setup_http.py"], 0o644)
            for path in modes[profile]:
                self.assertIn("octessera", path)
                self.assertFalse(path.startswith(("etc/sudoers.d/", "etc/initramfs-tools/", "etc/octessera/", "usr/local/share/octessera/")), path)
        self.assertEqual(modes[RASPBERRY]["etc/systemd/system/octessera.service.d/audio-realtime.conf"], 0o644)
        self.assertEqual(modes[ORANGE]["usr/local/sbin/octessera-orange-oled-handoff.py"], 0o644)
        self.assertEqual(modes[ORANGE]["usr/local/sbin/octessera-orange-storage"], 0o755)
        self.assertNotIn("usr/local/lib/octessera/setup-image-layer.sh", modes[ORANGE])
        self.assertEqual(modes[RASPBERRY]["usr/local/sbin/octessera-sd-card"], 0o755)
        self.assertEqual(modes[ORANGE]["usr/local/sbin/octessera-update"], 0o755)
        self.assertEqual(modes[ORANGE]["usr/local/lib/octessera/device_config.py"], 0o644)

    def test_packager_rejects_an_incomplete_runtime_bundle(self):
        runtime = self.work / "incomplete"
        runtime.mkdir()
        (runtime / "octessera-pi").write_bytes(b"runtime")
        with self.assertRaises(ValueError):
            package_bundle(runtime, self.work / "out", self.work / "repo", RASPBERRY, "v1.1.0", "1.1.0")


if __name__ == "__main__":
    unittest.main()
