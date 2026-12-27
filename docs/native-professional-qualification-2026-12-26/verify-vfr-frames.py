"""Compare native frame delivery with independently decoded VFR source frames."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import numpy as np

root = Path(__file__).resolve().parents[2]
bin_dir = root / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin"
ffmpeg, ffprobe = bin_dir / "ffmpeg.exe", bin_dir / "ffprobe.exe"
native = Path(sys.argv[1]).resolve()
gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
with tempfile.TemporaryDirectory(prefix="octavius-vfr-frames-") as temp:
    source = Path(temp) / "alternating.mkv"
    subprocess.run([str(ffmpeg), "-v", "error", "-y", "-filter_threads", "1", "-f", "lavfi",
        "-i", "testsrc=size=128x72:rate=25:duration=2", "-vf",
        "settb=expr=1/1000,setpts=40*N+20*mod(N\\,2)", "-fps_mode", "vfr",
        "-enc_time_base", "1:1000", "-c:v", "ffv1", "-pix_fmt", "yuv420p", str(source)], check=True)
    info = json.loads(subprocess.check_output([str(ffprobe), "-v", "error", "-select_streams", "v:0",
        "-show_entries", "frame=best_effort_timestamp_time", "-of", "json", str(source)], text=True))
    pts = [round(float(f["best_effort_timestamp_time"])*1000) for f in info["frames"]]
    assert len(pts)==50 and set(b-a for a,b in zip(pts,pts[1:]))=={20,60}
    raw = subprocess.check_output([str(ffmpeg), "-v", "error", "-i", str(source), "-fps_mode", "passthrough",
        "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
    reference = np.frombuffer(raw, dtype=np.uint8).reshape(50,72,128,4).astype(np.int16)
    assert len({frame.tobytes() for frame in reference}) == 50, "reference frames must be distinct"
    # Match the production streaming subprocess's rawvideo arguments. This
    # isolates FFmpeg output cadence from the provider's timestamp assignment.
    stream_raw = subprocess.check_output([str(ffmpeg), "-hide_banner", "-loglevel", "error", "-ss", "0.000000",
        "-i", str(source), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
    stream = np.frombuffer(stream_raw, dtype=np.uint8).reshape(-1,72,128,4).astype(np.int16)
    stream_indices = [int(np.abs(reference-frame).mean(axis=(1,2,3)).argmin()) for frame in stream]
    print("ffmpeg_stream_frame_indices", stream_indices, flush=True)
    env = dict(os.environ, OCTAVIUS_AUDIT_VFR_SOURCE=str(source), OCTAVIUS_FFPROBE=str(ffprobe),
        OCTAVIUS_FFMPEG=str(ffmpeg), PATH=str(gst)+os.pathsep+str(native.parent)+os.pathsep+os.environ["PATH"])
    gstreamer = "--gstreamer" in sys.argv[2:]
    if gstreamer:
        env["OCTAVIUS_AUDIT_VFR_GSTREAMER"] = "1"
    if "--live" in sys.argv:
        assert gstreamer, "--live requires --gstreamer"
        env["OCTAVIUS_AUDIT_VFR_LIVE"] = "1"
    reorder = "--reorder" in sys.argv[2:]
    times = "0,80,65" if reorder else (sys.argv[sys.argv.index("--times")+1] if "--times" in sys.argv else None)
    if times:
        env["OCTAVIUS_AUDIT_VFR_TIMES"] = times
    result = subprocess.run([str(native), "--exact", "tests::fenced_ipc_audit::variable_frame_delivery",
        "--ignored", "--nocapture", "--test-threads=1"], env=env, cwd=root,
        capture_output=True, text=True, timeout=180)
    print(result.stdout, result.stderr, flush=True)
    result.check_returncode()
    requests = re.findall(r"audit_vfr_frame (\d+) ([\d.]+) ([\d.]+)", result.stdout)
    failures = re.findall(r"audit_vfr_error (\d+) ([\d.]+) (.*)", result.stdout)
    assert len(requests)+len(failures)==(len(times.split(",")) if times else 12)
    print("frame_request_errors", failures, flush=True)
    mismatches = 0
    timestamp_mismatches = 0
    for index, time, reported in requests:
        pixels = np.fromfile(Path(temp)/"frames"/(f"{int(index):02}.rgba"), dtype=np.uint8).reshape(72,128,4).astype(np.int16)
        errors = np.abs(reference-pixels).mean(axis=(1,2,3))
        nearest = int(errors.argmin())
        expected = max(i for i,p in enumerate(pts) if p<=float(time))
        if not gstreamer:
            assert float(errors[nearest]) < 0.01, "native output differs from reference pixels"
        mismatches += nearest != expected
        timestamp_mismatches += float(reported) != pts[nearest]
        print("frame_match", time, "reported_ms", reported, "expected_index", expected,
              "nearest_index", nearest, "nearest_pts", pts[nearest], "mae", float(errors[nearest]), flush=True)
    print("vfr_delivery_summary", "interval_mismatches", mismatches, "timestamp_mismatches", timestamp_mismatches)
    if not gstreamer and not times:
        assert mismatches > 0 and timestamp_mismatches > 0, "previously observed defect did not reproduce"
