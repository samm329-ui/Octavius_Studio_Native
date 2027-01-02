"""Summarize an isolated desktop A/B capture without treating missing clocks as zero."""
import argparse
import json
from pathlib import Path


def summarize(folder, reader):
    def rows(suffix):
        return [json.loads(line) for line in (folder / f"{reader}-{suffix}.jsonl").read_text().splitlines()]

    playback = rows("playback")
    samples = [row for row in playback if row["event"] == "sample"]
    tree = rows("tree")
    if not samples or not tree:
        raise ValueError(f"{reader}: missing samples")
    modules = json.loads((folder / f"{reader}-modules.json").read_text())
    log = (folder / f"{reader}-app.log").read_text(errors="replace")

    def maximum(key, valid=None):
        return max((r["perf"][key] for r in samples
                    if key in r["perf"] and (valid is None or r["perf"].get(valid))), default=None)

    previous = {}
    cpu = 0.0
    for index, sample in enumerate(tree):
        for member in sample["members"]:
            key = (member["pid"], member["created"])
            value = member["cpu_seconds"]
            if key in previous:
                cpu += max(0, value - previous[key])
            elif index:
                cpu += value
            previous[key] = value
    first = next((r["observed_ms"] for r in playback if r["event"] == "first_new_frame"), None)
    return {
        "samples": len(samples), "first_new_frame_ms": first,
        "first_playhead_ms": samples[0]["transport"]["playhead_ms"],
        "last_playhead_ms": samples[-1]["transport"]["playhead_ms"],
        "peak_tree_private_bytes": max(r["private_sum_bytes"] for r in tree),
        "sampled_tree_cpu_seconds": round(cpu, 2),
        "device_underrun_frames": maximum("audio.output_underrun_frames"),
        "first_nonzero_ns": maximum("audio.first_nonzero_ns", "audio.first_nonzero_valid"),
        "valid_audio_clock_samples": sum(bool(r["perf"].get("audio.clock_valid")) for r in samples),
        "valid_drift_samples": sum(bool(r["perf"].get("av.drift_valid")) for r in samples),
        "max_valid_drift_us": maximum("av.drift_abs_us", "av.drift_valid"),
        "ready_windows_last": samples[-1]["perf"].get("audio.win_ready"),
        "render_underruns_last": samples[-1]["perf"].get("diag.render_underrun_total"),
        "preview_fps_last": samples[-1]["perf"].get("preview.achieved_fps_milli", 0) / 1000,
        "graph_warnings": log.count('"event":"glib_warning"'),
        "graph_creations": log.count('"event":"graph_created"'),
        "module_sampling_errors": len(modules["sampling_errors"]),
        "shell_libav_seen": any(name == "octavius-tauri-shell.exe" and "gstlibav.dll" in path.lower()
                                for name, path in modules["sampled_modules"]),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    result = {reader: summarize(args.folder, reader) for reader in ("legacy", "gstreamer")}
    output = json.dumps(result, indent=2)
    (args.folder / "summary.json").write_text(output, encoding="utf-8")
    print(output)


if __name__ == "__main__":
    main()
