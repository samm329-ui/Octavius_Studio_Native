"""Summarize synchronized contention traces and preserve burst-level evidence."""
import argparse
from bisect import bisect_left
from collections import Counter, defaultdict
import json
from pathlib import Path
import statistics

from summarize_desktop_audio_qualification import summarize


def load(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8-sig").splitlines() if line.strip()]


def distribution(values):
    values=sorted(v for v in values if isinstance(v,(float,int)))
    if not values:
        return {"count":0}
    return {"count":len(values),"p50":round(statistics.median(values),3),
            "p95":round(values[min(len(values)-1,int(len(values)*.95))],3),
            "max":round(values[-1],3)}


def nearest(rows, t):
    if not rows:
        return None
    i=bisect_left([r["qpc_us"] for r in rows],t)
    return min(rows[max(0,i-1):min(len(rows),i+1)],key=lambda r:abs(r["qpc_us"]-t))


def system_snapshot(row,t):
    if row is None:
        return None
    c=row["counters"]
    scalar=lambda k: next(iter(c.get(k,{}).values()),None)
    gpu=c.get("gpu_engine_system_util",{})
    by_type=defaultdict(list)
    for name,val in gpu.items():
        engine=name.split("engtype_")[-1]
        by_type[engine].append(val)
    return {"sample_delta_ms":round((row["qpc_us"]-t)/1000,3),
            "sample_span_ms":round((row["end_qpc_us"]-row["qpc_us"])/1000,3),
            "commit_bytes":scalar("commit_bytes"),"commit_limit":scalar("commit_limit"),
            "available_bytes":scalar("available_bytes"),"pages_input_sec":scalar("pages_input_sec"),
            "disk_read_seconds":scalar("disk_read_seconds"),"disk_queue":scalar("disk_queue"),
            "gpu_max_engine_util_by_type":{k:round(max(v),2) for k,v in by_type.items()},
            "ready_threads_sampled":sum(x.get("state")==1 for x in row.get("threads",[])),
            "thread_sample_qpc_span":row.get("thread_sample_qpc_span")}


def analyze(folder, seconds=65):
    reader="gstreamer" if (folder/"gstreamer-playback.jsonl").exists() else "legacy"
    start_file=folder/(reader+"-playback-start.json")
    start=json.loads(start_file.read_text())["observed_qpc_us"] if start_file.exists() else None
    resources=[r for r in load(folder/(reader+"-resources.jsonl")) if r.get("event")=="sample"]
    preview=[r for p in folder.glob("octavius-preview-diagnostic-*.jsonl") for r in load(p)
             if isinstance(r.get("qpc_us"),int)]
    preview.sort(key=lambda r:r["qpc_us"])
    events=[r for p in folder.glob("pipeline-*.jsonl") for r in load(p)
            if isinstance(r.get("qpc_us"),int)]
    events.sort(key=lambda r:r["qpc_us"])
    # A fixed window excludes startup and teardown from the resource summaries.
    end=start+int(seconds*1_000_000) if start else None
    in_window=lambda t: start is None or start<=t<=end
    resources=[r for r in resources if in_window(r["qpc_us"])]
    preview=[r for r in preview if in_window(r["qpc_us"])]
    events=[r for r in events if in_window(r["qpc_us"])]
    stages=defaultdict(dict)
    writes=[]
    for e in events:
        f=e["fields"]; name=e["event"]
        if name=="shared_memory_published" and "write_wall_us" in f:
            writes.append(f)
        if "id" in f or "index" in f:
            key=(e.get("pid"),f.get("generation"),f.get("id",f.get("index")))
            stages[key][name]=e
    spans=[]
    for key,ev in stages.items():
        for begin,end_name,label in (("decode_start","decode_end","decode"),
                ("replay_decode_start","replay_decode_end","decode"),
                ("shared_memory_write_start","shared_memory_published","write")):
            if begin in ev and end_name in ev:
                a,b=ev[begin]["qpc_us"],ev[end_name]["qpc_us"]
                if b>=a: spans.append((a,b,label,key))
    bursts=[]
    for e in preview:
        if e["event"]!="render_live_underrun": continue
        t=e["qpc_us"]; n=e["fields"].get("count",1)
        if bursts and t-bursts[-1]["end"]<=100_000:
            bursts[-1]["end"]=t; bursts[-1]["frames"]+=n
        else:
            bursts.append({"start":t,"end":t,"frames":n})
    details=[]
    for burst in bursts:
        a,b=burst["start"],burst["end"]
        overlaps=[{"stage":label,"pid":key[0],"generation":key[1],"request":key[2],
                   "start_relative_ms":round((x-a)/1000,3),"duration_ms":round((y-x)/1000,3)}
                  for x,y,label,key in spans if x<=b and y>=a]
        nearby=[{"event":e["event"],"relative_ms":round((e["qpc_us"]-a)/1000,3),
                 "fields":e.get("fields",{})} for e in preview
                if a-100_000<=e["qpc_us"]<=b+100_000 and e["event"] in
                ("render_scheduled","live_render","live_present","render_live_underrun")]
        details.append({"start_relative_ms":round((a-start)/1000,3) if start else None,
            "duration_ms":round((b-a)/1000,3),"frames":burst["frames"],
            "overlapping_stages":overlaps,"nearest_resource_sample":system_snapshot(nearest(resources,a),a),
            "nearby_preview_events":nearby[:80]})
    # Reconstruct request and frame chronology for the largest bursts.
    submits={}
    for e in events:
        f=e["fields"]
        if e["event"]=="audio_request_submit":
            submits[(f.get("generation"),f.get("id"))]=f.get("context")
    timelines=[]
    for burst in sorted(bursts,key=lambda x:-x["frames"])[:5]:
        a,b=burst["start"],burst["end"]
        keys={key for x,y,_,key in spans if x<=b and y>=a}
        related=[]
        contexts=[]
        for key in keys:
            context=submits.get((key[1],key[2]))
            if context: contexts.append(context)
            # Replay decode and write use different generation markers.
            for other,items in stages.items():
                if other[0]!=key[0] or other[2]!=key[2]: continue
                for e in items.values():
                    related.append({"relative_ms":round((e["qpc_us"]-a)/1000,3),
                                    "event":e["event"],"pid":e.get("pid"),"fields":e["fields"]})
            if context:
                for e in events:
                    f=e["fields"]
                    if e["event"] in ("audio_window_published","audio_window_adopted") and all(
                        f.get(k)==context.get(k) for k in ("clip","window","revision","seek_serial")):
                        related.append({"relative_ms":round((e["qpc_us"]-a)/1000,3),
                                        "event":e["event"],"pid":e.get("pid"),"fields":f})
        unique={(x["relative_ms"],x["event"],x["pid"]):x for x in related}
        timelines.append({"start_relative_ms":round((a-start)/1000,3) if start else None,
                          "frames":burst["frames"],"duration_ms":round((b-a)/1000,3),
                          "pipeline_events":sorted(unique.values(),key=lambda x:x["relative_ms"]),
                          "resource_sample":system_snapshot(nearest(resources,a),a)})
    scalar=lambda r,k: next(iter(r["counters"].get(k,{}).values()),None)
    sample_spans=[(r["end_qpc_us"]-r["qpc_us"])/1000 for r in resources]
    intervals=[(b["qpc_us"]-a["qpc_us"])/1000 for a,b in zip(resources,resources[1:])]
    thread_switches=[t["switches_sec"] for r in resources for t in r.get("threads",[])
                     if t.get("switches_sec") is not None]
    cpu_by_process=defaultdict(float)
    cpu_by_thread=defaultdict(float)
    io_reads=defaultdict(float)
    previous={}
    for sample in resources:
        for pid,proc in sample["processes"].items():
            key=(pid,proc["created"],proc["name"])
            old=previous.get(key)
            if old:
                cpu_by_process[key]+=max(0,proc["cpu_seconds"]-old["cpu_seconds"])
                if proc.get("io") and old.get("io"):
                    io_reads[key]+=max(0,proc["io"]["read_bytes"]-old["io"]["read_bytes"])
                for tid,cpu in proc["threads"].items():
                    if tid in old["threads"]:
                        cpu_by_thread[(pid,proc["name"],tid)]+=max(0,cpu-old["threads"][tid])
            previous[key]=proc
    gpu_types=defaultdict(list)
    for row in resources:
        for engine,val in row["counters"].get("gpu_engine_system_util",{}).items():
            gpu_types[engine.split("engtype_")[-1]].append(val)
    base=summarize(folder,reader)
    playback=load(folder/(reader+"-playback.jsonl"))
    samples=[r for r in playback if r.get("event")=="sample"]
    counter="diag.render_underrun_total"
    first_counter=samples[0]["perf"].get(counter) if samples else None
    last_counter=samples[-1]["perf"].get(counter) if samples else None
    valid=any(r.get("event")=="first_sink_presented" and r.get("observed_ms") is not None for r in playback)
    replay_lateness=[e["fields"]["lateness_us"]/1000 for e in events
                     if e["event"]=="replay_request_done" and "lateness_us" in e["fields"]]
    decode_ms=[(b-a)/1000 for a,b,label,_ in spans if label=="decode"]
    pair_counts={}
    for begin,finish in (("decode_start","decode_end"),
                         ("replay_decode_start","replay_decode_end"),
                         ("shared_memory_write_start","shared_memory_published")):
        pair_counts[begin]={
            "paired_in_window":sum(begin in ev and finish in ev for ev in stages.values()),
            "start_only_in_window":sum(begin in ev and finish not in ev for ev in stages.values()),
            "finish_only_in_window":sum(finish in ev and begin not in ev for ev in stages.values())}
    submitted={(e["fields"].get("generation"),e["fields"].get("id")) for e in events
               if e["event"]=="audio_request_submit"}
    received={(e["fields"].get("generation"),e["fields"].get("id")) for e in events
              if e["event"]=="audio_request_received"}
    return {"reader":reader,"playback_start_qpc_us":start,"playback_valid":valid,"desktop":base,
        "sampled_underrun_counter_first":first_counter,"sampled_underrun_counter_last":last_counter,
        "sampled_underrun_delta":last_counter-first_counter if isinstance(first_counter,int) and isinstance(last_counter,int) else None,
        "decode_wall_ms":distribution(decode_ms),"replay_lateness_ms":distribution(replay_lateness),
        "resource_samples":len(resources),"sample_span_ms":distribution(sample_spans),
        "sample_interval_ms":distribution(intervals),
        "commit_bytes":distribution([scalar(r,"commit_bytes") for r in resources]),
        "available_bytes":distribution([scalar(r,"available_bytes") for r in resources]),
        "disk_read_seconds":distribution([scalar(r,"disk_read_seconds") for r in resources]),
        "disk_queue":distribution([scalar(r,"disk_queue") for r in resources]),
        "thread_switches_sec":distribution(thread_switches),
        "sampled_cpu_seconds":round(sum(cpu_by_process.values()),3),
        "cpu_by_process":[{"pid":k[0],"name":k[2],"cpu_seconds":round(v,3),
                           "read_bytes":round(io_reads[k])} for k,v in
                          sorted(cpu_by_process.items(),key=lambda x:-x[1])],
        "top_threads":[{"pid":k[0],"name":k[1],"tid":k[2],"cpu_seconds":round(v,3)}
                       for k,v in sorted(cpu_by_thread.items(),key=lambda x:-x[1])[:20]],
        "gpu_engine_util_by_type":{k:distribution(v) for k,v in gpu_types.items()},
        "pages_input_sec":distribution([scalar(r,"pages_input_sec") for r in resources]),
        "page_faults_sec":distribution([scalar(r,"page_faults_sec") for r in resources]),
        "write_wall_ms":distribution([f["write_wall_us"]/1000 for f in writes if f.get("write_wall_us") is not None]),
        "write_thread_cpu_ms":distribution([f["write_thread_cpu_us"]/1000 for f in writes
                                             if f.get("write_thread_cpu_us") is not None]),
        "write_bytes":distribution([f["bytes"] for f in writes if isinstance(f.get("bytes"),int)]),
        "stage_counts":dict(Counter(e["event"] for e in events)),
        "stage_pairs_in_window":pair_counts,
        "request_matching_in_window":{"submitted":len(submitted),"received":len(received),
            "submit_only":len(submitted-received),"receive_only":len(received-submitted)},
         "underrun_frames":sum(b["frames"] for b in bursts),"bursts":details,
        "largest_burst_timelines":timelines,
        "limitations":["Resource counters are sampled and can miss short bursts.",
            "Thread state is a snapshot, not cumulative ready time. WPR was unavailable.",
            "Replay runs add a separate load to legacy playback and do not exactly reproduce the native worker lifecycle.",
            "Nearby resource samples do not establish causation."]}


def main():
    p=argparse.ArgumentParser()
    p.add_argument("root",type=Path)
    p.add_argument("--seconds",type=float,default=65)
    a=p.parse_args()
    for folder in sorted(a.root.glob("rep-*/*")):
        if not folder.is_dir(): continue
        # The runner uses a fixed-duration playback window.
        result=analyze(folder,a.seconds)
        (folder/"contention-summary.json").write_text(json.dumps(result,indent=2),encoding="utf-8")


if __name__=="__main__":
    main()
