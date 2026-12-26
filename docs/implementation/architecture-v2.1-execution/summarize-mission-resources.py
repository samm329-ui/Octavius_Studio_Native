"""Summarize sampled process-tree resources without treating GPU estimates as measurements."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def summarize(path: Path) -> dict:
    samples = [json.loads(line) for line in path.read_text(encoding="utf8").splitlines() if line]
    if not samples:
        return {}
    cpu = {}
    for sample in samples:
        for process in sample["processes"]:
            pid = process["pid"]
            cpu[pid] = max(cpu.get(pid, 0), process["cpu_seconds"])
    elapsed = (len(samples) - 1)
    return {
        "samples": len(samples),
        "peak_tree_private_mib": round(max(sum(p.get("private") or 0 for p in s["processes"]) for s in samples) / 2**20, 1),
        "peak_tree_rss_mib": round(max(sum(p["rss"] for p in s["processes"]) for s in samples) / 2**20, 1),
        "min_system_available_mib": round(min(s["available_memory"] for s in samples) / 2**20, 1),
        "sampled_cpu_seconds": round(sum(cpu.values()), 1),
        "approx_cpu_core_equivalents": round(sum(cpu.values()) / elapsed, 2) if elapsed else None,
    }


def main() -> None:
    rows = []
    for path in sorted(ROOT.glob("phase*.resources.jsonl")):
        record_path = path.with_name(path.name.replace(".resources.jsonl", ".json"))
        if not record_path.exists():
            continue
        record = json.loads(record_path.read_text(encoding="utf8"))
        metrics = summarize(path)
        if metrics:
            rows.append({"phase": path.name.removesuffix(".resources.jsonl"),
                         "outcome": record.get("outcome"), **metrics})
    output = {"notes": [
        "Samples are approximately one second apart. Short-lived processes may be missed.",
        "Private bytes and RSS are summed over the sampled process tree. RSS may double-count shared pages.",
        "CPU is the maximum observed cumulative CPU time per PID, divided by approximate sample duration.",
        "The runner itself and unrelated processes are excluded. Phase 56 collected GPU counters but matched no test PID; GPU memory remains unverified. Physical device timing was not sampled."
    ], "phases": rows}
    (ROOT / "mission-resource-summary.json").write_text(json.dumps(output, indent=2) + "\n", encoding="utf8")


if __name__ == "__main__":
    main()
