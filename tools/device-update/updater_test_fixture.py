import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
UPDATER = HERE / "octessera-update"
RELEASED_UPDATER = HERE / "fixtures/0.9.1/octessera-update"
sys.path.insert(0, str(HERE))
from package_device_bundle import EXECUTABLE_DIRS, IMAGE_TREES, RETIRED_LIST, STAGED_FILES, device_asset_names, package_bundle  # noqa: E402

REPOSITORY = HERE.parents[1]
RASPBERRY = "raspberry-pi-zero-2w"
ORANGE = "orange-pi-zero-2w"
HANG_GUARD_SECONDS = "60"
STAGED_SYSTEM_FILES = {
    relative: ("staged 1.1.0", 0o755 if relative.startswith(EXECUTABLE_DIRS) and not relative.endswith(".py") else 0o644)
    for relative in STAGED_FILES[RASPBERRY]
}
FAKE_SYSTEMCTL = """#!/bin/sh
echo "$*" >> "$FAKE_LOG"
case "$1" in
  stop) if grep -q stuck "$OCTESSERA_UPDATE_ROOT/current/octessera-pi"; then exec sleep 600; fi ;;
  restart) if grep -q hangs "$OCTESSERA_UPDATE_ROOT/current/octessera-pi"; then exec sleep 600; fi
    if grep -q scribbles "$OCTESSERA_UPDATE_ROOT/current/octessera-pi"; then echo scribbled > "$FAKE_STORE/system.json"; fi
    if grep -q healthy "$OCTESSERA_UPDATE_ROOT/current/octessera-pi"; then echo ready > "$OCTESSERA_CANDIDATE_HEALTH_PATH"; fi ;;
  is-active) [ -f "$OCTESSERA_CANDIDATE_HEALTH_PATH" ] || exit 3 ;;
  show) echo "OCTESSERA_EXPECTED_BOARD_PROFILE=fixture OCTESSERA_PI_STORE_DIR=$FAKE_STORE" ;;
esac
exit 0
"""


class UpdaterFixture(unittest.TestCase):
    def setUp(self):
        self.work = Path(tempfile.mkdtemp(prefix="octessera-update-test-"))
        self.root = self.work / "opt"
        self.downloads = self.work / "downloads"
        self.log = self.work / "systemctl.log"
        self.store = self.work / "presets"
        self.store.mkdir()
        self.write_store("1.0.0 settings")
        self.install_release("1.0.0", b"healthy 1.0.0")
        os.symlink(self.root / "releases/1.0.0", self.root / "current")
        (self.work / "repo").mkdir()
        subprocess.run(["git", "init", "-q", str(self.work / "repo")], check=True)
        for name in ("LICENSE", "NOTICE"):
            (self.work / "repo" / name).write_text(f"{name} fixture\n", encoding="utf-8")
        for tree in IMAGE_TREES.values():
            self.write_image_file(tree, "etc/systemd/system/octessera.service", "unit 1.1.0")
            self.write_image_file(tree, "etc/sudoers.d/octessera-update", "image only")
        self.write_staged(RASPBERRY)
        self.write_image_file("", RETIRED_LIST, (REPOSITORY / RETIRED_LIST).read_text(encoding="utf-8"))
        self.system = self.work / "system"
        (self.system / "etc/systemd/system").mkdir(parents=True)
        (self.system / "etc/systemd/system/octessera.service").write_text("unit 1.0.0", encoding="utf-8")
        (self.work / "board-profile.env").write_text(f"OCTESSERA_BOARD_PROFILE_ID={RASPBERRY}\n", encoding="utf-8")
        systemctl = self.work / "systemctl"
        systemctl.write_text(FAKE_SYSTEMCTL, encoding="utf-8")
        systemctl.chmod(0o755)
        self.releases = []
        self.env = {
            **os.environ,
            "OCTESSERA_UPDATE_ROOT": str(self.root),
            "OCTESSERA_UPDATE_API": (self.work / "releases.json").as_uri(),
            "OCTESSERA_UPDATE_DOWNLOADS": self.downloads.as_uri(),
            "OCTESSERA_UPDATE_PROFILE_FILE": str(self.work / "board-profile.env"),
            "OCTESSERA_UPDATE_SYSTEMCTL": str(systemctl),
            "OCTESSERA_UPDATE_SYSTEM_ROOT": str(self.system),
            "OCTESSERA_UPDATE_DEV_DROP_IN": str(self.work / "90-octessera-dev.conf"),
            "OCTESSERA_CANDIDATE_HEALTH_PATH": str(self.work / "candidate-ready.json"),
            "OCTESSERA_UPDATE_READY_SECONDS": HANG_GUARD_SECONDS,
            "OCTESSERA_UPDATE_SETTLE_SECONDS": "0.1",
            "OCTESSERA_UPDATE_SYSTEMCTL_SECONDS": HANG_GUARD_SECONDS,
            "OCTESSERA_UPDATE_STOP_SECONDS": HANG_GUARD_SECONDS,
            "FAKE_LOG": str(self.log),
            "FAKE_STORE": str(self.store),
        }

    def tearDown(self):
        shutil.rmtree(self.work, ignore_errors=True)

    def install_release(self, version, binary):
        release = self.root / "releases" / version
        release.mkdir(parents=True)
        (release / "octessera-pi").write_bytes(binary)
        (release / "octessera-pi").chmod(0o755)

    def write_image_file(self, tree, relative, text):
        path = self.work / "repo" / tree / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        subprocess.run(["git", "-C", str(self.work / "repo"), "add", "--", str(path)], check=True)

    def write_staged(self, profile):
        for source in STAGED_FILES[profile].values():
            self.write_image_file("", source, "staged 1.1.0")

    def system_files(self):
        return {path.relative_to(self.system).as_posix(): (path.read_text(encoding="utf-8"), path.stat().st_mode & 0o777) for path in self.system.rglob("*") if path.is_file() and not path.is_symlink()}

    def unit_links(self):
        return {path.relative_to(self.system).as_posix(): os.readlink(path) for path in self.system.rglob("*") if path.is_symlink()}

    def enable_unit(self, target, unit):
        (self.system / "etc/systemd/system" / target).mkdir(exist_ok=True)
        os.symlink(f"/etc/systemd/system/{unit}", self.system / "etc/systemd/system" / target / unit)

    def write_store(self, text):
        for name in ("system.json", "default.patch.json"):
            (self.store / name).write_text(f"{name} {text}", encoding="utf-8")

    def stored(self, directory=None):
        directory = directory or self.store
        return {name: (directory / name).read_text(encoding="utf-8") for name in ("system.json", "default.patch.json")}

    def publish(self, version, profile=RASPBERRY, binary=None, prerelease=False, draft=False, repository=None):
        runtime = self.work / f"runtime-{profile}-{version}"
        runtime.mkdir()
        binary = binary or f"healthy {version}".encode("ascii")
        (runtime / "octessera-pi").write_bytes(binary)
        digest = hashlib.sha256(binary).hexdigest()
        (runtime / "octessera-runtime.json").write_text(json.dumps({"profile": profile, "version": version, "binary_sha256": digest}), encoding="utf-8")
        (runtime / "SHA256SUMS").write_text(f"{digest}  octessera-pi\n", encoding="ascii")
        package_bundle(runtime, self.downloads / f"v{version}", repository or self.work / "repo", profile, f"v{version}", version)
        names = device_asset_names(profile, version)
        self.releases.append({"tag_name": f"v{version}", "draft": draft, "prerelease": prerelease, "assets": [{"name": name} for name in names]})
        (self.work / "releases.json").write_text(json.dumps(self.releases), encoding="utf-8")
        return self.downloads / f"v{version}" / names[0], self.downloads / f"v{version}" / names[1]

    def invoke(self, *args, stdin=None, updater=UPDATER):
        return subprocess.run([sys.executable, str(updater), *args], env=self.env, input=stdin, capture_output=True, timeout=2 * int(HANG_GUARD_SECONDS))

    def expect_the_next_release_not_to_start(self):
        self.env["OCTESSERA_UPDATE_READY_SECONDS"] = "1"

    def calls(self):
        return self.log.read_text(encoding="utf-8").splitlines() if self.log.exists() else []

    def link(self, name):
        return Path(os.readlink(self.root / name)).name
