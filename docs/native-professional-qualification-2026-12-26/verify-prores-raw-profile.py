"""Execute the generated ProRes RAW mux profile against a disposable fixture."""
import argparse,json,pathlib,subprocess,tempfile
p=argparse.ArgumentParser(); p.add_argument('profile_probe',type=pathlib.Path); p.add_argument('ffmpeg',type=pathlib.Path); p.add_argument('ffprobe',type=pathlib.Path); a=p.parse_args()
args=subprocess.run([str(a.profile_probe.resolve())],check=True,capture_output=True,text=True).stdout.splitlines()
print('generated arguments',args)
with tempfile.TemporaryDirectory(prefix='octavius-raw-profile-') as tmp:
 out=pathlib.Path(tmp)/'output.mov'
 r=subprocess.run([str(a.ffmpeg.resolve()),'-v','warning','-y','-f','lavfi','-i','testsrc2=size=128x64:rate=30','-frames:v','1','-threads','2',*args,str(out)],capture_output=True,text=True,timeout=30)
 print('exit',r.returncode,'diagnostics',r.stderr.strip())
 if r.returncode==0:
  data=subprocess.run([str(a.ffprobe.resolve()),'-v','error','-show_entries','stream=codec_name,codec_tag_string,profile,pix_fmt','-of','json',str(out)],check=True,capture_output=True,text=True)
  print('actual',data.stdout)
  s=json.loads(data.stdout)['streams'][0]; assert s['codec_name']=='prores' and s.get('profile')=='4444'
