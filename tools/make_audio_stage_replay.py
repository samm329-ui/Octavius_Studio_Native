"""Create a bounded replay schedule from a prior Octavius trace and test project."""
import argparse
import json
from pathlib import Path
import zipfile


def main():
    p=argparse.ArgumentParser()
    p.add_argument("--archive",required=True,type=Path)
    p.add_argument("--trial",default="desktop-correlated/trial-01/")
    p.add_argument("--project",required=True,type=Path)
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--seconds",type=float,default=60)
    a=p.parse_args()
    project=json.loads(a.project.read_text(encoding="utf-8-sig"))
    with zipfile.ZipFile(a.archive) as z:
        events=[json.loads(line) for name in z.namelist()
                if name.startswith(a.trial) and Path(name).name.startswith("pipeline-")
                for line in z.read(name).splitlines()]
    events.sort(key=lambda r:r["qpc_us"])
    requests={}
    for e in events:
        f=e["fields"]
        if "id" in f:
            requests.setdefault((f["id"],f["generation"]),{})[e["event"]]=e
    submits=[r["audio_request_submit"] for r in requests.values() if "audio_request_submit" in r]
    if not submits:
        raise ValueError("no submissions")
    origin=min(e["qpc_us"] for e in submits)
    rows=[]
    for r in requests.values():
        if "audio_request_submit" not in r or "shared_memory_published" not in r:
            continue
        e=r["audio_request_submit"]; f=e["fields"]
        clip=(f.get("context") or {}).get("clip")
        if clip not in project["clips"]:
            continue
        offset=(e["qpc_us"]-origin)//1000
        if offset >= a.seconds*1000:
            continue
        path=project["clips"][clip]["details"].get("nativePath")
        size=r["shared_memory_published"]["fields"].get("bytes")
        if not path or not isinstance(size,int) or not 0<size<=32*1024*1024 or size%4:
            continue
        rows.append({"offset_ms":offset,"path":path,"start_ms":f["start_ms"],
                     "end_ms":f["end_ms"],"bytes":size,"clip":clip})
    rows.sort(key=lambda r:r["offset_ms"])
    a.output.write_text(json.dumps(rows,indent=2),encoding="utf-8")
    print(f"{len(rows)} successful requests from {len(submits)} submissions")


if __name__=="__main__":
    main()
