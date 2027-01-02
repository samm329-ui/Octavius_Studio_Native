"""Qualify experimental Matroska AAC timing against local timestamp-aware PCM."""
import argparse
from array import array
import json
import math
from pathlib import Path
import subprocess
import tempfile
import time

from qualify_persistent_gst_worker import Supervisor, runtime_env


def command(args):
    return subprocess.check_output([str(arg) for arg in args], stderr=subprocess.PIPE)


def matroska_audio_tracks(path):
    """Read bounded EBML track metadata, including the explicit CodecDelay."""
    def vint(file, identifier=False):
        first = file.read(1)
        if not first or first[0] == 0:
            raise ValueError("invalid EBML integer")
        length = 9 - first[0].bit_length()
        tail = file.read(length - 1)
        if len(tail) != length - 1:
            raise ValueError("truncated EBML integer")
        value = first[0] if identifier else first[0] & ((1 << (8-length))-1)
        for b in tail:
            value = (value << 8) | b
        return value

    def elements(file, end):
        while file.tell() < end:
            key, size = vint(file, True), vint(file)
            begin = file.tell()
            if size > end - begin:
                raise ValueError("invalid EBML element size")
            yield key, begin, begin + size
            file.seek(begin + size)

    import io
    tracks = []
    with path.open("rb") as file:
        limit = min(path.stat().st_size, 16 * 1024 * 1024)
        while file.tell() < limit:
            key, size = vint(file, True), vint(file)
            if key == 0x18538067:
                break
            file.seek(size, 1)
        while file.tell() < limit:
            key, size = vint(file, True), vint(file)
            if key != 0x1654ae6b:
                file.seek(size, 1)
                continue
            if size > 2 * 1024 * 1024:
                raise ValueError("Tracks exceeds limit")
            data = io.BytesIO(file.read(size))
            for tag, begin, end in elements(data, size):
                if tag != 0xae:
                    continue
                data.seek(begin)
                fields = {}
                for field, start, stop in elements(data, end):
                    data.seek(start)
                    fields[field] = data.read(stop-start)
                if int.from_bytes(fields.get(0x83, b""), "big") == 2:
                    tracks.append({"number": int.from_bytes(fields.get(0xd7, b""), "big"),
                        "codec": fields.get(0x86, b"").decode("ascii", errors="replace"),
                        "codec_delay_ns": int.from_bytes(fields.get(0x56aa, b""), "big"),
                        "codec_private_hex": fields.get(0x63a2, b"").hex()})
            return tracks
    raise ValueError("Tracks not found within header limit")


def packet_summary(probe, path):
    data = json.loads(command([probe, "-v", "error", "-select_streams", "a:0",
                               "-show_streams", "-show_packets", "-of", "json", path]))
    stream, packets = data["streams"][0], data["packets"]
    jumps = []
    for before, after in zip(packets, packets[1:]):
        if "pts_time" in before and "pts_time" in after:
            if float(after["pts_time"]) - float(before["pts_time"]) > 0.1:
                jumps.append({"before": {k: before.get(k) for k in ("pts", "dts", "pts_time")},
                              "after": {k: after.get(k) for k in ("pts", "dts", "pts_time")}})
    return {"rate": int(stream["sample_rate"]), "channels": int(stream["channels"]),
            "matroska_audio_tracks": matroska_audio_tracks(path),
            "time_base": stream.get("time_base"), "initial_padding": stream.get("initial_padding"),
            "trailing_padding": stream.get("trailing_padding"),
            "first_packet": packets[0] if packets else None,
            "last_packet": packets[-1] if packets else None, "jumps": jumps}


def compare_window(raw, reference, rate, ms, duration_ms):
    actual = array("f")
    actual.frombytes(raw)
    start = round(ms * rate / 1000)
    expected = reference[start:start + len(actual)]
    if not actual or len(expected) != len(actual):
        return {"passed": False, "reason": "missing reference or output"}
    a = sum(x*x for x in actual)
    b = sum(x*x for x in expected)
    dot = sum(x*y for x, y in zip(actual, expected))
    corr = dot / math.sqrt(a*b) if a*b else None
    rms = math.sqrt(sum((x-y)**2 for x, y in zip(actual, expected)) / len(actual))
    lag = None
    if b / len(actual) >= 1e-6:
        candidates = [d for d in range(-4, 5) if start+d >= 0 and
                      start+d+len(actual) <= len(reference)]
        lag = min(candidates, key=lambda d: sum(
            (actual[i]-reference[start+d+i])**2 for i in range(0, len(actual), 37)))
    length_ok = abs(len(actual) - round(duration_ms * rate / 1000)) <= 2
    # Silence has no useful correlation. RMS still detects misplaced audio.
    passed = length_ok and rms <= 0.025 and (b / len(actual) < 1e-6 or (corr or 0) >= 0.995)
    return {"passed": passed, "samples": len(actual), "correlation": corr,
            "rms_error": rms, "best_local_offset_samples": lag}


def main():
    parser = argparse.ArgumentParser()
    for name in ("worker", "runtime", "ffmpeg", "ffprobe", "output"):
        parser.add_argument("--" + name, required=True, type=Path)
    parser.add_argument("--source-dir", type=Path, help="Additional authorized mono Matroska files")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    results = []
    with tempfile.TemporaryDirectory(prefix="octavius-aac-grid-") as tmp, \
            (args.output / "worker-trace.log").open("wb") as log:
        root = Path(tmp)
        cases = []
        for rate in (32000, 44100, 48000):
            for encoder in ("aac", "aac_mf"):
                for gaps in (False, True):
                    name = f"{rate}-{encoder}-{'gaps' if gaps else 'continuous'}"
                    path = root / (name + ".mka")
                    signal = (f"aevalsrc=0.18*sin(2*PI*(211*t+1.7*t*t))"
                              f"+0.12*sin(2*PI*(397*t+0.9*t*t)):s={rate}:d=126")
                    cmd = [args.ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i", signal]
                    if gaps:
                        cmd += ["-af", "aselect='not(between(t,20,21)+between(t,60,62)+between(t,100,100.5))'"]
                    cmd += ["-c:a", encoder, "-b:a", "192k", path]
                    try:
                        command(cmd)
                        cases.append((name, path))
                    except subprocess.CalledProcessError as error:
                        results.append({"case": name, "encode_error": error.stderr.decode(errors="replace")[-1000:]})
        if args.source_dir:
            cases.extend((p.name, p.resolve()) for p in sorted(args.source_dir.iterdir())
                         if p.suffix.lower() in (".mka", ".mkv"))
        env = runtime_env(args.runtime.resolve(), root / "registry.bin")
        env["OCTAVIUS_GST_TIMESTAMP_TRACE"] = "1"
        worker = Supervisor(args.worker.resolve(), env, log)
        try:
            for name, path in cases:
                info = packet_summary(args.ffprobe, path)
                case = {"case": name, "metadata": info, "windows": []}
                results.append(case)
                if info["channels"] != 1:
                    case["unqualified"] = "comparison requires mono"
                    continue
                rate = info["rate"]
                reference = array("f")
                reference.frombytes(command([args.ffmpeg, "-v", "error", "-i", path, "-af",
                    f"aresample={rate}:async=1:first_pts=0", "-ac", "1", "-f", "f32le", "-"]))
                for ms in (0, 4000, 19900, 20500, 21200, 59900, 60500, 62200,
                           99900, 100200, 101000, 120000, 19900):
                    began = time.perf_counter()
                    try:
                        header, raw = worker.request(path, ms, ms + 250)
                        row = {"ms": ms, "ok": header["ok"],
                               "elapsed_ms": (time.perf_counter()-began)*1000,
                               "start_ms": header.get("start_ms"), "error": header.get("error")}
                        if header["ok"]:
                            row.update(compare_window(raw, reference, rate, ms, 250))
                        else:
                            row["passed"] = False
                    except (EOFError, OSError, RuntimeError, TimeoutError) as error:
                        row = {"ms": ms, "passed": False, "transport_error": repr(error)}
                        worker.restart()
                    case["windows"].append(row)
            worker.close(graceful=True)
        finally:
            worker.close()
    (args.output / "timeline-matrix.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    failures = sum(not w["passed"] for c in results for w in c.get("windows", []))
    print(f"{len(results)} cases, {failures} failed windows")
    if failures or any("encode_error" in c or "unqualified" in c for c in results):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
