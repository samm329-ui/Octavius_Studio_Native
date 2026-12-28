"""Summarize the pre-change production decoder probe captured under GDB.

Stage values are cumulative microseconds. Spans are differences of paired
markers, and are not added to the enclosing build span.
"""
import collections
import json
import math
import sys
from pathlib import Path


def summary(values):
    values = sorted(values)
    def percentile(p):
        return values[max(0, math.ceil(len(values) * p) - 1)] / 1000
    return {"n": len(values), "p50_ms": percentile(.5),
            "p95_ms": percentile(.95), "max_ms": values[-1] / 1000}


groups = collections.defaultdict(list)
for line in Path(sys.argv[1]).read_text(encoding="utf-8-sig", errors="replace").splitlines():
    fields = line.split("\t")
    if len(fields) != 8 or fields[0] not in {"cold", "near", "far", "rebuild", "memo", "cancel_cold"}:
        continue
    mode, trial, target, elapsed, outcome, pts, cancelled, stages = fields
    groups[(mode, "total", outcome)].append(int(elapsed))
    markers = {}
    for stage in stages.split("|"):
        if "@" in stage:
            name, rest = stage.split("@", 1)
            try:
                markers[name] = int(rest.split(":", 1)[0])
            except ValueError:
                pass
    for name, begin, end in [
        ("window_build", "window_build_begin", "window_build_end"),
        ("paused_state", "state_paused_begin", "state_paused_end"),
        ("preroll_pull", "preroll_pull_begin", "preroll_pull_end"),
        ("initial_seek_call", "initial_seek_call_begin", "initial_seek_call_end"),
        ("seek", "seek_begin", "seek_end"),
        ("retire", "window_retire_begin", "window_retire_end"),
    ]:
        if begin in markers and end in markers and markers[end] >= markers[begin]:
            groups[(mode, name, outcome)].append(markers[end] - markers[begin])

print(json.dumps({" / ".join(key): summary(value) for key, value in sorted(groups.items())}, indent=2))
