"""Build the current Tauri frontend in a new disposable source copy on Windows.

The checkout's generated outputs and source files are left untouched. The
resulting app lives under <target>/apps/editor-ui/out.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[2]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("target", type=Path)
    parser.add_argument("--webpack", action="store_true", help="build with webpack when the dependency junction prevents Turbopack resolution")
    args = parser.parse_args()
    target = args.target.resolve()
    target.mkdir(parents=True, exist_ok=False)
    ui = target / "apps/editor-ui"
    ignore = shutil.ignore_patterns("node_modules", ".next*", "out", "*.tsbuildinfo", ".git")
    shutil.copytree(ROOT / "apps/editor-ui", ui, ignore=ignore)
    shutil.copytree(ROOT / "connector", target / "connector", ignore=ignore)
    source = str(ROOT / "apps/editor-ui/node_modules").replace("'", "''")
    link = str(ui / "node_modules").replace("'", "''")
    subprocess.run(["powershell", "-NoProfile", "-Command",
                    f"New-Item -ItemType Junction -Path '{link}' -Target '{source}' | Out-Null"], check=True)
    if args.webpack:
        manifest = ui / "package.json"
        package = json.loads(manifest.read_text(encoding="utf-8"))
        package["scripts"]["build"] = package["scripts"]["build"].replace("next build", "next build --webpack")
        manifest.write_text(json.dumps(package, indent=2) + "\n", encoding="utf-8")
    subprocess.run(["cmd", "/d", "/c", "pnpm build:tauri"], cwd=ui, check=True)
    assert (ui / "out/index.html").is_file(), "frontend output missing"
    print(f"Qualified frontend: {ui / 'out'}")


if __name__ == "__main__":
    main()
