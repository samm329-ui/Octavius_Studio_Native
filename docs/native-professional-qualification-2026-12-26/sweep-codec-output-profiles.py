"""Smoke-test generated video arguments with pinned FFmpeg on one synthetic frame.
This exercises the mux profile and encoder, not the renderer or full export job.
"""
import argparse,json,pathlib,subprocess,tempfile
p=argparse.ArgumentParser();p.add_argument('profiles',type=pathlib.Path);p.add_argument('ffmpeg',type=pathlib.Path);p.add_argument('ffprobe',type=pathlib.Path);a=p.parse_args()
raw=subprocess.run([str(a.profiles.resolve())],capture_output=True,text=True,check=True,timeout=90)
results=[]
with tempfile.TemporaryDirectory(prefix='octavius-codec-output-') as tmp:
 d=pathlib.Path(tmp)
 for line in raw.stdout.splitlines():
  codec,container,ext,seq,args=line.split('\t',4); args=json.loads(args)
  size='1920x1080' if codec=='dnxhd' else '1280x720' if codec in ('dnxhr','dnxhr_lb') else '128x64'
  target=d/(codec+('-%03d' if seq=='true' else '')+'.'+ext)
  cmd=[str(a.ffmpeg.resolve()),'-v','warning','-y','-f','lavfi','-i',f'testsrc2=size={size}:rate=25','-frames:v','1','-filter_threads','2',*args,'-threads','2',str(target)]
  row={'codec_requested':codec,'container':container,'geometry':size,'args':args}
  try:
   r=subprocess.run(cmd,capture_output=True,text=True,timeout=30)
   row.update(exit_code=r.returncode,diagnostics=r.stderr[-1500:])
   actual=pathlib.Path(str(target).replace('%03d','000'))
   if r.returncode==0 and actual.exists():
    q=subprocess.run([str(a.ffprobe.resolve()),'-v','error','-select_streams','v:0','-show_entries','stream=codec_name,profile,codec_tag_string,pix_fmt,width,height','-of','json',str(actual)],capture_output=True,text=True,timeout=15,check=True)
    row['actual']=json.loads(q.stdout)['streams'][0]
   else: row['actual']=None
  except subprocess.SubprocessError as e: row['error']=str(e)
  results.append(row); print(codec,row.get('actual'),row.get('exit_code'),flush=True)
output=pathlib.Path(__file__).resolve().parent/'codec-output-profile-results.json';output.write_text(json.dumps(results,indent=2),encoding='utf-8')
