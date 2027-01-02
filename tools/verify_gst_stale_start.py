"""Verify debug desktop fault journals after run_desktop_audio_qualification."""
import argparse
import json
from pathlib import Path


def verify(path):
    events = sorted((row["event"] for line in path.open(encoding="utf-8")
                     if "event" in (row := json.loads(line))), key=lambda e: e["ns"])
    injections = [e for e in events if e["stage"] == "qualification_stale_plan_injected"]
    if not injections:
        return {"file": str(path), "status": "not_exercised"}
    if len(injections) != 1:
        return {"file": str(path), "status": "failed", "reason": "multiple injections"}
    injected = injections[0]
    generation = injected["generation"]
    reject = next((e for e in events if e["stage"] == "startup_stale_rejected"
                   and e["generation"] == generation and e["ns"] >= injected["ns"]), None)
    stale_reads = [e for e in events if e["stage"] == "callback_consume"
                   and e["generation"] == generation
                   and e["source_end_x256"] > e["source_start_x256"]]
    silence = [e for e in events if e["stage"] == "device_buffer_ready_submission_unconfirmed"
               and e["generation"] == generation
               and e["source_end_x256"] == e["source_start_x256"]]
    admitted = next((e for e in events if reject and e["stage"] == "startup_audio_eligible"
                     and e["generation"] != generation and e["ns"] > reject["ns"]), None)
    seek = next((e for e in events if reject and e["stage"] == "seek_accepted"
                 and e["generation"] != generation and e["ns"] > reject["ns"]), None)
    resumed = any(admitted and e["stage"] == "callback_consume"
                  and e["generation"] == admitted["generation"] and e["ns"] > admitted["ns"]
                  and e["source_end_x256"] > e["source_start_x256"] for e in events)
    passed = bool(reject and not stale_reads and silence and admitted and seek and resumed)
    return {"file": str(path), "status": "passed" if passed else "failed",
            "injected_generation": generation, "rejected": bool(reject),
            "stale_reads": len(stale_reads), "silent_buffers": len(silence),
            "replacement_generation": admitted["generation"] if admitted else None,
            "replacement_seek": bool(seek), "resumed_consumption": resumed}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    results = [verify(p) for p in sorted(args.folder.rglob("*startup.session-*.jsonl"))]
    (args.folder / "fault-verification.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps(results, indent=2))
    if not any(r["status"] == "passed" for r in results) or any(r["status"] == "failed" for r in results):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
