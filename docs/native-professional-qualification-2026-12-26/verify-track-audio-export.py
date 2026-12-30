import subprocess, sys, tempfile, json, array, math
from pathlib import Path
native, ffmpeg, ffprobe = sys.argv[1:4]
with tempfile.TemporaryDirectory(prefix='octavius-track-export-') as tmp:
    p=Path(tmp)
    subprocess.run([ffmpeg,'-v','error','-f','lavfi','-i','testsrc2=size=320x180:rate=30:duration=1',
                    '-c:v','ffv1',str(p/'source.mkv')],check=True)
    subprocess.run([ffmpeg,'-v','error','-f','lavfi','-i','sine=frequency=440:sample_rate=48000:duration=1',
                    '-ac','2',str(p/'tone.wav')],check=True)
    subprocess.run([native,str(p)],check=True,timeout=180)
    for mode in ('audible','muted','hidden'):
        file=str(p/(mode+'.mp4'))
        info=json.loads(subprocess.check_output([ffprobe,'-v','error','-show_streams','-show_format','-of','json',file]))
        audio=[s for s in info['streams'] if s['codec_type']=='audio']
        assert len(audio)==1
        raw=subprocess.check_output([ffmpeg,'-v','error','-i',file,'-map','0:a:0','-f','f32le','-acodec','pcm_f32le','-'])
        values=array.array('f');values.frombytes(raw)
        rms=math.sqrt(sum(x*x for x in values)/len(values))
        print('encoded',mode,'audio_codec',audio[0]['codec_name'],'audio_duration',audio[0].get('duration'),
              'container_duration',info['format'].get('duration'),'samples',len(values),'rms',rms,flush=True)
        assert abs(float(audio[0]['duration'])-1)<0.05
        assert rms<1e-6 if mode=='muted' else rms>0.01
