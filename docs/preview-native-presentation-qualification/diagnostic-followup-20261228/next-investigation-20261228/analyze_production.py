"""Summarize opt-in traces and paired capture clocks. Durations are wall-clock spans."""
import csv
import json
import math
import re
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def stats_us(values):
    a = sorted(values)
    if not a:
        return {"n": 0}
    return {"n": len(a), **{f"p{p}_ms": round(a[math.ceil(len(a)*p/100)-1]/1000, 3)
                             for p in (50, 95, 99)}, "max_ms": round(a[-1]/1000, 3)}


def read_trace(name):
    return [json.loads(line) for line in (ROOT / name).read_text(encoding="utf-8-sig").splitlines()]


def summarize_trace(name):
    rows = read_trace(name)
    by = defaultdict(list)
    for row in rows:
        by[row["event"]].append(row)
    spans = defaultdict(list)
    requests = {}
    for event in ("request_admitted", "render_begin", "snapshot_ready", "raster_complete", "still_present"):
        for r in by[event]:
            f = r["fields"]
            key = (f.get("request_id"), f.get("generation"), f.get("revision"))
            requests.setdefault(key, {})[event] = f
    for r in by["decoder_end"]:
        f = r["fields"]
        key = (f.get("parent_render_request_id"), f.get("generation"), f.get("revision"))
        requests.setdefault(key, {}).setdefault("decoders", []).append(f)
        d = f.get("detail") or {}
        if not isinstance(d, dict):
            continue
        stages = {s["stage"]: s for s in d.get("stages_from_decoder_start", [])}
        for label, start, end in [
            ("build_inclusive", "window_build_begin", "window_build_end"),
            ("preroll_inclusive", "preroll_begin", "preroll_end"),
            ("state_paused", "state_paused_begin", "state_paused_end"),
            ("preroll_pull", "preroll_pull_begin", "preroll_pull_end"),
            ("initial_seek_call", "initial_seek_call_begin", "initial_seek_call_end"),
            ("initial_seek_state", "initial_seek_state_begin", "initial_seek_state_end"),
            ("reuse_seek", "seek_begin", "seek_end"),
        ]:
            if start in stages and end in stages:
                spans[label].append(stages[end]["elapsed_us"] - stages[start]["elapsed_us"])
        m = re.search(r"sleep_us=(\d+)", (stages.get("queue_poll_summary") or {}).get("detail") or "")
        if m:
            spans["queue_poll_sleep"].append(int(m[1]))
        if "frame_available" in stages:
            spans["decoder_to_frame"].append(stages["frame_available"]["elapsed_us"])
    for r in by["raster_complete"]:
        f = r["fields"]
        spans["raster_total"].append(f["elapsed_us"])
        for k, v in (f.get("scene_timing") or {}).items():
            if k.endswith("_us") and isinstance(v, (int, float)):
                spans["scene_" + k].append(v)
    for r in by["still_present"]:
        spans["still_present"].append(r["fields"]["elapsed_us"])
    for r in by["scheduler_start"]:
        spans["queue_wait"].append(r["fields"]["queue_wait_us"])
    for r in by["scheduler_complete"]:
        spans["scheduler_execution"].append(r["fields"]["execution_us"])
    live = by["live_present"]
    for r in live:
        spans["live_present"].append(r["fields"]["elapsed_us"])
        spans["live_publication_age"].append(r["fields"]["publication_age_us"])
    valid = [r["fields"]["audio_drift_us"] for r in live if r["fields"].get("audio_drift_valid")]
    result = {
        "event_counts": dict(Counter(r["event"] for r in rows)),
        "max_dropped_events": max((r.get("dropped_events", 0) for r in rows), default=0),
        "wall_spans": {k: stats_us(v) for k, v in spans.items()},
        "live_outcomes": dict(Counter(r["fields"]["outcome"] for r in live)),
        "live_frame_index_range": [min((r["fields"]["frame_index"] for r in live), default=None),
                                   max((r["fields"]["frame_index"] for r in live), default=None)],
        "valid_audio_drift_samples": len(valid),
        "audio_drift_abs": stats_us([abs(x) for x in valid]),
        "requests": [{"identity": list(k), **v} for k, v in requests.items()],
    }
    return result


def pulse_starts(name, time_key, value_key, threshold):
    with (ROOT / name).open(newline="") as f:
        rows = list(csv.DictReader(f))
    hits = [int(r[time_key]) for r in rows if float(r[value_key]) > threshold]
    groups = []
    for t in hits:
        if not groups or t - groups[-1][-1] > 400_000:
            groups.append([])
        groups[-1].append(t)
    return [g[0] for g in groups], len(rows)


def gpu_summary(name):
    text = (ROOT / name).read_text(encoding="utf-8-sig", errors="replace")
    fences = re.findall(r"\[PREVIEW-GPU-FENCE\] id=(\d+) submit_us=(\d+) observed_complete_us=(\d+)", text)
    present = re.findall(r"\[PREVIEW-GPU-PRESENT\] id=(\d+) cpu_present_return_us=(\d+)", text)
    return {"fence_submit_cpu": stats_us([int(x[1]) for x in fences]),
            "submit_to_callback_observed": stats_us([int(x[2]) for x in fences]),
            "present_return_cpu": stats_us([int(x[1]) for x in present])}


audio, na = pulse_starts("audio-qpc.csv", "capture_qpc_us", "rms", .02)
video, nv = pulse_starts("screen-qpc.csv", "read_qpc_us", "mean_luma", 150)
# The first pulse in each series is paired by order. Periodic signals make
# absolute alignment ambiguous without an independent start marker.
offsets = [v-a for a, v in zip(audio, video) if abs(v-a) < 500_000]
out = {
    "desktop_scrub": summarize_trace("desktop-scrub-trace.jsonl"),
    "long_desktop": summarize_trace("long-desktop-trace.jsonl"),
    "gpu_scrub": gpu_summary("desktop-stderr.txt"),
    "gpu_long": gpu_summary("long-desktop-stderr.txt"),
    "av_capture": {"audio_rows": na, "screen_rows": nv, "audio_pulse_count": len(audio),
        "screen_pulse_count": len(video), "audio_pulse_span_s": (audio[-1]-audio[0])/1e6 if audio else None,
        "screen_pulse_span_s": (video[-1]-video[0])/1e6 if video else None,
        "screen_arrival_minus_audio_capture_signed_us_by_order": [v-a for a, v in zip(audio, video)],
        "absolute_offset": stats_us([abs(x) for x in offsets]),
        "warning": "Periodic pairing is ambiguous; screen is read-arrival, not scanout. Audio capture stops early."},
}
(ROOT / "production-summary.json").write_text(json.dumps(out, indent=2), encoding="utf-8")
