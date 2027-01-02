"""Index source declarations and import edges for review.

The index uses lexical patterns and does not prove runtime reachability.
"""
import csv
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PATTERNS = {
    ".rs": re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(fn|struct|enum|trait|mod)\s+(\w+)", re.M),
    ".ts": re.compile(r"^\s*(?:export\s+)?(?:async\s+)?(function|class|interface|type|enum)\s+(\w+)", re.M),
    ".tsx": re.compile(r"^\s*(?:export\s+)?(?:async\s+)?(function|class|interface|type|enum)\s+(\w+)", re.M),
}
IMPORT = re.compile(r"""(?:\bfrom\s*|\bimport\s*\(|\bimport\s*)["']([^"']+)["']""")


def main():
    with (HERE / "source-inventory.csv").open(encoding="utf-8", newline="") as f:
        paths = [r["path"] for r in csv.DictReader(f)]
    with (HERE / "source-declarations.csv").open("w", encoding="utf-8", newline="") as f, \
         (HERE / "typescript-imports.csv").open("w", encoding="utf-8", newline="") as g:
        declarations, imports = csv.writer(f), csv.writer(g)
        declarations.writerow(("path", "line", "kind", "name"))
        imports.writerow(("path", "line", "specifier"))
        for name in paths:
            path = ROOT / name
            pattern = PATTERNS.get(path.suffix.lower())
            if not pattern:
                continue
            try:
                source = path.read_text(encoding="utf-8-sig")
            except (OSError, UnicodeError):
                continue
            for match in pattern.finditer(source):
                declarations.writerow((name, source.count("\n", 0, match.start()) + 1, *match.groups()))
            if path.suffix.lower() in (".ts", ".tsx"):
                for match in IMPORT.finditer(source):
                    imports.writerow((name, source.count("\n", 0, match.start()) + 1, match.group(1)))


if __name__ == "__main__":
    main()
