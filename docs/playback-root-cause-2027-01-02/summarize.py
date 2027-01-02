import json, pathlib, datetime, statistics, collections
root=pathlib.Path('docs/playback-root-cause-2027-01-02')
def read(p):
 if not p.exists(): return []
 return [json.loads(x) for x in p.read_text(encoding='utf-8-sig').splitlines() if x.strip()]
def ms(s): return datetime.datetime.fromisoformat(s.replace('Z','+00:00')).timestamp()*1000
out={}
for run in ['handoff-baseline','verified-after']:
 p=root/run; rows=read(p/'probe.jsonl'); result={}
 for phase in ['seed','reopen']:
  r=[x for x in rows if x.get('phase')==phase]
  cont=[x for x in r if x.get('event')=='continuous']
  release=next(x for x in r if x.get('event')=='ui_drag_release')
  lo=ms(cont[-1]['at'])+1000; hi=ms(release['at'])
  logs=[]
  for line in (p/(phase+'-app.log')).read_text(errors='replace').splitlines():
   try:
    v=json.loads(line)
    if v.get('audio_event')=='owner_transport_seek': logs.append(v)
   except (ValueError,TypeError): pass
  packets=[v for v in read(p/(phase+'-loopback.jsonl')) if v.get('event')=='packet']
  def audio(a,b):
   q=[v for v in packets if a<=v['unix_ns']/1e6<=b]
   silent=[v for v in q if v.get('rms',0)<1e-5]
   return {'packets':len(q),'silent_packets':len(silent),'silent_ms':round(sum(v['frames'] for v in silent)/44.1,1)}
  resources=read(p/(phase+'-resources.jsonl'))
  cpu=collections.defaultdict(float); prev={}; peak=0; rss=0
  for x in resources:
   peak=max(peak,x['private_sum_bytes']);rss=max(rss,x['rss_sum_bytes'])
   for m in x['members']:
    key=(m['pid'],m['created'])
    if key in prev: cpu[m['name']]+=max(0,m['cpu_seconds']-prev[key])
    prev[key]=m['cpu_seconds']
  result[phase]={'drag_ms':round(hi-lo),'native_seeks':sum(lo<=x['unix_ms']<=hi for x in logs),
   'continuous':audio(ms(cont[0]['at'])+200,ms(cont[-1]['at'])),
   'drag':audio(lo,hi),'recovery':audio(hi+300,hi+2000),
   'ready_clips':cont[-1]['prep']['readyClips'],'peak_tree_private_bytes':peak,'peak_tree_rss_sum_bytes':rss,
   'sampled_cpu_seconds_by_process':dict(sorted(((k,round(v,2)) for k,v in cpu.items()),key=lambda t:-t[1])),
   'preinteraction_monitor_labels':dict(collections.Counter(x['presentation']['monitor']['presentation_label'] for x in r if x.get('event')=='before_interaction'))}
 out[run]=result
(root/'comparison.json').write_text(json.dumps(out,indent=2))
print(json.dumps(out,indent=2))

