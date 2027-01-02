"""Summarize Cargo and Node test logs without treating incomplete runs as passes."""
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent


def read_log(path):
    data = path.read_bytes()
    encoding = "utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
    return data.decode(encoding, errors="replace")


def main():
    results = {}
    for name in ("export-all-serial.log", "engine-all-serial.log", "desktop-all-serial.log",
                 "desktop-tests.log", "ui-tests-final.log", "craft-media-all-features-workspace-temp.log"):
        path = HERE / name
        if not path.exists():
            continue
        content = read_log(path)
        binaries = []
        current = None
        for line in content.splitlines():
            running = re.search(r"Running (.+?\.exe)\)", line)
            if running:
                current = running[1]
            result = re.search(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored", line)
            if result:
                binaries.append(dict(binary=current, status=result[1], passed=int(result[2]),
                                     failed=int(result[3]), ignored=int(result[4])))
        failures = re.findall(r"(?m)^test (.+?) \.\.\. FAILED\s*$", content)
        results[name] = {
            "completed_binary_results": binaries,
            "passed_in_completed_binaries": sum(b["passed"] for b in binaries),
            "failed_in_completed_binaries": sum(b["failed"] for b in binaries),
            "ignored_in_completed_binaries": sum(b["ignored"] for b in binaries),
            "failed_test_names": failures,
            "allocation_failure_observed": "memory allocation of " in content,
            "note": "Counts cover completed binaries only. Consult exit codes and raw logs for interruptions.",
        }
    (HERE / "test-results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
