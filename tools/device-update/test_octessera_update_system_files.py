#!/usr/bin/env python3
import os
import unittest

from updater_test_fixture import IMAGE_TREES, RASPBERRY, STAGED_SYSTEM_FILES, UpdaterFixture


class SystemFileTests(UpdaterFixture):
    def test_update_installs_the_system_files_and_keeps_the_replaced_ones(self):
        self.write_image_file(IMAGE_TREES[RASPBERRY], "usr/local/sbin/octessera-show-hold-apply", "script 1.1.0")
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.system_files(), {
            **STAGED_SYSTEM_FILES,
            "etc/systemd/system/octessera.service": ("unit 1.1.0", 0o644),
            "usr/local/sbin/octessera-show-hold-apply": ("script 1.1.0", 0o755),
        })
        old = self.root / "releases/1.0.0"
        self.assertEqual((old / "root-replaced/etc/systemd/system/octessera.service").read_text(encoding="utf-8"), "unit 1.0.0")
        self.assertEqual((old / "root-added").read_text(encoding="utf-8").split(), sorted({*STAGED_SYSTEM_FILES, "usr/local/sbin/octessera-show-hold-apply"}))
        calls = self.calls()
        self.assertLess(calls.index("daemon-reload"), calls.index("restart --no-block octessera.service"))

    def test_failed_update_puts_the_old_system_files_back(self):
        self.write_image_file(IMAGE_TREES[RASPBERRY], "usr/local/sbin/octessera-show-hold-apply", "script 1.1.0")
        self.publish("1.1.0", binary=b"broken 1.1.0")
        self.expect_the_next_release_not_to_start()
        self.assertEqual(self.invoke("apply").returncode, 0)
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.system_files(), {"etc/systemd/system/octessera.service": ("unit 1.0.0", 0o644)})
        self.assertFalse((self.root / "releases/1.0.0/root-added").exists())
        self.assertEqual(self.calls().count("daemon-reload"), 2)

    def test_unreadable_new_system_file_list_goes_back_to_the_old_release(self):
        self.write_image_file(IMAGE_TREES[RASPBERRY], "usr/local/sbin/octessera-show-hold-apply", "script 1.1.0")
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        (self.root / "releases/1.1.0/root-retired").write_bytes(b"\xff\xfe")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 1)
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertEqual(self.system_files(), {"etc/systemd/system/octessera.service": ("unit 1.0.0", 0o644)})

    def test_unreadable_old_system_file_list_still_restores_the_old_links(self):
        self.write_image_file(IMAGE_TREES[RASPBERRY], "usr/local/sbin/octessera-show-hold-apply", "script 1.1.0")
        self.publish("1.1.0", binary=b"broken 1.1.0")
        self.expect_the_next_release_not_to_start()
        self.assertEqual(self.invoke("apply").returncode, 0)
        (self.root / "releases/1.0.0/root-added").write_bytes(bytes([255, 254]))
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 1)
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertIn("restart --no-block octessera.service", self.calls()[-1])

    def test_rollback_puts_the_old_system_files_back_and_forward_installs_them_again(self):
        self.write_image_file(IMAGE_TREES[RASPBERRY], "usr/local/sbin/octessera-show-hold-apply", "script 1.1.0")
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        installed = self.system_files()
        self.assertEqual(self.invoke("rollback").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual(self.system_files(), {"etc/systemd/system/octessera.service": ("unit 1.0.0", 0o644)})
        self.assertFalse((self.root / "releases/1.0.0/root-replaced").exists())
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.assertEqual(self.system_files(), installed)

    def test_failed_rollback_reinstalls_the_newer_system_files(self):
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        (self.root / "releases/1.0.0/octessera-pi").write_bytes(b"broken 1.0.0")
        self.expect_the_next_release_not_to_start()
        result = self.invoke("switch", "1.0.0")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.system_files(), {**STAGED_SYSTEM_FILES, "etc/systemd/system/octessera.service": ("unit 1.1.0", 0o644)})
        self.assertEqual((self.root / "releases/1.0.0/root-replaced/etc/systemd/system/octessera.service").read_text(encoding="utf-8"), "unit 1.0.0")

    def test_rollback_after_a_cut_update_and_apply_again_install_each_versions_system_files(self):
        older = self.root / "releases/1.0.0/root/etc/systemd/system/octessera.service"
        older.parent.mkdir(parents=True)
        older.write_text("unit 1.0.0", encoding="utf-8")
        (self.root / "releases/1.0.0/root-retired").touch()
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        os.symlink(self.root / "releases/1.0.0", self.root / "previous")
        (self.root / "current").unlink()
        os.symlink(self.root / "releases/1.1.0", self.root / "current")
        self.assertEqual(self.invoke("rollback").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual(self.system_files(), {"etc/systemd/system/octessera.service": ("unit 1.0.0", 0o644)})
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.assertEqual(self.system_files(), {**STAGED_SYSTEM_FILES, "etc/systemd/system/octessera.service": ("unit 1.1.0", 0o644)})
        self.assertFalse((self.root / "releases/1.1.0/root-added").exists())
        self.assertFalse((self.root / "releases/1.1.0/root-replaced").exists())
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual(self.system_files(), {"etc/systemd/system/octessera.service": ("unit 1.0.0", 0o644)})

    def retire_suspend_files(self):
        for relative in ("etc/systemd/system/octessera-orange-oled-suspend.service", "usr/local/sbin/octessera-orange-oled-suspend"):
            (self.system / relative).parent.mkdir(parents=True, exist_ok=True)
            (self.system / relative).write_text("retired", encoding="utf-8")
        self.enable_unit("sleep.target.requires", "octessera-orange-oled-suspend.service")
        (self.system / "etc/hostname").write_text("board", encoding="utf-8")
        return self.system_files(), self.unit_links()

    def test_update_removes_the_retired_files_and_rollback_puts_them_back(self):
        flashed = self.retire_suspend_files()
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        updated = {**STAGED_SYSTEM_FILES, "etc/systemd/system/octessera.service": ("unit 1.1.0", 0o644), "etc/hostname": ("board", 0o644)}
        self.assertEqual((self.system_files(), self.unit_links()), (updated, {}))
        self.assertEqual(self.invoke("rollback").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual((self.system_files(), self.unit_links()), flashed)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.assertEqual((self.system_files(), self.unit_links()), (updated, {}))

    def test_failed_update_puts_the_retired_files_back(self):
        flashed = self.retire_suspend_files()
        self.publish("1.1.0", binary=b"broken 1.1.0")
        self.expect_the_next_release_not_to_start()
        self.assertEqual(self.invoke("apply").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 1)
        self.assertEqual((self.system_files(), self.unit_links()), flashed)


if __name__ == "__main__":
    unittest.main()
