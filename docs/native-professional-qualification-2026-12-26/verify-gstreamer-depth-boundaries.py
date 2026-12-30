"""Isolate the first failing GStreamer CLI boundary for generated depth fixtures."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[2]
ffbin = root / 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin'
gst = Path(os.environ['LOCALAPPDATA']) / 'Programs/gstreamer/1.0/msvc_x86_64'
env = dict(os.environ, PATH=str(gst/'bin') + os.pathsep + os.environ['PATH'],
           GST_PLUGIN_PATH=str(gst/'lib/gstreamer-1.0'),
           GST_PLUGIN_SCANNER_1_0=str(gst/'libexec/gstreamer-1.0/gst-plugin-scanner.exe'))


def run(args, timeout=30):
    return subprocess.run(list(map(str,args)), env=env, capture_output=True, timeout=timeout)


with tempfile.TemporaryDirectory(prefix='octavius-depth-boundaries-') as tmp:
    for label, name, options in [
        ('h264-10','source.mp4',['-c:v','libx264','-profile:v','high10','-pix_fmt','yuv420p10le']),
        ('hevc-10','hevc.mp4',['-c:v','libx265','-x265-params','pools=none:frame-threads=1:log-level=error',
                                '-profile:v','main10','-pix_fmt','yuv420p10le','-tag:v','hvc1']),
        ('ffv1-10','source10.mkv',['-c:v','ffv1','-level','3','-pix_fmt','yuv444p10le']),
        ('ffv1-16','source.mkv',['-c:v','ffv1','-level','3','-pix_fmt','yuv444p16le']),
    ]:
        path=Path(tmp)/name
        p=run([ffbin/'ffmpeg.exe','-v','error','-filter_threads','1','-f','lavfi','-i',
               'testsrc2=size=640x360:rate=30','-t','2','-threads','2',*options,path])
        if p.returncode:
            raise RuntimeError(p.stderr.decode(errors='replace'))
        p=run([ffbin/'ffprobe.exe','-v','error','-select_streams','v:0','-show_entries',
               'stream=codec_name,profile,pix_fmt,bits_per_raw_sample','-of','json',path])
        print('fixture',label,json.loads(p.stdout),flush=True)
        decoded=run([ffbin/'ffmpeg.exe','-v','error','-threads','1','-i',path,
                     '-map','0:v:0','-f','framemd5','-'])
        frames=sum(bool(line) and not line.startswith(b'#') for line in decoded.stdout.splitlines())
        print('independent_decode',label,'exit',decoded.returncode,'frames',frames,
              'stderr',decoded.stderr.decode(errors='replace')[-500:],flush=True)
        pipelines = [
            ('decode',['fakesink','sync=false']),
            ('convert',['videoconvert','!','fakesink','sync=false']),
            ('scale',['videoconvert','!','videoscale','!','fakesink','sync=false']),
            ('rgba',['videoconvert','!','videoscale','!','video/x-raw,format=RGBA,width=640,height=360','!','fakesink','sync=false']),
            ('rgba16',['videoconvert','!','videoscale','!','video/x-raw,format=RGBA64_LE,width=640,height=360','!','fakesink','sync=false']),
        ]
        if label.startswith('ffv1'):
            pipelines += [
                ('demux-only',['matroskademux','!','fakesink','sync=false']),
                ('explicit-avdec',['matroskademux','!','avdec_ffv1','!','fakesink','sync=false']),
            ]
        if label=='hevc-10':
            pipelines += [('explicit-software',['qtdemux','!','avdec_h265','!','videoconvert','!',
                          'video/x-raw,format=RGBA64_LE','!','fakesink','sync=false'])]
        for name,tail in pipelines:
            chain = tail if name in ('demux-only','explicit-avdec','explicit-software') else ['decodebin','!',*tail]
            p=run([gst/'bin/gst-launch-1.0.exe','-v','filesrc','location='+path.as_posix(),
                   '!',*chain])
            caps=[line.strip() for line in p.stdout.decode(errors='replace').splitlines()
                  if 'video/x-raw' in line]
            print('boundary',label,name,'exit',p.returncode,'caps',json.dumps(caps[:4]),
                  'stderr',p.stderr.decode(errors='replace')[-1000:],flush=True)
