"""Qualify authorized original media without rewriting channel layouts or timestamps.

FFmpeg is used only as an independent reference decoder. Reference comparisons
are diagnostic for containers whose presentation origin differs from PCM zero.
"""
import argparse
from array import array
import hashlib
import json
import math
from pathlib import Path
import subprocess
import tempfile
import queue

from qualify_persistent_gst_worker import Supervisor, runtime_env


def command(args):
    return subprocess.check_output([str(a) for a in args], stderr=subprocess.PIPE)


def digest(path):
    h=hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda:f.read(1024*1024),b""):
            h.update(block)
    return h.hexdigest()


def compare(raw, header, reference, rate, channels):
    actual=array("f")
    actual.frombytes(raw)
    frames=len(actual)//channels
    target=round(header["start_ms"]*rate/1000)
    if not frames or target+frames>len(reference)//channels:
        return {"comparison":"reference window unavailable"}
    step=71
    def error(offset):
        return sum((actual[i*channels+c]-reference[(offset+i)*channels+c])**2
                   for i in range(0,frames,step) for c in range(channels))
    best=min(range(max(0,target-2048),min(len(reference)//channels-frames,target+2048)+1),key=error)
    result={"best_offset_samples":best-target,"channels":[]}
    for c in range(channels):
        aa=sum(actual[i*channels+c]**2 for i in range(frames))
        bb=sum(reference[(best+i)*channels+c]**2 for i in range(frames))
        dot=sum(actual[i*channels+c]*reference[(best+i)*channels+c] for i in range(frames))
        target_energy=sum(reference[(target+i)*channels+c]**2 for i in range(frames))
        target_dot=sum(actual[i*channels+c]*reference[(target+i)*channels+c] for i in range(frames))
        result["channels"].append({"correlation":round(dot/math.sqrt(aa*bb),6) if aa*bb>1e-16 else None,
            "rms_error":round(math.sqrt(max(0,aa+bb-2*dot)/frames),7),
            "target_correlation":round(target_dot/math.sqrt(aa*target_energy),6) if aa*target_energy>1e-16 else None,
            "target_rms_error":round(math.sqrt(max(0,aa+target_energy-2*target_dot)/frames),7),
            "signal_rms":round(math.sqrt(aa/frames),7)})
    return result


def main():
    p=argparse.ArgumentParser()
    for name in ("worker","runtime","ffmpeg","ffprobe","output"):
        p.add_argument("--"+name,required=True,type=Path)
    p.add_argument("media",nargs="+",type=Path)
    p.add_argument("--provenance",required=True,help="Describe the source of these files")
    args=p.parse_args()
    args.output.mkdir(parents=True,exist_ok=True)
    results=[]
    with tempfile.TemporaryDirectory(prefix="octavius-original-media-") as tmp, (args.output/"worker.log").open("wb") as log:
        worker=Supervisor(args.worker.resolve(),runtime_env(args.runtime.resolve(),Path(tmp)/"registry.bin"),log)
        try:
            for path in args.media:
                path=path.resolve()
                row={"name":path.name,"sha256":digest(path),"bytes":path.stat().st_size,
                     "provenance":args.provenance,"seeks":[]}
                results.append(row)
                probe=json.loads(command([args.ffprobe,"-v","error","-select_streams","a:0",
                    "-show_streams","-show_format","-of","json",path]))
                row["probe"]=probe
                if not probe.get("streams"):
                    row["status"]="no audio stream"
                    continue
                stream=probe["streams"][0]
                rate,channels=int(stream["sample_rate"]),int(stream["channels"])
                duration=float(probe.get("format",{}).get("duration",0))
                packet_text=command([args.ffprobe,"-v","error","-select_streams","a:0",
                    "-show_entries","packet=pts_time,duration_time","-of","csv=p=0",path]).decode()
                previous=None
                gaps=[]
                for line in packet_text.splitlines():
                    try:
                        pts,dur=map(float,line.split(",")[:2])
                    except (ValueError,TypeError):
                        continue
                    if previous is not None and pts-previous>0.002:
                        gaps.append({"at_seconds":pts,"gap_seconds":round(pts-previous,6)})
                    previous=pts+dur
                row["packet_gaps_over_2ms"]=gaps[:100]
                row["packet_gap_count"]=len(gaps)
                reference=None
                if duration*rate*channels*4 <= 512*1024*1024 and duration>0:
                    reference=array("f")
                    reference.frombytes(command([args.ffmpeg,"-v","error","-i",path,"-map","0:a:0",
                        "-af",f"aresample={rate}:async=1:first_pts=0","-f","f32le","-"]))
                    if len(reference)%channels:
                        reference=None
                for fraction in (0,.25,.5,.9,0):
                    start=max(0,min(max(0,duration*1000-125),duration*1000*fraction))
                    seek={"requested_ms":round(start,3)}
                    try:
                        header,raw=worker.request(path,start,start+125)
                        seek.update(header)
                        if header.get("ok") and reference is not None and header["channels"]==channels and header["sample_rate"]==rate:
                            seek.update(compare(raw,header,reference,rate,channels))
                    except (OSError,RuntimeError,EOFError,queue.Empty) as error:
                        seek["transport_error"]=repr(error)
                    row["seeks"].append(seek)
                row["status"]="observations recorded"
        finally:
            worker.close(graceful=True)
    (args.output/"original-media.json").write_text(json.dumps(results,indent=2),encoding="utf-8")


if __name__=="__main__":
    main()
