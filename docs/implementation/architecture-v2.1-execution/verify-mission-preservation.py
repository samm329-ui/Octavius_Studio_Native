"""Compare the current tree with the preserved mission baseline using read-only Git commands."""
import hashlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[3]
EVIDENCE = Path(__file__).resolve().parent
BASE = Path(r"C:\Users\jishu\AppData\Local\Temp\octavius-v21-mission-9d826cb193cd4d9f94a0dbf864809de9")


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def git(*args: str) -> bytes:
    return subprocess.run(["git", "--no-optional-locks", *args], cwd=ROOT,
                          check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout


def sections(patch: bytes) -> dict[bytes, bytes]:
    return {part.splitlines()[0]: part for part in re.split(rb"(?=^diff --git )", patch, flags=re.M)
            if part.startswith(b"diff --git ")}


def main() -> None:
    baseline = json.loads((BASE / "baseline.json").read_text(encoding="utf8"))
    check = subprocess.run(["python", str(BASE / "inventory.py"), "verify"], cwd=ROOT,
                           check=True, capture_output=True, text=True)
    protection = json.loads(check.stdout)
    old_patch = (BASE / "unstaged.patch").read_bytes()
    current_patch = git("diff", "--binary", "--no-ext-diff")
    old, current = sections(old_patch), sections(current_patch)
    changes = []
    for header in sorted(old.keys() | current.keys()):
        if old.get(header) != current.get(header):
            changes.append({"diff_header": header.decode("utf8", "replace"),
                            "baseline_section_sha256": digest(old[header]) if header in old else None,
                            "current_section_sha256": digest(current[header]) if header in current else None})
    untracked = {p for p in git("ls-files", "--others", "--exclude-standard", "-z").decode("utf8", "surrogateescape").split("\0") if p}
    new_files = []
    for name in sorted(untracked - set(baseline["untracked"])):
        path = ROOT / name
        # The report cannot contain its own final hash.
        self_report = path.resolve() == (EVIDENCE / "mission-preservation.json").resolve()
        new_files.append({"path": name, "sha256": digest(path.read_bytes()) if path.is_file() and not self_report else None,
                          **({"note": "Self-referential report hash omitted"} if self_report else {})})
    staged = git("diff", "--cached", "--binary", "--no-ext-diff")
    result = {
        "branch": git("branch", "--show-current").decode().strip(),
        "head": git("rev-parse", "HEAD").decode().strip(),
        "baseline_branch": baseline["branch"], "baseline_head": baseline["head"],
        "staged_patch_matches": staged == (BASE / "staged.patch").read_bytes(),
        "baseline_staged_patch_sha256": digest((BASE / "staged.patch").read_bytes()),
        "current_staged_patch_sha256": digest(staged),
        "baseline_unstaged_patch_sha256": digest(old_patch),
        "current_unstaged_patch_sha256": digest(current_patch),
        "changed_tracked_diff_sections": changes, "new_untracked_files": new_files,
        "protected_verification": protection, "baseline_executables": baseline["executables"],
        "limitations": "Baseline content hashes cover protected paths and named executables. Other pre-existing untracked files were inventoried by name only."
    }
    (EVIDENCE / "mission-preservation.json").write_text(json.dumps(result, indent=2, ensure_ascii=True) + "\n", encoding="utf8")
    print(json.dumps({"branch_unchanged": result["branch"] == baseline["branch"],
                      "head_unchanged": result["head"] == baseline["head"],
                      "staged_patch_matches": result["staged_patch_matches"],
                      "protected": protection, "changed_tracked_sections": len(changes),
                      "new_untracked_files": len(new_files)}, indent=2))


if __name__ == "__main__":
    main()
