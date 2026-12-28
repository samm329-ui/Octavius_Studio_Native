"""Summarize one opt-in production JSONL trace. Durations are microseconds."""
import json
import math
import sys
from collections import Counter, defaultdict
from pathlib import Path

events = [json.loads(line) for line in Path(sys.argv[1]).read_text(encoding="utf-8-sig").splitlines() if line.strip()]
counts = Counter(e["event"] for e in events)
metrics = defaultdict(list)
submitted = {}
requests = {}
failures = []
drift = []
worst_requests = []
last_live = {}
live_index_gaps = 0
for e in events:
    name, f, t = e["event"], e.get("fields", {}), e.get("mono_us", 0)
    aid = f.get("acquisition_id")
    if name == "ipc_enter":
        requests.setdefault(f.get("request_id"), {})["enter"] = t
        if f.get("frontend_request_epoch_ms") is not None:
            metrics["frontend_request_to_ipc"].append((f["frontend_ipc_epoch_ms"] - f["frontend_request_epoch_ms"]) * 1000)
            metrics["ipc_to_native_wall_estimate"].append((f["native_wall_ms"] - f["frontend_ipc_epoch_ms"]) * 1000)
    if name == "request_admitted":
        requests.setdefault(f.get("request_id"), {})["generation"] = f["generation"]
        r = requests[f["request_id"]]
        if "enter" in r:
            metrics["native_enter_to_admission"].append(t - r["enter"])
    if name == "still_present":
        r = requests.get(f.get("request_id"), {})
        if "enter" in r:
            metrics["native_ipc_to_present_ack"].append(t - r["enter"])
        metrics["still_present_cpu_submit"].append(f["elapsed_us"])
    if name == "ipc_complete":
        metrics["native_ipc_round_trip"].append(f["elapsed_us"])
    if name == "scheduler_start":
        metrics["scheduler_queue"].append(f["queue_wait_us"])
    if name == "raster_complete":
        metrics["raster_including_decode"].append(f["elapsed_us"])
        for stage, value in (f.get("scene_timing") or {}).items():
            if stage.endswith("_us") and isinstance(value, (int, float)):
                metrics["scene_" + stage].append(value)
        r = requests.get(f.get("request_id"), {})
        if "enter" in r:
            worst_requests.append({"request_id": f.get("request_id"), "generation": f.get("generation"),
                                   "raster_us": f["elapsed_us"], "enter_to_raster_us": t-r["enter"],
                                   "scene_timing": f.get("scene_timing")})
    if name == "still_submit":
        submitted[aid] = t
    if name == "decoder_start" and aid in submitted:
        metrics["still_queue"].append(t - submitted[aid])
        submitted[(aid, "start")] = t
    if name == "decoder_end":
        d = f["detail"]
        if (aid, "start") in submitted:
            elapsed = t - submitted[(aid, "start")]
            stages = d.get("stages_from_decoder_start", [])
            labels = {s["stage"] for s in stages}
            kind = "memo" if "memo_hit" in labels else "rebuild" if "window_build_begin" in labels else "seek" if "seek_begin" in labels else "reuse" if "window_reuse" in labels else "other"
            metrics["provider_" + kind].append(elapsed)
            for begin, end in [("seek_begin", "seek_end"), ("preroll_begin", "preroll_end"), ("window_build_begin", "window_build_end"), ("initial_seek_begin", "initial_seek_end")]:
                starts = [s["elapsed_us"] for s in stages if s["stage"] == begin]
                ends = [s["elapsed_us"] for s in stages if s["stage"] == end]
                metrics[begin].extend(b - a for a, b in zip(starts, ends) if b >= a)
            available = [s["elapsed_us"] for s in stages if s["stage"] == "frame_available"]
            built = [s["elapsed_us"] for s in stages if s["stage"] == "window_build_end"]
            if available and built:
                metrics["post_build_to_frame_available"].append(max(0, available[-1] - built[-1]))
        if d.get("original_error"):
            failures.append({"acquisition_id": aid, "request_id": f["request_id"], "source_ms": f["source_ms"], "cancelled": f["cancelled"], "detail": d})
    if name == "live_present":
        metrics["live_present_cpu_submit"].append(f["elapsed_us"])
        generation, index = f.get("generation"), f.get("frame_index")
        if generation in last_live and index > last_live[generation] + 1:
            live_index_gaps += index - last_live[generation] - 1
        last_live[generation] = index
        if f.get("audio_drift_valid") and f.get("audio_clock_master"):
            drift.append(f["audio_drift_us"])

def summary(values):
    v = sorted(values)
    if not v:
        return {}
    return {"count": len(v), "p50": v[math.ceil(len(v)*.50)-1], "p95": v[math.ceil(len(v)*.95)-1], "p99": v[math.ceil(len(v)*.99)-1], "max": v[-1]}

print(json.dumps({"events": counts, "metrics_us": {k: summary(v) for k,v in metrics.items()},
                  "audio_drift_us": summary(drift), "absolute_audio_drift_us": summary([abs(x) for x in drift]),
                  "live_frame_index_gaps_within_generation": live_index_gaps,
                  "worst_raster_requests": sorted(worst_requests, key=lambda x: x["raster_us"], reverse=True)[:5],
                  "failures": failures}, indent=2))
