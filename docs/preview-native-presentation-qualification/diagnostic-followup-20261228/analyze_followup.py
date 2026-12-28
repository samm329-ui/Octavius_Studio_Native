"""Analyze production JSONL without treating CPU submission as display completion."""
import argparse
import csv
import json
import math
from collections import Counter, defaultdict
from pathlib import Path


def stats(values):
    v = sorted(x for x in values if isinstance(x, (int, float)))
    if not v:
        return {"count": 0}
    return dict(count=len(v), p50=v[math.ceil(.5*len(v))-1],
                p95=v[math.ceil(.95*len(v))-1], p99=v[math.ceil(.99*len(v))-1], max=v[-1])


def write_csv(path, rows):
    keys = list(dict.fromkeys(k for row in rows for k in row))
    with path.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=keys)
        w.writeheader()
        w.writerows(rows)


def analyze(source, out):
    events = [json.loads(s) for s in source.read_text(encoding="utf-8-sig").splitlines() if s.strip()]
    requests, by_epoch, acquisitions = {}, {}, {}
    live, gaps, last = [], [], {}
    cancellations = []
    for e in events:
        n, f, t = e["event"], e.get("fields", {}), e["mono_us"]
        rid = f.get("request_id")
        gen = f.get("generation")
        if n == "ipc_enter":
            requests[rid] = {"parent_render_request_id": rid, "timeline_ms": f.get("timeline_ms"),
                             "reason": f.get("reason"), "enter_us": t}
        if n == "request_admitted" and rid in requests:
            r = requests[rid]
            r.update(generation=gen, revision=f.get("revision"), admission_us=t-r["enter_us"])
            by_epoch[(gen, f.get("revision"))] = rid
        if n in ("scheduler_enqueue", "scheduler_start", "scheduler_complete", "scheduler_cancel_requested"):
            job = f.get("job_id")
            if job in requests:
                r = requests[job]
                if n == "scheduler_start":
                    r["scheduler_queue_us"] = f.get("queue_wait_us")
                elif n == "scheduler_complete":
                    r["scheduler_cancelled"] = f.get("cancelled")
                    r["scheduler_execution_us"] = f.get("execution_us")
            if n == "scheduler_cancel_requested":
                cancellations.append(dict(event=n, mono_us=t, **f))
        if n == "cancel_checkpoint":
            cancellations.append(dict(event=n, mono_us=t, **f))
        if n.startswith(("peek_", "decoder_", "still_")) or n == "cancel_requested":
            aid = f.get("acquisition_id")
            if aid is not None:
                a = acquisitions.setdefault(aid, {"acquisition_id": aid})
                a.update(generation=gen, revision=f.get("revision"),
                         still_request_id=f.get("still_request_id", rid),
                         source_ms=f.get("source_ms"), source_fingerprint=f.get("source_fingerprint"))
                parent = f.get("parent_render_request_id")
                if parent is not None:
                    a.update(parent_render_request_id=parent, correlation="explicit")
                elif (gen, f.get("revision")) in by_epoch:
                    a.update(parent_render_request_id=by_epoch[(gen, f.get("revision"))],
                             correlation="inferred_by_epoch")
                if n in ("still_submit", "decoder_start", "decoder_end", "still_wait_complete"):
                    a[n+"_us"] = t
                if n == "decoder_end":
                    d = f.get("detail") or {}
                    stages = d.get("stages_from_decoder_start") or []
                    labels = [s["stage"] for s in stages]
                    kind = ("memo" if "memo_hit" in labels else "rebuild" if "window_build_begin" in labels
                            else "seek" if "seek_begin" in labels else "reuse" if "window_reuse" in labels else "other")
                    a.update(operation=kind, pts_ms=d.get("pts_ms"), error=d.get("original_error"),
                             epoch_current=d.get("epoch_current"), cancelled=f.get("cancelled"))
                    if "decoder_start_us" in a:
                        a["decode_total_us"] = t-a["decoder_start_us"]
                    for begin, end in (("window_build_begin","window_build_end"), ("preroll_begin","preroll_end"),
                                       ("initial_seek_begin","initial_seek_end"), ("seek_begin","seek_end")):
                        x = next((s["elapsed_us"] for s in stages if s["stage"] == begin), None)
                        y = next((s["elapsed_us"] for s in stages if s["stage"] == end), None)
                        if x is not None and y is not None:
                            a[begin.replace("_begin", "_us")] = y-x
                    if "frame_available" in labels:
                        a["frame_available_from_start_us"] = next(s["elapsed_us"] for s in stages if s["stage"] == "frame_available")
        if n in ("snapshot_ready", "raster_complete", "still_present", "ipc_complete") and rid in requests:
            r = requests[rid]
            if n == "snapshot_ready":
                r["snapshot_us"] = f.get("snapshot_us")
            if n == "raster_complete":
                r["raster_us"] = f.get("elapsed_us")
                for k, v in (f.get("scene_timing") or {}).items():
                    r["scene_"+k] = v
            if n == "still_present":
                r.update(present_cpu_us=f.get("elapsed_us"), presentation=f.get("outcome"),
                         enter_to_present_ack_us=t-r["enter_us"])
            if n == "ipc_complete":
                r.update(ipc_round_trip_us=f.get("elapsed_us"), outcome=f.get("outcome"))
        if n == "live_present":
            row = dict(f, mono_us=t)
            key = (gen, f.get("revision"))
            if key in last:
                p = last[key]
                delta = f["frame_index"]-p["frame_index"]
                row.update(index_delta=delta, wall_delta_us=t-p["mono_us"],
                           timeline_delta_us=f["timeline_us"]-p["timeline_us"])
                for counter in ("ring_published_total", "ring_dropped_total"):
                    if counter in f and counter in p:
                        row[counter+"_delta"] = f[counter]-p[counter]
                if delta > 1:
                    gaps.append(dict(row, missing_indices=delta-1))
            last[key] = row
            live.append(row)
    for a in acquisitions.values():
        if "decoder_start_us" in a and "still_submit_us" in a:
            a["queue_us"] = a["decoder_start_us"]-a["still_submit_us"]
    req = list(requests.values())
    acq = list(acquisitions.values())
    out.mkdir(parents=True, exist_ok=True)
    write_csv(out/"requests.csv", req)
    write_csv(out/"acquisitions.csv", acq)
    write_csv(out/"live.csv", live)
    write_csv(out/"index-gaps.csv", gaps)
    write_csv(out/"cancellations.csv", cancellations)
    summary = {
        "event_counts": dict(Counter(e["event"] for e in events)),
        "request_us": {k: stats([r.get(k) for r in req]) for k in
                       ("admission_us","scheduler_queue_us","snapshot_us","raster_us","scene_decode_us","scene_eval_us",
                        "scene_composite_us","scene_upload_us","scene_alloc_us","present_cpu_us",
                        "enter_to_present_ack_us","ipc_round_trip_us")},
        "acquisition_us_by_operation": {k: stats([a.get("decode_total_us") for a in acq if a.get("operation") == k])
                                         for k in sorted({a.get("operation","other") for a in acq})},
        "live": {"samples": len(live), "index_gaps": len(gaps),
                 "missing_indices_within_epoch": sum(g["missing_indices"] for g in gaps),
                 "cpu_submit_us": stats([r.get("elapsed_us") for r in live]),
                 "publication_age_us": stats([r.get("publication_age_us") for r in live]),
                 "wall_delta_us": stats([r.get("wall_delta_us") for r in live]),
                 "absolute_clock_drift_us": stats([abs(r["audio_drift_us"]) for r in live
                     if r.get("audio_drift_valid") and r.get("audio_clock_master")]),
                 "ring_dropped_total_max": max((r["ring_dropped_total"] for r in live if "ring_dropped_total" in r), default=None)},
        "limitations": ["Index gaps are not physical display drops.", "GPU stage counters are CPU-observed spans.",
                        "Old traces infer parent by epoch when no explicit parent is recorded."]
    }
    (out/"summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    return summary


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("trace", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    print(json.dumps(analyze(args.trace, args.output), indent=2))
