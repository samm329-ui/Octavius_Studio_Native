"""Render a readable index of the recorded mission commands."""
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent


def main() -> None:
    lines = ["# Autonomous mission phase records", "",
             "Each JSON record contains the exact argument array, working directory, PID, UTC times, exit code, source fingerprints and guard settings. Logs combine stdout and stderr. Resource files contain approximately one-second process-tree samples.", "",
             "| Phase | Outcome | Exit | Seconds | Evidence |", "|---|---|---:|---:|---|"]
    for path in sorted(HERE.glob("phase*.json")):
        match = re.match(r"phase(\d+)-", path.name)
        if not match or not 26 <= int(match.group(1)) <= 59:
            continue
        record = json.loads(path.read_text(encoding="utf8"))
        stem = path.stem
        lines.append(f"| {stem} | {record['outcome']} | {record.get('exit_code', 'unavailable')} | "
                     f"{record['elapsed_seconds']} | [record]({path.name}) · [log]({stem}.log) · "
                     f"[resources]({stem}.resources.jsonl) |")
    lines.extend(["", "The phase 32 and 58 playback runs stopped at the memory guard and have no passing result. "
                  "Phase 56 collected GPU counters without a matching test PID. See the "
                  "[completion verdict](V21_COMPLETION_VERDICT.md) for interpretation.", ""])
    (HERE / "MISSION_PHASES.md").write_text("\n".join(lines), encoding="utf8")


if __name__ == "__main__":
    main()
