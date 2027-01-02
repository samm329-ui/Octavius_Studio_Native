"""Correlate opt-in transport and native-present traces from desktop trials.

Presentation is the native API return, not physical display scanout. Audio
position is interpolated in time from the nearest clock observation for at
most 20 ms. Invalid observations are excluded.
"""
import argparse
import bisect
import json
from pathlib import Path


def read_rows(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def percentile(values, q):
    if not values:
        return None
    values = sorted(values)
    return round(values[int((len(values) - 1) * q)], 3)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("folder", type=Path)
    a = p.parse_args()
    results = []
    trials = sorted(a.folder.glob("trial-*"))
    if not trials and (a.folder / "legacy-tree.jsonl").exists():
        trials = [a.folder]
    for trial in trials:
        for reader in ("legacy", "gstreamer"):
            tree = read_rows(trial / f"{reader}-tree.jsonl")
            pid = next(m["pid"] for row in tree for m in row["members"]
                       if m["name"].lower() == "octavius-tauri-shell.exe")
            events = read_rows(trial / f"octavius-preview-diagnostic-{pid}.jsonl")
            clocks = sorted((e for e in events if e["event"] == "sync_clock"),
                            key=lambda e: e["mono_us"])
            times = [e["mono_us"] for e in clocks]
            valid = [abs(e["fields"]["drift_ms"]) for e in clocks if e["fields"]["valid"]]
            present = []
            frame_lag = []
            present_duration = []
            acquire = [e["fields"]["elapsed_us"] / 1000 for e in events
                       if e["event"] == "native_gpu_sample"
                       and e["fields"]["stage"] == "surface_acquire"]
            for e in events:
                if e["event"] != "live_present" or e["fields"]["outcome"] != "Ok(Presented)":
                    continue
                f = e["fields"]
                insertion = bisect.bisect_left(times, f["present_end_us"])
                candidates = [i for i in (insertion - 1, insertion) if 0 <= i < len(clocks)]
                if not candidates:
                    continue
                index = min(candidates, key=lambda i: abs(times[i] - f["present_end_us"]))
                clock = clocks[index]
                age = f["present_end_us"] - clock["mono_us"]
                c = clock["fields"]
                if not c["valid"] or abs(age) > 20_000:
                    continue
                audio_ms = c["audio_ms"] + age / 1000 * c["rate"]
                transport_ms = c["transport_ms"] + age / 1000 * c["rate"]
                present.append(abs(audio_ms - f["timeline_us"] / 1000))
                frame_lag.append(transport_ms - f["timeline_us"] / 1000)
                present_duration.append((f["present_end_us"] - f["present_start_us"]) / 1000)
            log = (trial / f"{reader}-app.log").read_text(encoding="utf-8", errors="replace")
            results.append({"trial": trial.name, "reader": reader,
                "clock_valid_samples": len(valid), "clock_max_ms": percentile(valid, 1),
                "clock_over_100ms": sum(v > 100 for v in valid),
                "startup_realigns": sum(bool(e["fields"].get("startup_realign")) for e in clocks),
                "present_correlated_samples": len(present),
                "present_proxy_p95_ms": percentile(present, .95),
                "present_proxy_max_ms": percentile(present, 1),
                "present_proxy_over_100ms": sum(v > 100 for v in present),
                "transport_frame_lag_p95_ms": percentile(frame_lag, .95),
                "present_call_p95_ms": percentile(present_duration, .95),
                "surface_acquire_samples": len(acquire),
                "surface_acquire_p50_ms": percentile(acquire, .5),
                "surface_acquire_p95_ms": percentile(acquire, .95),
                "surface_acquire_max_ms": percentile(acquire, 1),
                "invalid_channel_position_warnings": log.count("Invalid channel positions"),
                "dropped_diagnostic_events": max(e.get("dropped_events", 0) for e in events)})
    output = a.folder / "sync-summary.json"
    output.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
