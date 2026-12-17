"""Collect notices from the locked Windows Cargo metadata, including build dependencies."""
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked",
     "--filter-platform", "x86_64-pc-windows-msvc"], cwd=root))
packages = sorted(metadata["packages"], key=lambda p: (p["name"], p["version"]))
by_name = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
texts = {}
lines = ["DeskNest | Third-party notices", "",
         "This list includes build dependencies. Sources for unmodified crates are available at",
         "https://crates.io/api/v1/crates/{name}/{version}/download",
         "MPL-2.0 source: https://crates.io/api/v1/crates/option-ext/0.2.0/download",
         "GPUI Kit icons include Lucide. See LICENSE-LUCIDE below.", ""]
for p in packages:
    name = p["name"]
    if name == "desknest":
        continue
    folder = Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file()
                   and f.name.lower().startswith(("license", "licence", "notice", "copyright", "copying")))
    if name == "taffy":
        files = [root / "notices/taffy.txt"]
    if name.startswith("rust-i18n-"):
        files = [by_name["rust-i18n"] / "LICENSE"]
    if not files and "Apache-2.0" in (p["license"] or ""):
        files = [root / "LICENSE"]
    if name == "seahash":
        mit = (by_name["rust-i18n"] / "LICENSE").read_text(encoding="utf8")
        text = "SeaHash 4.1.0 | Authors according to Cargo.toml: ticki, Tom Almeida\nMIT License\n\n" + mit[mit.index("Permission is hereby granted"):]
        texts.setdefault(text, []).append(name)
    elif not files:
        raise RuntimeError(f"Check {name} licensing")
    for path in files:
        text = path.read_text(encoding="utf8", errors="replace").strip()
        texts.setdefault(text, []).append(name + " " + p["version"] + " / " + path.name)
    lines.append(f"{name} {p['version']} | {p['license']} | {p.get('repository') or ''}")
for text, names in texts.items():
    lines.extend(["", "=" * 72, ", ".join(names), "", text])
out = root / "dist"
out.mkdir(exist_ok=True)
(out / "THIRD-PARTY.txt").write_text("\n".join(lines), encoding="utf8")
