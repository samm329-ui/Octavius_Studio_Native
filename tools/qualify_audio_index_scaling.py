"""Measure process-cold versus cached Matroska AAC window requests.

The OS file cache is not flushed. No claim of physical cold storage is made.
"""
import argparse
import json
from pathlib import Path
import tempfile
import time
from qualify_persistent_gst_worker import Supervisor, runtime_env


def main():
    p=argparse.ArgumentParser()
    for name in ("worker","runtime","output"):
        p.add_argument("--"+name,required=True,type=Path)
    p.add_argument("--trials",type=int,default=3)
    p.add_argument("media",nargs="+",type=Path)
    args=p.parse_args()
    args.output.mkdir(parents=True,exist_ok=True)
    results=[]
    with tempfile.TemporaryDirectory(prefix="octavius-index-scale-") as temp, (args.output/"worker.log").open("wb") as log:
        env=runtime_env(args.runtime.resolve(),Path(temp)/"registry.bin")
        for path in args.media:
            for trial in range(args.trials):
                worker=Supervisor(args.worker.resolve(),env,log)
                try:
                    windows=[]
                    for ms in (0,120000,0,1800000,120000):
                        start=time.perf_counter()
                        header,_=worker.request(path.resolve(),ms,ms+250)
                        windows.append({"start_ms":ms,"elapsed_ms":round((time.perf_counter()-start)*1000,3),
                                        "response":header})
                    results.append({"file":path.name,"bytes":path.stat().st_size,"trial":trial+1,"windows":windows})
                finally:
                    worker.close(graceful=True)
    (args.output/"index-scaling.json").write_text(json.dumps({
        "scope":"Process-cold first request includes initialization and indexing. Later requests reuse the worker. OS cache uncontrolled.",
        "results":results},indent=2),encoding="utf-8")


if __name__=="__main__":
    main()
