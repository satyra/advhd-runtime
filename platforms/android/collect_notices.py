"""Collect locked Android Rust dependency notices into the debug APK assets."""
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[2]
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--format-version", "1", "--locked", "--offline",
    "--filter-platform", "aarch64-linux-android",
], cwd=root, encoding="utf-8"))
packages = {p["id"]: p for p in metadata["packages"]}
nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
pending = [p["id"] for p in packages.values() if p["name"] == "advhd-android-probe"]
selected = set()
while pending:
    identity = pending.pop()
    if identity in selected:
        continue
    selected.add(identity)
    pending.extend(nodes[identity]["dependencies"])

parts = ["AdvHD Android subtitle probe: third-party notices\n"]
for identity in sorted(selected):
    package = packages[identity]
    if not package["source"]:
        continue
    folder = Path(package["manifest_path"]).parent
    parts.append(f"\n{package['name']} {package['version']}\nLicense: {package['license']}\n")
    for file in sorted(folder.rglob("*")):
        if file.is_file() and any(s in file.name.upper() for s in ("LICENSE", "COPYING", "COPYRIGHT", "NOTICE")):
            parts.append(f"--- {file.relative_to(folder)} ---\n{file.read_text(encoding='utf-8')}\n")
parts.append("\nKotlin standard library 1.9.24, JetBrains\n")
parts.append((Path(__file__).parent / "licenses/Kotlin-LICENSE.txt").read_text(encoding="utf-8"))
output = Path(__file__).parent / "app/src/main/assets/THIRD_PARTY_NOTICES.txt"
output.parent.mkdir(parents=True, exist_ok=True)
output.write_text("".join(parts), encoding="utf-8")
print(output)
