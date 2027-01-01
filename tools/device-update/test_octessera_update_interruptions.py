#!/usr/bin/env python3
import errno
import http.client
import importlib.machinery
import importlib.util
import io
import os
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest import mock

UPDATER = Path(__file__).resolve().parent / "octessera-update"
URL = "https://example.invalid/v1.1.0/octessera.zip"


def load_updater():
    loader = importlib.machinery.SourceFileLoader("octessera_update", str(UPDATER))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


def response(read):
    handle = mock.MagicMock()
    handle.__enter__.return_value = handle
    handle.read.side_effect = read
    return handle


class InterruptionTests(unittest.TestCase):
    def setUp(self):
        self.updater = load_updater()
        self.root = Path(tempfile.mkdtemp(prefix="octessera-update-interruptions-"))
        for version in ("0.9.0", "1.0.0", "1.1.0"):
            (self.root / "releases" / version).mkdir(parents=True)
        mock.patch.object(self.updater, "ROOT", self.root).start()
        self.addCleanup(mock.patch.stopall)

    def tearDown(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def link(self, name):
        return Path(os.readlink(self.root / name)).name

    def test_a_stop_gets_longer_than_other_systemctl_calls(self):
        with mock.patch.object(self.updater.subprocess, "run") as run:
            self.updater.systemctl("stop", self.updater.SERVICE)
            self.updater.systemctl("restart", "--no-block", self.updater.SERVICE)
        stop, restart = (call.kwargs["timeout"] for call in run.call_args_list)
        self.assertGreater(stop, restart)

    def test_download_errors_become_plain_messages(self):
        for error in (http.client.IncompleteRead(b"part"), TimeoutError("timed out"), ConnectionResetError()):
            with self.subTest(error=type(error).__name__):
                with mock.patch.object(self.updater.urllib.request, "urlopen", return_value=response(error)):
                    with self.assertRaisesRegex(self.updater.UpdateError, r"^Download failed: octessera\.zip$"):
                        self.updater.download(URL, io.BytesIO(), 1024)

    def test_the_release_list_download_names_itself_not_the_url(self):
        with mock.patch.object(self.updater.urllib.request, "urlopen", return_value=response(TimeoutError("timed out"))):
            with self.assertRaisesRegex(self.updater.UpdateError, r"^Download failed: release list$"):
                self.updater.fetch("https://example.invalid/releases?per_page=30", 1024, "release list")

    def test_a_full_disk_says_there_is_not_enough_space(self):
        full = mock.Mock()
        full.write.side_effect = OSError(errno.ENOSPC, "No space left on device")
        with mock.patch.object(self.updater.urllib.request, "urlopen", return_value=response([b"chunk", b""])):
            with self.assertRaisesRegex(self.updater.UpdateError, r"^Download failed: not enough space on this device$"):
                self.updater.download(URL, full, 1024)

    def test_power_loss_between_the_link_updates_leaves_two_different_releases(self):
        os.symlink(self.root / "releases/1.0.0", self.root / "current")
        os.symlink(self.root / "releases/0.9.0", self.root / "previous")
        replace_link = self.updater.replace_link

        def power_lost(path, target):
            replace_link(path, target)
            raise OSError("power lost")

        with mock.patch.object(self.updater, "replace_link", side_effect=power_lost), self.assertRaises(OSError):
            self.updater.set_links(str(self.root / "releases/1.1.0"), str(self.root / "releases/1.0.0"))
        self.assertEqual((self.link("current"), self.link("previous")), ("1.1.0", "0.9.0"))

    def test_prune_removes_interrupted_downloads(self):
        orphan = self.root / "releases/.tmp-1.2.0"
        orphan.mkdir()
        (orphan / "octessera.zip").write_bytes(b"partial")
        self.updater.prune({"1.0.0", "1.1.0"})
        self.assertEqual(sorted(path.name for path in (self.root / "releases").iterdir()), ["1.0.0", "1.1.0"])


if __name__ == "__main__":
    unittest.main()
