"""Inventory the checked-out source tree without traversing ignored build caches."""
import collections
import csv
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
OUT = Path(__file__).resolve().parent


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def main():
    names = git("ls-files", "--cached", "--others", "--exclude-standard", "-z")
    rows = []
    counts = collections.Counter()
    for name in sorted(set(names.decode("utf-8", "surrogateescape").split("\0"))):
        if not name:
            continue
        p = ROOT / name
        if not p.is_file() or p.is_relative_to(OUT):
            continue
        ext = p.suffix.lower() or "(none)"
        counts[ext] += 1
        digest = hashlib.sha256()
        try:
            with p.open("rb") as f:
                for chunk in iter(lambda: f.read(1024 * 1024), b""):
                    digest.update(chunk)
            rows.append((name, p.stat().st_size, digest.hexdigest()))
        except OSError as exc:
            rows.append((name, "", "READ_ERROR: " + str(exc)))
    with (OUT / "source-inventory.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(("path", "bytes", "sha256"))
        w.writerows(rows)
    (OUT / "inventory-summary.json").write_text(
        json.dumps({"files": len(rows), "extensions": counts.most_common(),
                    "head": git("rev-parse", "HEAD").decode().strip()}, indent=2),
        encoding="utf-8")
    (OUT / "worktree-status.txt").write_bytes(git("status", "--porcelain=v1"))
    print(f"Inventoried {len(rows)} files")


if __name__ == "__main__":
    main()
