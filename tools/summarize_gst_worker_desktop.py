"""Summarize worker recovery and endpoint observations from isolated runs."""
import argparse
from collections import Counter
import json
from pathlib import Path


def summarize(folder):
    result = {}
    for reader in ("legacy", "gstreamer"):
        log = (folder / f"{reader}-app.log").read_text(encoding="utf-8", errors="replace")
        decoder = json.JSONDecoder()
        events = []
        pos = 0
        while (pos := log.find('{"gst_worker":', pos)) >= 0:
            try:
                event, end = decoder.raw_decode(log, pos)
                events.append(event)
                pos = end
            except ValueError:
                pos += 1
        playback = [json.loads(line) for line in
                    (folder / f"{reader}-playback.jsonl").read_text(encoding="utf-8").splitlines()]
        counts = Counter(row["event"] for row in playback)
        entry = {"worker_events": dict(Counter(e["gst_worker"] for e in events)),
                 "completed_after_retry": sum(e["gst_worker"] == "completed" and e.get("attempt") == 1 for e in events),
                 "discard_reasons": dict(Counter(e.get("reason", "") for e in events
                                                  if e["gst_worker"] == "discarded")),
                 "active_seeks": counts["active_seek"], "volume_edits": counts["active_volume_edit"]}
        tree = [json.loads(line) for line in
                (folder / f"{reader}-tree.jsonl").read_text(encoding="utf-8").splitlines()]
        previous, cpu = {}, Counter()
        for index, sample in enumerate(tree):
            phase = "first_15s" if sample["elapsed_ms"] < 15000 else "after_15s"
            for member in sample["members"]:
                key = (member["pid"], member["created"])
                value = member["cpu_seconds"]
                delta = max(0, value - previous.get(key, value if index == 0 else 0))
                previous[key] = value
                name = member["name"].lower()
                group = ("worker" if name == "octavius-gst-audio-worker.exe" else
                         "shell" if name == "octavius-tauri-shell.exe" else
                         "webview" if name == "msedgewebview2.exe" else "other")
                cpu[f"{phase}/{group}"] += delta
        entry["sampled_cpu_seconds"] = {k: round(v, 3) for k, v in sorted(cpu.items())}
        for stage, field in (("started", "setup_ms"), ("completed", "request_ms")):
            values = sorted(e[field] for e in events if e["gst_worker"] == stage and field in e)
            if values:
                entry[f"{stage}_{field}"] = {"count": len(values), "p50": round(values[len(values)//2], 2),
                                             "max": round(values[-1], 2)}
        loopback = folder / f"{reader}-loopback.jsonl"
        if loopback.exists():
            packets = [row for line in loopback.read_text(encoding="utf-8").splitlines()
                       if (row := json.loads(line)).get("event") == "packet"]
            entry["endpoint_packets"] = len(packets)
            entry["endpoint_discontinuities"] = sum(bool(row.get("discontinuity")) for row in packets)
        result[reader] = entry
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    output = json.dumps(summarize(args.folder), indent=2)
    (args.folder / "worker-summary.json").write_text(output, encoding="utf-8")
    print(output)
