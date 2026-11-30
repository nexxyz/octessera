#!/usr/bin/env python3
import argparse
import hashlib
import re
import stat
import subprocess
import zipfile
from pathlib import Path

PROFILES = ("raspberry-pi-zero-2w", "orange-pi-zero-2w")
RUNTIME_FILES = ("octessera-pi", "octessera-runtime.json", "SHA256SUMS")
LEGAL_FILES = ("LICENSE", "NOTICE")
VERSION_RE = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")
ZIP_TIMESTAMP = (1980, 1, 1, 0, 0, 0)
IMAGE_TREES = {
    "raspberry-pi-zero-2w": "tools/pi-image/stage4-octessera/files/root",
    "orange-pi-zero-2w": "userpatches/overlay",
}
IMAGE_ONLY = (
    "etc/octessera/",
    "etc/sudoers.d/",
    "etc/initramfs-tools/",
    "usr/local/share/octessera/",
    "usr/local/lib/octessera/orange-image-mode.sh",
    "usr/local/lib/octessera/orange-runtime-assets-install.sh",
    "usr/local/lib/octessera/setup-image-layer.sh",
)
UPDATER = {"usr/local/sbin/octessera-update": "tools/device-update/octessera-update"}
SD_CARD = {
    "usr/local/sbin/octessera-sd-card": "tools/storage/octessera-sd-card",
    "usr/local/lib/octessera/octessera-sd-card-lib.sh": "tools/storage/octessera-sd-card-lib.sh",
}
SHARED_FROM_ORANGE = (
    "etc/systemd/journald.conf.d/10-octessera.conf",
    "etc/systemd/system/octessera-show-hold.path",
    "etc/systemd/system/octessera-setup-request.path",
    "etc/systemd/system/octessera-setup.service",
    "etc/systemd/system/octessera-update-switch@.service",
    "usr/local/lib/octessera/setup_config.py",
    "usr/local/lib/octessera/setup_hotspot.py",
    "usr/local/lib/octessera/setup_http.py",
    "usr/local/lib/octessera/setup_status.py",
    "usr/local/lib/octessera/setup_wifi_join.py",
    "usr/local/sbin/octessera-setup",
    "usr/local/share/octessera-setup-ui/README.md",
    "usr/local/share/octessera-setup-ui/css/styles.css",
    "usr/local/share/octessera-setup-ui/img/octessera-mark.svg",
    "usr/local/share/octessera-setup-ui/img/octessera-wordmark.svg",
    "usr/local/share/octessera-setup-ui/js/app.js",
)
STAGED_FILES = {
    "raspberry-pi-zero-2w": {
        **UPDATER,
        **{relative: f"{IMAGE_TREES['orange-pi-zero-2w']}/{relative}" for relative in SHARED_FROM_ORANGE},
        **SD_CARD,
    },
    "orange-pi-zero-2w": {
        **UPDATER,
        **SD_CARD,
        "etc/profile.d/octessera-welcome.sh": f"{IMAGE_TREES['raspberry-pi-zero-2w']}/etc/profile.d/octessera-welcome.sh",
        "usr/local/lib/octessera/device_config.py": f"{IMAGE_TREES['raspberry-pi-zero-2w']}/usr/local/lib/octessera/device_config.py",
    },
}
RETIRED_LIST = "tools/device-update/root-retired"
EXECUTABLE_DIRS = ("usr/local/sbin/", "usr/local/bin/", "usr/lib/systemd/system-shutdown/")


def device_asset_names(profile: str, version: str) -> tuple[str, str]:
    return f"octessera-{version}-{profile}-device-aarch64.zip", f"SHA256SUMS-{profile}-device.txt"


def root_files(repository_root: Path, profile: str) -> list[tuple[str, Path, int]]:
    tree = repository_root / IMAGE_TREES[profile]
    if not tree.is_dir():
        raise ValueError(f"Image tree is missing: {tree}")
    tracked = subprocess.run(["git", "-C", str(repository_root), "ls-files", "-z", "--", IMAGE_TREES[profile]], capture_output=True, check=True).stdout
    sources = {
        Path(name).relative_to(IMAGE_TREES[profile]).as_posix(): repository_root / name
        for name in tracked.decode("utf-8").split("\0")
        if name
    }
    sources.update({relative: repository_root / source for relative, source in STAGED_FILES[profile].items()})
    files = []
    for relative, source in sorted(sources.items()):
        if "octessera" not in relative or relative.startswith(IMAGE_ONLY):
            continue
        if source.is_symlink() or not source.is_file():
            raise ValueError(f"Image file is not a regular file: {source}")
        executable = relative.startswith(EXECUTABLE_DIRS) and not relative.endswith(".py")
        files.append((f"root/{relative}", source, 0o755 if executable else 0o644))
    return files


def package_bundle(runtime_bundle: Path, output_dir: Path, repository_root: Path, profile: str, tag: str, version: str) -> Path:
    if profile not in PROFILES:
        raise ValueError(f"Unsupported board profile: {profile}")
    if not VERSION_RE.fullmatch(version) or tag != f"v{version}":
        raise ValueError("Release version and tag are not an exact semver pair")
    if sorted(path.name for path in runtime_bundle.iterdir()) != sorted(RUNTIME_FILES):
        raise ValueError(f"Runtime bundle entries are not exact: {runtime_bundle}")
    sources = [runtime_bundle / name for name in RUNTIME_FILES] + [repository_root / name for name in (*LEGAL_FILES, RETIRED_LIST)]
    for source in sources:
        if source.is_symlink() or not source.is_file():
            raise ValueError(f"Device archive input is not a regular file: {source}")
    entries = [(source.name, source, 0o755 if source.name == "octessera-pi" else 0o644) for source in sources]
    owned = root_files(repository_root, profile)
    entries += owned
    retired = (repository_root / RETIRED_LIST).read_text(encoding="utf-8").split()
    if any("\\" in relative or {"", ".", ".."} & set(relative.split("/")) for relative in retired):
        raise ValueError("A retired root file is not a plain relative path")
    if {name for name, _, _ in owned} & {f"root/{relative}" for relative in retired}:
        raise ValueError("A retired root file is still in the image tree")
    archive_name, sums_name = device_asset_names(profile, version)
    output_dir.mkdir(parents=True, exist_ok=True)
    archive = output_dir / archive_name
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as target:
        for name, source, mode in entries:
            info = zipfile.ZipInfo(name, ZIP_TIMESTAMP)
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | mode) << 16
            target.writestr(info, source.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    (output_dir / sums_name).write_text(f"{digest}  {archive_name}\n", encoding="ascii")
    return archive


def main() -> int:
    parser = argparse.ArgumentParser(description="Package one board's runtime bundle as its device update ZIP.")
    parser.add_argument("--runtime-bundle", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--repository-root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--board-profile", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--version", required=True)
    arguments = parser.parse_args()
    try:
        package_bundle(arguments.runtime_bundle, arguments.output_dir, arguments.repository_root, arguments.board_profile, arguments.tag, arguments.version)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
