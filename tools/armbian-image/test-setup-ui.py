#!/usr/bin/env python3
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
UI_ROOT = ROOT / "userpatches/overlay/usr/local/share/octessera-setup-ui"
PAGES = (
    (UI_ROOT / "index.html", "octessera", "octessera-opi"),
    (ROOT / "tools/pi-image/stage4-octessera/files/root/usr/local/share/octessera-setup-ui/index.html", "pi", "octessera-rpi"),
)
EXPECTED_FILES = {"README.md", "index.html", "js/app.js", "css/styles.css", "img/octessera-mark.svg", "img/octessera-wordmark.svg"}
assert {path.relative_to(UI_ROOT).as_posix() for path in UI_ROOT.rglob("*") if path.is_file()} == EXPECTED_FILES
assert len({page.read_bytes().replace(f"<code>{account}</code>".encode(), b"<code>ACCOUNT</code>").replace(hostname.encode(), b"HOSTNAME") for page, account, hostname in PAGES}) == 1
SHARED_IDS = set(re.findall(rb"getElementById\('([^']+)'\)", (UI_ROOT / "js/app.js").read_bytes()))


for page, account, hostname in PAGES:
    html = page.read_text(encoding="utf-8")
    assert f'<span id="localPasswordTitle">Local device password for user <code>{account}</code></span>' in html
    assert f'placeholder="{hostname}"' in html and "octessera-device" not in html
    html_ids = set(re.findall(r'id="([^"]+)"', html))
    references = re.findall(r'(?:href|src)="(/[^"?#]+)', html)
    route_prefixes = {
        "/css/": UI_ROOT / "css",
        "/js/": UI_ROOT / "js",
        "/img/": UI_ROOT / "img",
    }
    for reference in references:
        prefix = next((prefix for prefix in route_prefixes if reference.startswith(prefix)), None)
        assert prefix is not None
        assert (route_prefixes[prefix] / reference.removeprefix(prefix)).is_file()
    assert {value.decode("utf-8") for value in SHARED_IDS} <= html_ids

print("Setup UI parity and resource reference tests passed")
