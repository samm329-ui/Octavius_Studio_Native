"""Correlate render holds and WASAPI packet observations using wall-time anchors."""
import argparse
import bisect
import json
from pathlib import Path


def rows(path):
    with path.open(encoding="utf-8") as f:
        for line in f:
            if line.strip():
                yield json.loads(line)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("folder", type=Path)
    a = p.parse_args()
    result = {}
    for reader in ("legacy", "gstreamer"):
        tree = rows(a.folder / f"{reader}-tree.jsonl")
        pid = next(m["pid"] for row in tree for m in row["members"]
                   if m["name"].lower() == "octavius-tauri-shell.exe")
        events = list(rows(a.folder / f"octavius-preview-diagnostic-{pid}.jsonl"))
        anchor = next(e for e in events if e["event"] == "clock_anchor")
        holds = [(anchor["wall_ms"] + (e["mono_us"]-anchor["mono_us"])/1000, e["fields"])
                 for e in events if e["event"] == "render_live_underrun"]
        packets = [e for e in rows(a.folder / f"{reader}-loopback.jsonl")
                   if e["event"] == "packet" and "unix_ns" in e]
        times = [e["unix_ns"]/1e6 for e in packets]
        nearby = []
        for when, fields in holds:
            lo, hi = bisect.bisect_left(times, when-50), bisect.bisect_right(times, when+50)
            window = packets[lo:hi]
            covered = bool(times and times[0] <= when <= times[-1])
            nearby.append({"render": fields, "within_capture": covered, "packets_in_50ms": len(window),
                           "endpoint_discontinuities": sum(e["discontinuity"] for e in window),
                           "minimum_rms": min((e["rms"] for e in window), default=None)})
        result[reader] = {"render_hold_events": len(holds), "timestamped_packets": len(packets),
                          "endpoint_discontinuities": sum(e["discontinuity"] for e in packets),
                          "holds_within_capture": sum(e["within_capture"] for e in nearby),
                          "holds_with_nearby_discontinuity": sum(bool(e["endpoint_discontinuities"]) for e in nearby),
                          "holds": nearby,
                          "scope": "Wall-time correlation within 50 ms is approximate and does not prove audible dropout."}
    (a.folder / "correlation-summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
