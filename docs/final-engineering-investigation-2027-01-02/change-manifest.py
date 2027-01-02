"""Compare current files against the investigation's initial source inventory."""
import csv
import hashlib
from pathlib import Path
import subprocess

here = Path(__file__).resolve().parent
root = here.parents[1]

def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()

def main():
    with (here / "source-inventory.csv").open(encoding="utf-8-sig", newline="") as f:
        baseline = {r["path"]: r["sha256"] for r in csv.DictReader(f)}
    names = subprocess.check_output(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"], cwd=root
    ).decode("utf-8").split("\0")
    paths = set(baseline) | {n.replace("\\", "/") for n in names if n}
    with (here / "change-manifest.csv").open("w", encoding="utf-8", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(("path", "change_since_inventory", "baseline_sha256", "current_sha256"))
        for name in sorted(paths):
            if name.startswith(("qualification-final-tmp/", "docs/final-engineering-investigation-2027-01-02/")):
                continue
            path = root / name
            before = baseline.get(name, "")
            after = digest(path) if path.is_file() else ""
            if before != after:
                writer.writerow((name, "added" if not before else "removed" if not after else "modified", before, after))
if __name__ == "__main__":
    main()
