"""Compare independently decoded EXR samples with the native still provider."""
import argparse
import pathlib
import struct
import subprocess
import tempfile

parser = argparse.ArgumentParser()
for name in ("ffmpeg", "ffprobe", "probe"):
    parser.add_argument(name, type=pathlib.Path)
args = parser.parse_args()
ffmpeg, ffprobe, probe = (p.resolve() for p in (args.ffmpeg, args.ffprobe, args.probe))
patches = [(-0.25, 0.5, 2.0, 0.25), (2.0, -0.25, 0.5, 0.5)]
w, h = 16, 16
# FFmpeg planar order is G, B, R, A.
def exr_file(precision):
    # Minimal uncompressed scanline EXR. Channel order follows the header.
    def attr(name, kind, value):
        return name.encode()+b"\0"+kind.encode()+b"\0"+struct.pack("<I",len(value))+value
    channels = ("A", "B", "G", "R")
    pixel_type = 1 if precision == "half" else 2
    chlist = b"".join(c.encode()+b"\0"+struct.pack("<iB3xii",pixel_type,0,1,1)
                      for c in channels)+b"\0"
    box = struct.pack("<4i",0,0,w-1,h-1)
    header = (struct.pack("<II",20000630,2)+attr("channels","chlist",chlist)
        +attr("compression","compression",b"\0")+attr("dataWindow","box2i",box)
        +attr("displayWindow","box2i",box)+attr("lineOrder","lineOrder",b"\0")
        +attr("pixelAspectRatio","float",struct.pack("<f",1))
        +attr("screenWindowCenter","v2f",struct.pack("<2f",0,0))
        +attr("screenWindowWidth","float",struct.pack("<f",1))+b"\0")
    fmt = "<e" if precision == "half" else "<f"
    blocks = []
    for y in range(h):
        data = b"".join(struct.pack(fmt,patches[x%2][channel])
                        for channel in (3,2,1,0) for x in range(w))
        blocks.append(struct.pack("<ii",y,len(data))+data)
    offset = len(header)+8*h
    offsets = []
    for block in blocks:
        offsets.append(struct.pack("<Q",offset))
        offset += len(block)
    return header+b"".join(offsets)+b"".join(blocks)
with tempfile.TemporaryDirectory(prefix="octavius-exr-") as tmp:
    root = pathlib.Path(tmp)
    for precision in ("half", "float"):
        image = root / (precision + ".exr")
        image.write_bytes(exr_file(precision))
        metadata = subprocess.check_output([str(ffprobe), "-v", "error",
            "-show_entries", "stream=codec_name,pix_fmt,width,height", "-of", "json",
            str(image)], text=True, timeout=15)
        fmt = "<e" if precision == "half" else "<f"
        expected = b"".join(struct.pack(fmt,patches[x%2][channel])
                            for channel in (1,2,0,3) for _ in range(h) for x in range(w))
        pixel_format = "gbrapf16le" if precision == "half" else "gbrapf32le"
        decoded = subprocess.check_output([str(ffmpeg), "-v", "error", "-i", str(image),
            "-frames:v", "1", "-c:v", "rawvideo", "-pix_fmt", "+"+pixel_format,
            "-f", "rawvideo", "-"], timeout=30)
        assert decoded == expected, "independent native-format decode changed samples"
        print(f"{precision}: independently verified exact EXR samples; {metadata}", flush=True)
        subprocess.run([str(probe), str(image)], check=True, timeout=30)
