"""Summarize matched probe spans in ms without adding nested intervals."""
import csv, json, math, re, sys
from collections import defaultdict
from pathlib import Path

def stats(values):
    a = sorted(values)
    if not a: return {"n": 0}
    return {"n":len(a), **{f"p{p}":round(a[math.ceil(p*len(a)/100)-1]/1000,3)
                           for p in (50,95,99)}, "max":round(a[-1]/1000,3)}

def parse_stages(text):
    result = defaultdict(list)
    for part in text.split("|"):
        m = re.fullmatch(r"(\w+)@(\d+):(.*)", part)
        if m: result[m[1]].append((int(m[2]),m[3]))
    return result

def span(s,a,b):
    return s[b][0][0]-s[a][0][0] if s.get(a) and s.get(b) else None

for file in map(Path,sys.argv[1:]):
    rows = list(csv.DictReader(file.open(encoding="utf-8-sig"),delimiter="\t"))
    groups, output, cancels = defaultdict(lambda:defaultdict(list)), [], []
    for row in rows:
        mode, s = row["mode"], parse_stages(row["stages"])
        values = {"total":int(row["elapsed_us"])}
        for name, a,b in [
            ("build_inclusive","window_build_begin","window_build_end"),
            ("preroll_inclusive","preroll_begin","preroll_end"),
            ("state_pause","state_paused_begin","state_paused_end"),
            ("preroll_pull","preroll_pull_begin","preroll_pull_end"),
            ("initial_seek_call","initial_seek_call_begin","initial_seek_call_end"),
            ("initial_seek_state","initial_seek_state_begin","initial_seek_state_end"),
            ("reuse_seek","seek_begin","seek_end")]:
            value=span(s,a,b)
            if value is not None: values[name]=value
        if s.get("queue_poll_summary"):
            detail=s["queue_poll_summary"][0][1]
            m=re.search(r"sleep_us=(\d+)",detail)
            if m: values["poll_sleep"]=int(m[1])
            end=max((s[k][-1][0] for k in ("window_build_end","seek_end") if s.get(k)),default=0)
            if s.get("frame_available"):
                values["after_last_build_or_seek_to_frame"]=s["frame_available"][0][0]-end
        for k,v in values.items(): groups[mode][k].append(v)
        at=int(row["cancel_at_us"])
        if at:
            cancels.append({"trial":row["trial"],"cancel_at_ms":at/1000,
                "return_after_cancel_ms":round((values["total"]-at)/1000,3),
                "outcome":row["outcome"],"last_stages":[(k,v[-1][0]/1000) for k,v in s.items()
                    if v[-1][0]>=at and k in ("state_paused_end","preroll_pull_end",
                    "initial_seek_call_end","initial_seek_state_end","window_build_end","seek_end")]})
    output={mode:{stage:stats(v) for stage,v in stages.items()} for mode,stages in groups.items()}
    print(json.dumps({"file":str(file),"rows":len(rows),"milliseconds":output,"cancellations":cancels},indent=2))
