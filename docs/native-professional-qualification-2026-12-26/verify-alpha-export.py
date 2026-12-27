"""Compare decoded export bands with the independent linear-light reference."""
from pathlib import Path
import os
import struct
import subprocess
import sys
import tempfile
import zlib

native,ffmpeg=sys.argv[1:3]
delivery='--delivery' in sys.argv[3:]
qtrle='--qtrle' in sys.argv[3:]
video='--video' in sys.argv[3:] or delivery or qtrle
def chunk(k,d):
    return struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d)&0xffffffff)
def png(path,row):
    header=struct.pack('>IIBBBBB',100,50,8,6,0,0,0)
    path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',header)+chunk(b'IDAT',zlib.compress((b'\0'+row)*50))+chunk(b'IEND',b''))
def encode(x):
    return round(255*(12.92*x if x<=0.0031308 else 1.055*x**(1/2.4)-0.055))
with tempfile.TemporaryDirectory(prefix='octavius-alpha-export-') as tmp:
    d=Path(tmp)
    png(d/'blue.png',bytes([0,0,255,255])*100)
    png(d/'red-alpha.png',b''.join(bytes([255,0,0,a])*20 for a in [0,64,128,192,255]))
    env=os.environ.copy()
    if video:
        codec=(['-c:v','qtrle','-pix_fmt','argb'] if qtrle else
            ['-vf','scale=out_color_matrix=bt709:out_range=tv,format=yuva444p10le',
             '-c:v','prores_ks','-profile:v','4','-pix_fmt','yuva444p10le','-threads','2',
             '-colorspace','bt709','-color_primaries','bt709','-color_trc','bt709','-color_range','tv'])
        subprocess.run([ffmpeg,'-v','error','-loop','1','-framerate','30','-i',str(d/'red-alpha.png'),
            '-t','1',*codec,str(d/'red-alpha.mov')],check=True,timeout=30)
        env['OCTAVIUS_ALPHA_VIDEO']='1'
    else:
        env.pop('OCTAVIUS_ALPHA_VIDEO',None)
    if delivery:
        env['OCTAVIUS_ALPHA_DELIVERY']='1'
    else:
        env.pop('OCTAVIUS_ALPHA_DELIVERY',None)
    subprocess.run([native,str(d)],check=True,timeout=180,env=env)
    for profile in ('rgba8_fast','rgba16_float_quality'):
        ext='.mov' if delivery else '.mp4'
        fmt='rgba' if delivery else 'rgb24'
        channels=4 if delivery else 3
        raw=subprocess.check_output([ffmpeg,'-v','error','-i',str(d/(profile+ext)),
            '-frames:v','1','-f','rawvideo','-pix_fmt',fmt,'-'],timeout=30)
        if delivery:
            assert len(raw)==100*50*4
            for i,a in enumerate((0,64,128,192,255)):
                pos=(25*100+i*20+10)*4
                actual=list(raw[pos:pos+4])
                print('delivery',profile,'source_alpha',a,'decoded_rgba',actual,flush=True)
                assert abs(actual[3]-a)<=3, (profile,a,actual)
                if a:
                    assert max(abs(x-y) for x,y in zip(actual[:3],[255,0,0]))<=4, (profile,a,actual)
            continue
        assert len(raw)==100*50*3
        for i,a in enumerate((0,64,128,192,255)):
            pos=(25*100+i*20+10)*3
            actual=list(raw[pos:pos+3]); expected=[encode(a/255),0,encode(1-a/255)]
            error=max(abs(x-y) for x,y in zip(actual,expected))
            print('profile',profile,'alpha',a,'reference',expected,'decoded',actual,'max_error',error,flush=True)
            if (video and not qtrle) or profile=='rgba8_fast' or a==255:
                assert error<=8, (profile,a,error)
            else:
                assert error>100, (profile,a,error)
