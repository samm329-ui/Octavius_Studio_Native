"""Summarize bounded audio journals without treating device handoff as acoustics."""
import argparse
import json
from pathlib import Path


def summarize(path):
    events = []
    for line in path.read_text(encoding="utf-8").splitlines():
        row = json.loads(line)
        if "event" in row:
            events.append(row["event"])
    events.sort(key=lambda e: e["ns"])
    armed, eligible, violations = set(), set(), []
    milestones = []
    wanted = {"transport_started", "device_init_begin", "device_ready", "first_device_callback",
              "seek_accepted", "plan_flush", "plan_adopted", "window_ready",
              "startup_admission_armed", "startup_stale_rejected", "startup_audio_eligible",
              "first_valid_device_cursor"}
    for event in events:
        stage, gen = event["stage"], event["generation"]
        if stage == "startup_admission_armed":
            armed.add(gen)
            eligible.discard(gen)
        elif stage == "startup_audio_eligible":
            eligible.add(gen)
        elif stage == "callback_consume" and event["source_end_x256"] > event["source_start_x256"]:
            if gen in armed and gen not in eligible:
                violations.append({"generation": gen, "ns": event["ns"]})
        if stage in wanted and len(milestones) < 150:
            item = {"stage": stage, "ns": event["ns"], "generation": gen}
            if stage in ("startup_audio_eligible", "startup_stale_rejected"):
                item["position_error_ms"] = (event["source_start_x256"] - event["source_end_x256"]) / (256*48)
            milestones.append(item)
    return {"file": path.name, "events": len(events), "armed_generations": len(armed),
            "rejected": sum(e["stage"] == "startup_stale_rejected" for e in events),
            "pre_eligibility_consumption": violations, "milestones": milestones}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("folder", type=Path)
    a = p.parse_args()
    results = [summarize(path) for path in sorted(a.folder.glob("*-startup.session-*.jsonl"))]
    (a.folder / "startup-summary.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps([{k: v for k,v in r.items() if k != "milestones"} for r in results], indent=2))


if __name__ == "__main__":
    main()
