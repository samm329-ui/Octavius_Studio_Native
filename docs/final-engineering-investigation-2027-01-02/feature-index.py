"""Index declared Cargo features, Tauri registrations and literal IPC sites.

This is a lexical inventory. Dynamic command names and events require source review.
"""
import csv
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def main():
    rows = []
    for workspace in ("engine", "export", "desktop"):
        metadata = json.loads((HERE / f"{workspace}-cargo-metadata.json").read_text(encoding="utf-8-sig"))
        for package in metadata["packages"]:
            manifest = Path(package["manifest_path"])
            try:
                path = manifest.relative_to(ROOT).as_posix()
            except ValueError:
                continue
            rows.append(("cargo-package", workspace, path, "", package["name"],
                         ",".join(package["features"])))
            for feature, dependencies in package["features"].items():
                rows.append(("cargo-feature", workspace, path, "", package["name"] + "/" + feature,
                             ",".join(dependencies)))
    app = ROOT / "apps/desktop/src-tauri/src/app.rs"
    source = app.read_text(encoding="utf-8-sig")
    start = source.index("tauri::generate_handler![")
    end = start + re.search(r"(?m)^\s*\]", source[start:]).start()
    for index, line in enumerate(source[start:end].splitlines()):
        match = re.match(r"\s*([A-Za-z_][A-Za-z0-9_]*)\s*,", line)
        if match:
            rows.append(("tauri-registration", "desktop", app.relative_to(ROOT).as_posix(),
                         source.count("\n", 0, start) + index + 1, match[1],
                         "Conditional attributes may apply"))
    patterns = {
        "invoke": re.compile(r"""\b(?:invoke|invokeNative)\s*\(\s*["']([^"']+)["']"""),
        "event": re.compile(r"""\b(?:emit|emit_to|listen)\s*\(\s*["']([^"']+)["']"""),
    }
    for base, extensions in (("apps/editor-ui/src", {".ts", ".tsx"}),
                             ("apps/desktop/src-tauri/src", {".rs"})):
        for file in (ROOT / base).rglob("*"):
            if file.suffix not in extensions or not file.is_file():
                continue
            for line_no, line in enumerate(file.read_text(encoding="utf-8-sig").splitlines(), 1):
                for kind, pattern in patterns.items():
                    for match in pattern.finditer(line):
                        rows.append(("literal-" + kind, base, file.relative_to(ROOT).as_posix(),
                                     line_no, match[1], "Lexical match"))
    with (HERE / "feature-inventory.csv").open("w", encoding="utf-8", newline="") as output:
        writer = csv.writer(output)
        writer.writerow(("kind", "workspace", "source", "line", "name", "detail"))
        writer.writerows(rows)


if __name__ == "__main__":
    main()
