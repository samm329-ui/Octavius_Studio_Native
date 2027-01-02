"""Run controlled desktop contention experiments in isolated Octavius profiles."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time

MODES = {
    "legacy-untraced": ("legacy", None, False, False),
    "legacy-pipeline": ("legacy", None, True, False),
    "legacy-resources": ("legacy", None, True, True),
    "decode": ("legacy", "decode", True, True),
    "publish": ("legacy", "publish", True, True),
    "both": ("legacy", "both", True, True),
    "gstreamer": ("gstreamer", None, True, True),
    "gstreamer-untraced": ("gstreamer", None, False, False),
    "gstreamer-pipeline": ("gstreamer", None, True, False),
}


def main():
    p=argparse.ArgumentParser()
    for key in ("exe","worker","runtime","project","schedule","output"):
        p.add_argument("--"+key,required=True,type=Path)
    p.add_argument("--seconds",type=float,default=65)
    p.add_argument("--repetitions",type=int,default=2)
    p.add_argument("--modes",nargs="+",choices=MODES,default=list(MODES))
    a=p.parse_args()
    if a.seconds <= 0 or a.repetitions < 1 or not a.schedule.is_file():
        p.error("invalid duration, repetitions or schedule")
    a.output.mkdir(parents=True,exist_ok=True)
    manifest=[]
    for rep in range(a.repetitions):
        order=a.modes if rep%2==0 else list(reversed(a.modes))
        for mode in order:
            reader,replay,pipeline,resources=MODES[mode]
            folder=a.output/f"rep-{rep+1:02d}"/mode
            if folder.exists():
                raise FileExistsError(folder)
            folder.mkdir(parents=True)
            env=os.environ.copy()
            env.pop("OCTAVIUS_PIPELINE_TRACE",None)
            env.pop("OCTAVIUS_PIPELINE_TRACE_DIR",None)
            if pipeline: env["OCTAVIUS_PIPELINE_TRACE"]="1"
            cmd=[sys.executable,"tools/run_desktop_audio_qualification.py",
                 "--exe",str(a.exe.resolve()),"--worker",str(a.worker.resolve()),
                 "--runtime",str(a.runtime.resolve()),"--project",str(a.project.resolve()),
                 "--output",str(folder.resolve()),"--reader",reader,"--seconds",str(a.seconds),
                 "--trials","1","--active-edits","--quiet-diagnostics","--start-ms","18000"]
            if reader=="gstreamer": cmd.append("--worker-metrics")
            if replay: cmd.extend(["--replay-mode",replay,"--replay-schedule",str(a.schedule.resolve())])
            if resources: cmd.append("--resource-trace")
            started=time.monotonic()
            with (folder/"runner.log").open("wb") as log:
                result=subprocess.run(cmd,env=env,stdout=log,stderr=log)
            row={"repetition":rep+1,"mode":mode,"exit_code":result.returncode,
                 "wall_seconds":round(time.monotonic()-started,3)}
            manifest.append(row)
            (a.output/"runs.json").write_text(json.dumps(manifest,indent=2),encoding="utf-8")
            print(row,flush=True)
            if result.returncode:
                raise RuntimeError(f"{mode} failed; inspect {folder/'runner.log'}")


if __name__=="__main__":
    main()
