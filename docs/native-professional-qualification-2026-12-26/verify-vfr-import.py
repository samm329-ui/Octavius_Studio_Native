"""Compare actual frame PTS intervals with the native import's VFR flag."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[2]
bin_dir = root / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin"
ffmpeg, ffprobe = bin_dir / "ffmpeg.exe", bin_dir / "ffprobe.exe"
native = Path(sys.argv[1]).resolve()
gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
env = dict(os.environ, OCTAVIUS_FFPROBE=str(ffprobe),
           PATH=str(gst) + os.pathsep + str(native.parent) + os.pathsep + os.environ["PATH"])
with tempfile.TemporaryDirectory(prefix="octavius-vfr-import-") as temp:
    sources = Path(temp) / "sources"
    sources.mkdir()
    cases = {"cfr": "40*N", "alternating": "40*N+20*mod(N\\,2)",
             "irregular": "40*N+if(eq(mod(N\\,5)\\,1)\\,15\\,0)"}
    for name, expr in cases.items():
        target = sources / (name + ".mkv")
        subprocess.run([str(ffmpeg), "-v", "error", "-y", "-filter_threads", "1", "-f", "lavfi",
            "-i", "testsrc2=size=128x72:rate=25:duration=2", "-vf", "settb=expr=1/1000,setpts="+expr,
            "-fps_mode", "vfr", "-enc_time_base", "1:1000", "-c:v", "ffv1", str(target)], check=True)
        info = json.loads(subprocess.check_output([str(ffprobe), "-v", "error", "-select_streams", "v:0",
            "-show_entries", "stream=avg_frame_rate,r_frame_rate:frame=best_effort_timestamp_time", "-of", "json", str(target)], text=True))
        pts = [round(float(f["best_effort_timestamp_time"])*1000) for f in info["frames"]]
        deltas = sorted(set(b-a for a,b in zip(pts,pts[1:])))
        assert len(pts) == 50 and (len(deltas)==1 if name=="cfr" else len(deltas)>1), (name, pts)
        print("frame_intervals", name, json.dumps(info["streams"][0]), deltas, flush=True)
    env["OCTAVIUS_AUDIT_IMPORT_DIR"] = str(sources)
    result = subprocess.run([str(native), "--exact", "tests::fenced_ipc_audit::imported_footage_metadata_ipc",
                             "--ignored", "--nocapture", "--test-threads=1"], env=env, cwd=root,
                             capture_output=True, text=True)
    print(result.stdout, result.stderr, flush=True)
    result.check_returncode()
    imported = re.findall(r"audit_import_format (\S+) (\{[^\n]+\})", result.stdout)
    assert len(imported) == len(cases)
    for name, payload in imported:
        probe = json.loads(payload)
        print("native_vfr", name, probe.get("vfr"), "fps", probe.get("fps"))
        assert probe.get("vfr") is False, (name, probe)
