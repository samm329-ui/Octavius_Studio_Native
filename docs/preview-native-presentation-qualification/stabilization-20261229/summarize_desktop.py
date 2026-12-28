"""Summarize opt-in production JSONL events without treating spans as additive."""
import collections
import json
import math
import sys
from pathlib import Path


def stats(values):
    values = sorted(values)
    if not values:
        return None
    def p(f):
        return round(values[max(0, math.ceil(len(values) * f) - 1)] / 1000, 3)
    return {"n": len(values), "p50_ms": p(.5), "p95_ms": p(.95), "max_ms": p(1)}


rows = [json.loads(line) for line in Path(sys.argv[1]).read_text(encoding="utf-8-sig").splitlines() if line.strip()]
groups = collections.defaultdict(list)
audio = []
for row in rows:
    event, fields = row["event"], row.get("fields", {})
    for name, field in [("scheduler_start", "queue_wait_us"), ("scheduler_complete", "execution_us"),
                        ("snapshot_ready", "snapshot_us"), ("raster_complete", "elapsed_us"),
                        ("still_present", "elapsed_us"), ("live_present", "elapsed_us")]:
        if event == name and isinstance(fields.get(field), (int, float)):
            groups[name].append(fields[field])
    if event == "decoder_end":
        stages = (fields.get("detail") or {}).get("stages_from_decoder_start", [])
        marks = {x["stage"]: x["elapsed_us"] for x in stages}
        for label, start, end in [("build", "window_build_begin", "window_build_end"),
                                  ("seek", "seek_begin", "seek_end"),
                                  ("preroll", "preroll_pull_begin", "preroll_pull_end")]:
            if start in marks and end in marks and marks[end] >= marks[start]:
                groups["decoder_" + label].append(marks[end] - marks[start])
    if event == "audio_session_sample":
        audio.append(fields)

print(json.dumps({"events": dict(collections.Counter(r["event"] for r in rows)),
                  "wall_spans": {k: stats(v) for k, v in sorted(groups.items())},
                  "audio": {"samples": len(audio),
                            "max_underrun_frames": max((a["underrun_frames"] for a in audio), default=None),
                            "capacities": sorted({a["capacity"] for a in audio}),
                            "last_underrun": next((a["last_underrun"] for a in reversed(audio) if a.get("last_underrun")), None)}}, indent=2))
