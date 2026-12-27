"""Inventory the exact FFmpeg build. Advertised support requires fixture qualification."""
import argparse, hashlib, json, pathlib, subprocess
p=argparse.ArgumentParser(); p.add_argument('ffmpeg',type=pathlib.Path); a=p.parse_args()
exe=a.ffmpeg.resolve(); root=pathlib.Path(__file__).resolve().parent
result={'executable_sha256':hashlib.sha256(exe.read_bytes()).hexdigest(),'tables':{}}
for flag in ['version','decoders','encoders','demuxers','muxers','pix_fmts','hwaccels']:
    r=subprocess.run([str(exe),'-hide_banner','-'+flag],check=True,capture_output=True,text=True,timeout=30)
    result['tables'][flag]=(r.stdout+r.stderr).splitlines()
(root/'ffmpeg-capability-inventory.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
print('Captured', {k:len(v) for k,v in result['tables'].items()})
