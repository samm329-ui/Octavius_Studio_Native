"""Correlate opt-in Windows QPC pipeline traces without assuming causation."""
import argparse
from bisect import bisect_left
from collections import defaultdict, deque
import json
from pathlib import Path
import statistics


def records(path):
    decoder = json.JSONDecoder()
    with path.open(encoding="utf-8", errors="replace") as stream:
        for line in stream:
            pos = 0
            while (pos := line.find("{", pos)) >= 0:
                try:
                    value, end = decoder.raw_decode(line, pos)
                    if isinstance(value, dict):
                        yield value
                    pos = end
                except ValueError:
                    pos += 1

def stats(values):
    if not values:
        return {"count": 0}
    values = sorted(values)
    return {"count": len(values), "p50_ms": round(statistics.median(values), 3),
            "p95_ms": round(values[min(len(values)-1, int(len(values)*.95))], 3),
            "max_ms": round(values[-1], 3)}


def summarize(app, previews, pipeline_files=()):
    events = [r for path in (list(pipeline_files) or [app]) for r in records(path)
              if r.get("pipeline_trace") == 1 and isinstance(r.get("qpc_us"), int)
              and isinstance(r.get("event"), str) and isinstance(r.get("fields"), dict)]
    preview = [r for path in previews for r in records(path) if isinstance(r.get("qpc_us"), int)]
    events.sort(key=lambda r: r["qpc_us"])
    preview.sort(key=lambda r: r["qpc_us"])
    requests = defaultdict(dict)
    contexts = {}
    for row in events:
        fields = row["fields"]
        if "id" in fields:
            key = (fields["id"], fields["generation"])
            requests[key][row["event"]] = row["qpc_us"]
            if row["event"] == "audio_request_submit":
                contexts[key] = fields.get("context")
    decode = []
    latency = defaultdict(list)
    for req in requests.values():
        for a, b, label in [("audio_request_submit","worker_accept","submit_to_accept"),
                            ("decode_start","decode_end","decode"),
                            ("decode_end","shared_memory_published","publish"),
                            ("shared_memory_published","audio_request_received","publish_to_receive")]:
            if a in req and b in req and req[b] >= req[a]:
                latency[label].append((req[b]-req[a])/1000)
        if "decode_start" in req and "decode_end" in req:
            decode.append((req["decode_start"], req["decode_end"]))
    merged = []
    for a, b in sorted(decode):
        if merged and a <= merged[-1][1]:
            merged[-1][1] = max(b, merged[-1][1])
        else:
            merged.append([a,b])
    pending_windows = {}
    unmatched_adoptions = 0
    for row in events:
        if row["event"] in ("audio_window_published", "audio_window_adopted"):
            f = row["fields"]
            key = tuple(f.get(k) for k in ("clip", "window", "revision", "seek_serial", "generation"))
            if row["event"] == "audio_window_published":
                pending_windows[key] = row["qpc_us"]
            else:
                start = pending_windows.pop(key, None)
                if start is not None and row["qpc_us"] >= start:
                    latency["window_publish_to_adoption"].append((row["qpc_us"]-start)/1000)
                else:
                    unmatched_adoptions += 1
    scheduled = defaultdict(deque)
    completed = {}
    render_observations = []
    presented_times = []
    render_times, present_times = [], []
    underruns = []
    for row in preview:
        f, event, t = row.get("fields", {}), row.get("event"), row["qpc_us"]
        key = (f.get("generation"), f.get("revision"), f.get("frame_index"))
        if event == "render_scheduled":
            scheduled[key].append(t)
        elif event == "live_render":
            timing = f.get("scene_timing", {})
            render_observations.append((t, {k:timing.get(k) for k in
                ("frame_total_us","decode_us","effects_us","composite_us","submit_us")}))
            if scheduled[key]:
                start = scheduled[key].popleft()
                if t >= start:
                    render_times.append((t-start)/1000)
            completed[key] = t
        elif event == "live_present":
            start_us = f.get("present_start_us", 0)
            observed_start = t - max(0, row.get("mono_us", 0)-start_us) if start_us else t
            if key in completed and observed_start >= completed[key]:
                present_times.append((observed_start-completed[key])/1000)
            if f.get("outcome") == "Ok(Presented)":
                presented_times.append(t)
        elif event == "render_live_underrun":
            underruns.append((t, f.get("count", 1)))
    start = preview[0]["qpc_us"] if preview else 0
    end = preview[-1]["qpc_us"] if preview else 0
    overlap = sum(max(0, min(b,end)-max(a,start)) for a,b in merged)
    inside = [(t,n) for t,n in underruns if any(a <= t <= b for a,b in merged)]
    bursts = []
    for t, n in underruns:
        if bursts and t-bursts[-1][1] <= 100_000:
            bursts[-1][1] = t
            bursts[-1][2] += n
        else:
            bursts.append([t,t,n])
    burst_starts_inside = sum(any(a <= t <= b for a,b in merged) for t,_,_ in bursts)
    render_clock = [t for t,_ in render_observations]
    burst_context = []
    for a,b,n in bursts:
        idx = bisect_left(render_clock, a)
        neighbors = render_observations[max(0,idx-1):min(len(render_clock),idx+1)]
        overlapping = []
        for key, req in requests.items():
            x, y = req.get("decode_start"), req.get("decode_end")
            if x is not None and y is not None and x <= b and y >= a:
                overlapping.append({"id":key[0],"generation":key[1],"context":contexts.get(key),
                    "decode_ms":round((y-x)/1000,3),"relative_start_ms":round((x-a)/1000,3)})
        burst_context.append({"qpc_start_us":a,"duration_ms":round((b-a)/1000,3),"frames":n,
            "decode_active_at_start":any(x <= a <= y for x,y in merged),
            "overlapping_requests":overlapping,
            "nearby_completed_renders":[{"relative_ms":round((t-a)/1000,3),**v} for t,v in neighbors]})
    present_gaps = [(b-a)/1000 for a,b in zip(presented_times,presented_times[1:])]
    return {"pipeline_events": len(events), "preview_events": len(preview),
            "request_count":len(requests), "request_latency":{k:stats(v) for k,v in latency.items()},
            "render_scheduled_to_return_observed":stats(render_times),
            "render_return_to_present_call_observed":stats(present_times),
            "preview_observation_seconds":round((end-start)/1e6,3),
            "decode_overlap_fraction":round(overlap/(end-start),4) if end>start else None,
            "underrun_events":len(underruns), "underrun_frames":sum(n for _,n in underruns),
            "underrun_events_during_decode":len(inside),
            "underrun_frames_during_decode":sum(n for _,n in inside),
            "underrun_bursts_100ms":len(bursts), "burst_starts_during_decode":burst_starts_inside,
            "burst_context":burst_context, "native_present_observation_gaps":stats(present_gaps),
            "native_present_gaps_over_100ms":sum(g>100 for g in present_gaps),
            "unmatched_window_adoptions":unmatched_adoptions,
            "decode_failures":sum(r["event"]=="decode_end" and r["fields"].get("ok") is False for r in events),
            "max_dropped_events_reported":max((r.get("dropped_events",0) for r in preview),default=0),
            "event_counts":dict(__import__("collections").Counter(r["event"] for r in events)),
            "unmatched_render_schedules":sum(map(len,scheduled.values())),
            "limitations":["Temporal overlap does not establish causation.",
                           "Render matching uses generation/revision/frame and can be ambiguous on repeated frames.",
                           "Presentation events observe the native present call, not physical display scanout.",
                           "Only traced decode intervals are counted. Missing or dropped events can bias results."]}


def main():
    p=argparse.ArgumentParser()
    p.add_argument("folder",type=Path)
    p.add_argument("--output",type=Path,required=True)
    args=p.parse_args()
    result={}
    for reader in ("legacy","gstreamer"):
        app=args.folder/(reader+"-app.log")
        if app.exists():
            tree=args.folder/(reader+"-tree.jsonl")
            pids=set()
            all_pids=set()
            if tree.exists():
                for row in records(tree):
                    all_pids.update(m["pid"] for m in row.get("members", []))
                    pids.update(m["pid"] for m in row.get("members", [])
                                if m.get("name", "").lower()=="octavius-tauri-shell.exe")
            previews=[p for p in sorted(args.folder.glob("octavius-preview-diagnostic-*.jsonl"))
                      if any(p.name.startswith(f"octavius-preview-diagnostic-{pid}.") for pid in pids)]
            pipeline_files=[p for p in args.folder.glob("pipeline-*.jsonl")
                            if p.stem.removeprefix("pipeline-").isdigit()
                            and int(p.stem.removeprefix("pipeline-")) in all_pids]
            result[reader]=summarize(app, previews, pipeline_files)
    args.output.write_text(json.dumps(result,indent=2),encoding="utf-8")


if __name__ == "__main__":
    main()
