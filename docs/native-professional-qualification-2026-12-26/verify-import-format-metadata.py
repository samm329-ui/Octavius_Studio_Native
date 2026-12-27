"""Compare independent ffprobe format metadata with native import and JSON reopen."""
import json
import hashlib
import os
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[2]
bundle = root / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin"
ffmpeg, ffprobe = bundle / "ffmpeg.exe", bundle / "ffprobe.exe"
native = Path(sys.argv[1]).resolve()
gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
env = dict(os.environ, OCTAVIUS_FFPROBE=str(ffprobe), OCTAVIUS_FFMPEG=str(ffmpeg),
           PATH=str(gst) + os.pathsep + str(native.parent) + os.pathsep + os.environ["PATH"])
with tempfile.TemporaryDirectory(prefix="octavius-import-format-") as temp:
    folder = Path(temp) / "sources"
    folder.mkdir()
    for name, codec, fmt in [("avc8.mp4", "libx264", "yuv420p"),
                             ("ffv1-10.mkv", "ffv1", "yuv444p10le"),
                             ("prores-12.mov", "prores_ks", "yuva444p10le")]:
        args = [str(ffmpeg), "-v", "error", "-y", "-filter_threads", "1", "-f", "lavfi",
                "-i", "testsrc2=size=128x72:rate=24:duration=0.5", "-c:v", codec,
                "-pix_fmt", fmt, "-color_range", "tv", "-colorspace", "bt709",
                "-color_trc", "bt709", "-color_primaries", "bt709"]
        if codec == "prores_ks":
            args += ["-profile:v", "4"]
        subprocess.run(args + [str(folder / name)], check=True)
    if "--stills" in sys.argv[2:]:
        png = runpy.run_path(str(Path(__file__).with_name("verify-footage-precision.py")))["png"]
        png(folder / "rgb8.png", 8)
        png(folder / "rgb16.png", 16)
        # Write exact floating-point EXR samples, including extended RGB and alpha.
        def exr(precision):
            def attr(name, kind, value):
                return name.encode()+b"\0"+kind.encode()+b"\0"+struct.pack("<I",len(value))+value
            kind, fmt = (1, "<e") if precision == "half" else (2, "<f")
            channels = b"".join(c.encode()+b"\0"+struct.pack("<iB3xii",kind,0,1,1)
                                for c in ("A","B","G","R"))+b"\0"
            box = struct.pack("<4i",0,0,15,15)
            header = (struct.pack("<II",20000630,2)+attr("channels","chlist",channels)
                      +attr("compression","compression",b"\0")+attr("dataWindow","box2i",box)
                      +attr("displayWindow","box2i",box)+attr("lineOrder","lineOrder",b"\0")
                      +attr("pixelAspectRatio","float",struct.pack("<f",1))
                      +attr("screenWindowCenter","v2f",struct.pack("<2f",0,0))
                      +attr("screenWindowWidth","float",struct.pack("<f",1))+b"\0")
            values = (-0.25, 0.5, 2.0, 0.25)
            row = b"".join(struct.pack(fmt, values[c]) for c in (3,2,1,0) for _ in range(16))
            blocks = [struct.pack("<ii",y,len(row))+row for y in range(16)]
            start = len(header)+8*16
            return header+b"".join(struct.pack("<Q",start+y*len(blocks[0])) for y in range(16))+b"".join(blocks)
        for precision in ("half", "float"):
            (folder / (precision + ".exr")).write_bytes(exr(precision))
    for file in sorted(folder.iterdir()):
        raw = subprocess.check_output([str(ffprobe), "-v", "error", "-select_streams", "v:0",
            "-show_entries", "stream=codec_name,profile,pix_fmt,color_range,color_space,color_transfer,color_primaries",
            "-of", "json", str(file)], text=True)
        print("ffprobe_format", file.name, json.dumps(json.loads(raw)["streams"][0]), flush=True)
    env["OCTAVIUS_AUDIT_IMPORT_DIR"] = str(folder)
    test = "imported_footage_metadata_ipc" if "--ipc" in sys.argv[2:] else "imported_footage_metadata"
    result = subprocess.run([str(native), "--exact", "tests::fenced_ipc_audit::" + test,
                    "--ignored", "--nocapture", "--test-threads=1"], env=env, check=True, cwd=root,
                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(result.stdout, end="")
    imported = re.findall(r"audit_import_format (\S+) (\{[^\n]+\})", result.stdout)
    assert len(imported) == len(list(folder.iterdir())), imported
    for name, payload in imported:
        probe = json.loads(payload)
        assert probe.get("videoCodec") and not any(key in probe for key in
            ("pixelFormat", "bitDepth", "videoProfile", "colorSpace", "colorRange", "colorTransfer", "colorPrimaries")), (name, probe)
    if "--ipc" in sys.argv[2:]:
        stored = [Path(p) for p in re.findall(r"probe streams path=(.*?) format=", result.stdout)]
        digest = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
        assert len(stored) == len(imported) and {digest(p) for p in stored} == {digest(p) for p in folder.iterdir()}
        print("managed_source_bytes: all SHA-256 hashes match")
