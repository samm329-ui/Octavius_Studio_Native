"""Exercise AAC negotiation and repeated seeks with independent Windows encoders.

FFmpeg's native AAC and Windows Media Foundation AAC encoders produce fixtures
only. The decoder under test remains the approved GStreamer reader.
"""
import argparse
from array import array
import json
from pathlib import Path
import queue
import struct
import subprocess
import tempfile

from qualify_gst_channel_layouts import compare_reference, fixture
from qualify_persistent_gst_worker import Supervisor, runtime_env


def main():
    parser = argparse.ArgumentParser()
    for name in ("worker", "runtime", "ffmpeg", "ffprobe", "output"):
        parser.add_argument("--" + name, required=True, type=Path)
    parser.add_argument("--source-dir", type=Path, help="Optional real AAC files")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    results = []
    with tempfile.TemporaryDirectory(prefix="octavius-aac-matrix-") as tmp:
        root = Path(tmp)
        cases = []
        for layout, channels, mask in (("5.1", 6, 0x3f), ("5.1(side)", 6, 0x60f),
                                       ("6.0", 6, 0x707), ("stereo", 2, 3)):
            wav = root / (layout + ".wav")
            fixture(wav, channels, mask)
            for encoder in ("aac", "aac_mf"):
                name = layout + "-" + encoder
                encoded = root / (name + ".m4a")
                cmd = [str(args.ffmpeg.resolve()), "-v", "error", "-y", "-i", str(wav),
                       "-c:a", encoder, "-b:a", "512k" if channels == 6 else "192k", str(encoded)]
                proc = subprocess.run(cmd, capture_output=True, text=True)
                if proc.returncode:
                    results.append({"case": name, "encode_error": proc.stderr[-2000:]})
                    continue
                cases.append((name, encoded))
        if args.source_dir:
            cases.extend((p.name, p.resolve()) for p in sorted(args.source_dir.iterdir())
                         if p.suffix.lower() in (".m4a", ".aac", ".mp4"))
        if not cases:
            raise RuntimeError("no encoded fixtures")
        # One process exercises repeated seeks and changes of source format.
        trace = args.output / "aac-worker-trace.log"
        env = runtime_env(args.runtime.resolve(), root / "registry.bin")
        env["OCTAVIUS_GST_AUDIO_DIAGNOSTICS"] = "1"
        with trace.open("wb") as log:
            worker = Supervisor(args.worker.resolve(), env, log)
            try:
                for name, path in cases + cases[:1]:
                    probe = json.loads(subprocess.check_output([
                        str(args.ffprobe.resolve()), "-v", "error", "-show_entries",
                        "stream=codec_name,channels,channel_layout,sample_rate",
                        "-of", "json", str(path)]))["streams"]
                    case = {"case": name, "streams": probe, "seeks": []}
                    generation_before = worker.generation
                    for start in (125, 600, 125):
                        try:
                            header, raw = worker.request(path, start, start + 125)
                        except (EOFError, OSError, RuntimeError, queue.Empty) as error:
                            case["seeks"].append({"requested_ms": start, "ok": False,
                                                  "transport_error": repr(error),
                                                  "worker_exit": worker.last_natural_exit})
                            worker.restart()
                            continue
                        row = {"requested_ms": start, **header}
                        if header.get("ok"):
                            pcm = array("f")
                            pcm.frombytes(raw)
                            compare_reference(row, pcm, path, args.ffmpeg)
                        case["seeks"].append(row)
                    seeks = case["seeks"]
                    stable = worker.generation == generation_before
                    supported = all(s.get("ok") and s.get("channel_matches") and
                        all(m["reference_channel"] == i and m["correlation"] >= 0.995
                            for i, m in enumerate(s["channel_matches"])) for s in seeks)
                    rejected = all(not s.get("ok") and
                        any(term in str(s.get("error", "")).lower()
                            for term in ("unqualified", "unsupported")) for s in seeks)
                    case["qualification"] = {
                        "worker_reused": stable,
                        "result": ("mapped" if stable and supported else
                                   "explicitly_rejected" if stable and rejected else "unqualified"),
                        "requested_layout": name.rsplit("-", 1)[0]
                            if name.endswith(("-aac", "-aac_mf")) else None,
                        "reported_layout": probe[0].get("channel_layout") if probe else None,
                    }
                    results.append(case)
                worker.close(graceful=True)
            finally:
                worker.close()
    events = []
    for line in trace.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith('{"gst_audio_trace":'):
            events.append(json.loads(line)["gst_audio_trace"])
    summary = {"cases": results, "diagnostics": {
        "factories": sorted({e["factory"] for e in events if e["event"] == "element" and e["factory"]}),
        "raw_pad_caps": sorted({e["caps"] for e in events if e["event"] == "pad"}),
        "decoder_caps": [e for e in events if e["event"] == "decoder_caps"],
        "warnings": [e for e in events if e["event"] == "glib_warning"],
    }, "scope": "Generated fixtures unless --source-dir is supplied. Encoders may normalize layouts."}
    (args.output / "aac-matrix.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(f"Recorded {len(results)} cases in {args.output}")


if __name__ == "__main__":
    main()
