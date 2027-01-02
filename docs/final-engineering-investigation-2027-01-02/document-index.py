"""Index documentation headings and claim markers for follow-up verification."""
import csv
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CLAIM = re.compile(r"\b(production.ready|verified|qualified|passed|complete|guarantee[ds]?)\b", re.I)


def main():
    with (HERE / "source-inventory.csv").open(encoding="utf-8", newline="") as f:
        paths = [r["path"] for r in csv.DictReader(f) if r["path"].lower().endswith(".md")]
    with (HERE / "documentation-index.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(("path", "lines", "headings", "claim_marker_lines", "review_status"))
        for name in paths:
            try:
                lines = (ROOT / name).read_text(encoding="utf-8-sig").splitlines()
                w.writerow((name, len(lines), sum(bool(re.match(r"^#{1,6} ", l)) for l in lines),
                            sum(bool(CLAIM.search(l)) for l in lines), "INDEXED"))
            except (OSError, UnicodeError) as exc:
                w.writerow((name, "", "", "", "READ_ERROR " + str(exc)))


if __name__ == "__main__":
    main()
