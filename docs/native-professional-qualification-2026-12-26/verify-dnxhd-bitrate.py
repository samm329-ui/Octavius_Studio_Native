"""Diagnostic DNxHD override for the 1080p25 profile smoke test."""
import argparse,json,pathlib,subprocess,tempfile
p=argparse.ArgumentParser();p.add_argument('ffmpeg',type=pathlib.Path);p.add_argument('ffprobe',type=pathlib.Path);a=p.parse_args()
with tempfile.TemporaryDirectory(prefix='octavius-dnxhd-') as d:
 out=pathlib.Path(d)/'diagnostic.mov'
 subprocess.run([str(a.ffmpeg.resolve()),'-v','error','-y','-f','lavfi','-i','testsrc2=size=1920x1080:rate=25','-frames:v','1','-c:v','dnxhd','-pix_fmt','yuv422p','-b:v','185M','-threads','2',str(out)],check=True,timeout=30)
 r=subprocess.run([str(a.ffprobe.resolve()),'-v','error','-show_entries','stream=codec_name,profile,pix_fmt,bit_rate','-of','json',str(out)],check=True,capture_output=True,text=True,timeout=15)
 print(r.stdout); assert json.loads(r.stdout)['streams'][0]['codec_name']=='dnxhd'
