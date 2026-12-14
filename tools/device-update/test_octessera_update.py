#!/usr/bin/env python3
import fcntl
import hashlib
import os
import shutil
import unittest
import zipfile

from package_device_bundle import IMAGE_TREES, device_asset_names
from updater_test_fixture import ORANGE, RASPBERRY, RELEASED_UPDATER, REPOSITORY, UpdaterFixture


class UpdaterTests(UpdaterFixture):
    def test_check_picks_the_newest_release_for_this_board(self):
        self.publish("1.0.5")
        self.publish("1.1.0")
        self.publish("1.2.0", prerelease=True)
        self.write_staged(ORANGE)
        self.publish("1.3.0", profile=ORANGE)
        self.publish("2.0.0", draft=True)
        result = self.invoke("check")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.decode().strip(), "v1.1.0 available (installed v1.0.0)")
        (self.work / "board-profile.env").write_text(f"OCTESSERA_BOARD_PROFILE_ID={ORANGE}\n", encoding="utf-8")
        self.assertEqual(self.invoke("check").stdout.decode().strip(), "v1.3.0 available (installed v1.0.0)")

    def test_check_and_apply_agree_when_no_release_fits_this_board(self):
        self.write_staged(ORANGE)
        self.publish("1.1.0", profile=ORANGE)
        for action in ("check", "apply"):
            result = self.invoke(action)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout.decode().strip(), "No release for this board yet (installed v1.0.0)")
        self.assertEqual(self.calls(), [])

    def test_apply_stages_the_verified_release_and_starts_the_switch(self):
        self.publish("1.1.0")
        result = self.invoke("apply")
        self.assertEqual(result.returncode, 0, result.stderr)
        release = self.root / "releases/1.1.0"
        self.assertEqual(sorted(path.name for path in release.iterdir()), ["LICENSE", "NOTICE", "SHA256SUMS", "octessera-pi", "octessera-runtime.json", "root", "root-retired"])
        self.assertIn("etc/systemd/system/octessera.service", [path.relative_to(release / "root").as_posix() for path in (release / "root").rglob("*")])
        self.assertFalse((release / "root/etc/sudoers.d").exists())
        self.assertTrue(os.access(release / "octessera-pi", os.X_OK))
        self.assertEqual(self.calls(), ["start --no-block octessera-update-switch@1.1.0.service"])
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertEqual(self.invoke("apply").returncode, 0)

    def test_checksum_mismatch_aborts_without_changes(self):
        _, sums = self.publish("1.1.0")
        sums.write_text(f"{'0' * 64}  {device_asset_names(RASPBERRY, '1.1.0')[0]}\n", encoding="ascii")
        result = self.invoke("apply")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"Checksum does not match", result.stderr)
        self.assertFalse((self.root / "releases/1.1.0").exists())
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.link("current"), "1.0.0")

    def test_unexpected_archive_entry_is_rejected(self):
        archive, sums = self.publish("1.1.0")
        with zipfile.ZipFile(archive, "a") as target:
            target.writestr("../evil.sh", b"#!/bin/sh\n")
        sums.write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n", encoding="ascii")
        result = self.invoke("apply")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"unexpected contents", result.stderr)
        self.assertEqual(sorted(path.name for path in (self.root / "releases").iterdir()), ["1.0.0"])
        self.assertFalse((self.work / "evil.sh").exists())

    def test_unsafe_root_entry_is_rejected(self):
        archive, sums = self.publish("1.1.0")
        with zipfile.ZipFile(archive, "a") as target:
            target.writestr("root/etc/../../evil.sh", b"#!/bin/sh\n")
        sums.write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n", encoding="ascii")
        result = self.invoke("apply")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"unexpected contents", result.stderr)
        self.assertEqual(sorted(path.name for path in (self.root / "releases").iterdir()), ["1.0.0"])

    def test_switch_commits_a_healthy_release_and_prunes_old_ones(self):
        self.install_release("0.9.0", b"healthy 0.9.0")
        self.install_release("1.1.0", b"healthy 1.1.0")
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.link("current"), self.link("previous")), ("1.1.0", "1.0.0"))
        self.assertEqual(sorted(path.name for path in (self.root / "releases").iterdir()), ["1.0.0", "1.1.0"])
        self.assertIn("restart --no-block octessera.service", self.calls())

    def test_switch_goes_back_when_the_release_does_not_start(self):
        self.install_release("1.1.0", b"broken 1.1.0")
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"did not start; went back to v1.0.0", result.stderr)
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertFalse((self.root / "previous").is_symlink())
        self.assertEqual(self.calls().count("restart --no-block octessera.service"), 2)

    def test_switch_goes_back_when_the_restart_times_out(self):
        self.install_release("1.1.0", b"hangs 1.1.0")
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"did not start; went back to v1.0.0", result.stderr)
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertFalse((self.root / "previous").is_symlink())
        self.assertEqual(self.calls().count("restart --no-block octessera.service"), 2)

    def test_rollback_needs_a_previous_release_and_uses_the_switch(self):
        result = self.invoke("rollback")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"No previous release", result.stderr)
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        result = self.invoke("rollback")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls()[-1], "start --no-block octessera-update-switch@1.0.0.service")
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual((self.link("current"), self.link("previous")), ("1.0.0", "1.1.0"))

    def test_first_update_snapshots_the_old_store_and_keeps_the_current_one(self):
        (self.store / "system.json").chmod(0o640)
        (self.store / "presets.json").write_text("presets", encoding="utf-8")
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        snapshot = self.root / "releases/1.0.0/store-snapshot"
        self.assertEqual(self.stored(snapshot), self.stored())
        self.assertEqual(self.stored()["system.json"], "system.json 1.0.0 settings")
        self.assertEqual((snapshot / "system.json").stat().st_mode & 0o777, 0o640)
        self.assertFalse((snapshot / "presets.json").exists())

    def test_going_forward_right_after_a_rollback_brings_back_the_newer_settings(self):
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.write_store("1.1.0 settings")
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.assertEqual(self.stored()["system.json"], "system.json 1.1.0 settings")

    def test_going_forward_after_playing_on_the_rollback_keeps_that_work(self):
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.write_store("1.1.0 settings")
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.write_store("weeks on 1.0.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.assertEqual(self.stored()["system.json"], "system.json weeks on 1.0.0")
        self.assertEqual(
            self.stored(self.root / "releases/1.1.0/store-snapshot")["system.json"],
            "system.json 1.1.0 settings",
        )

    def test_going_back_restores_the_older_store_snapshot(self):
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.write_store("1.1.0 settings")
        result = self.invoke("switch", "1.0.0")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.stored()["default.patch.json"], "default.patch.json 1.0.0 settings")
        self.assertEqual(self.stored(self.root / "releases/1.1.0/store-snapshot")["system.json"], "system.json 1.1.0 settings")

    def test_failed_going_back_puts_the_newer_store_back(self):
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.write_store("1.1.0 settings")
        (self.root / "releases/1.0.0/octessera-pi").write_bytes(b"broken 1.0.0")
        result = self.invoke("switch", "1.0.0")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"did not start; went back to v1.1.0", result.stderr)
        self.assertEqual(self.link("current"), "1.1.0")
        self.assertEqual(set(self.stored().values()), {"system.json 1.1.0 settings", "default.patch.json 1.1.0 settings"})

    def test_menu_update_rollback_and_forward_keep_each_versions_settings(self):
        self.publish("1.1.0")
        self.assertEqual(self.invoke("apply").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.write_store("1.1.0 settings")
        self.assertEqual(self.invoke("rollback").returncode, 0)
        self.assertEqual(self.invoke("switch", "1.0.0").returncode, 0)
        self.assertEqual(self.stored()["system.json"], "system.json 1.0.0 settings")
        shutil.rmtree(self.downloads)
        result = self.invoke("apply")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls()[-1], "start --no-block octessera-update-switch@1.1.0.service")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        self.assertEqual(self.stored()["system.json"], "system.json 1.1.0 settings")

    def test_the_runtime_is_stopped_before_its_settings_are_copied(self):
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.assertEqual(self.invoke("switch", "1.1.0").returncode, 0)
        calls = self.calls()
        stop = calls.index("stop octessera.service")
        self.assertLess(stop, calls.index("restart --no-block octessera.service"))

    def test_a_slow_stop_gets_longer_than_other_systemctl_calls(self):
        self.install_release("1.1.0", b"healthy 1.1.0")
        self.env["FAKE_STOP_SLEEP"] = "3"
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.link("current"), "1.1.0")

    def test_failed_update_goes_back_even_when_the_new_version_will_not_stop(self):
        self.install_release("1.1.0", b"stuck 1.1.0")
        before = self.stored()
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"did not start; went back to v1.0.0", result.stderr)
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertFalse((self.root / "previous").is_symlink())
        self.assertEqual(self.stored(), before)
        self.assertEqual(self.calls()[-1], "restart --no-block octessera.service")

    def test_failed_update_undoes_what_the_new_version_wrote(self):
        self.install_release("1.1.0", b"scribbles 1.1.0")
        before = self.stored()
        result = self.invoke("switch", "1.1.0")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.link("current"), "1.0.0")
        self.assertEqual(self.stored(), before)

    def test_concurrent_update_is_refused(self):
        self.publish("1.1.0")
        with (self.root / ".update.lock").open("a") as handle:
            fcntl.flock(handle.fileno(), fcntl.LOCK_EX)
            result = self.invoke("apply")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"Another update is running", result.stderr)

    def test_development_drop_in_blocks_apply_and_rollback(self):
        self.publish("1.1.0")
        (self.work / "90-octessera-dev.conf").write_text("[Service]\n", encoding="utf-8")
        for action in ("apply", "rollback"):
            result = self.invoke(action)
            self.assertEqual(result.returncode, 1)
            self.assertIn(b"development build is running", result.stderr)
        self.assertEqual(self.calls(), [])

    def test_serve_answers_one_socket_request(self):
        self.publish("1.1.0")
        self.assertEqual(self.invoke("serve", stdin=b"check\n").stdout, b"ok\nv1.1.0 available (installed v1.0.0)")
        self.assertEqual(self.invoke("serve", stdin=b"switch 1.1.0\n").stdout, b"error\nInvalid update request")

    def test_packager_leaves_out_untracked_image_staging(self):
        staged = self.work / "repo" / IMAGE_TREES[RASPBERRY] / "usr/local/bin/octessera-pi"
        staged.parent.mkdir(parents=True)
        staged.write_text("staged runtime", encoding="utf-8")
        archive, _ = self.publish("1.1.0")
        with zipfile.ZipFile(archive) as bundle:
            names = bundle.namelist()
        self.assertIn("root/etc/systemd/system/octessera.service", names)
        self.assertNotIn("root/usr/local/bin/octessera-pi", names)

    def test_released_updater_installs_what_the_current_packager_builds_from_this_tree(self):
        for profile, version in ((RASPBERRY, "1.1.0"), (ORANGE, "1.2.0")):
            with self.subTest(profile=profile):
                (self.work / "board-profile.env").write_text(f"OCTESSERA_BOARD_PROFILE_ID={profile}\n", encoding="utf-8")
                archive, _ = self.publish(version, profile, repository=REPOSITORY)
                for command in (("apply",), ("switch", version)):
                    result = self.invoke(*command, updater=RELEASED_UPDATER)
                    self.assertEqual(result.returncode, 0, result.stderr)
                with zipfile.ZipFile(archive) as bundle:
                    installed = {name.removeprefix("root/") for name in bundle.namelist() if name.startswith("root/")}
                self.assertLessEqual(installed, {path.relative_to(self.system).as_posix() for path in self.system.rglob("*") if path.is_file()})
                self.assertEqual(self.link("current"), version)


if __name__ == "__main__":
    unittest.main()
