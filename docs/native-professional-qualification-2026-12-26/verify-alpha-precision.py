"""Exercise 16-bit PNG and ProRes 4444 alpha with a known alpha ramp."""
import argparse,pathlib,struct,subprocess,tempfile,zlib
p=argparse.ArgumentParser(); p.add_argument('probe',type=pathlib.Path); p.add_argument('ffmpeg',type=pathlib.Path); p.add_argument('ffprobe',type=pathlib.Path); a=p.parse_args()
def chunk(k,d): return struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d)&0xffffffff)
with tempfile.TemporaryDirectory(prefix='octavius-alpha-') as tmp:
    d=pathlib.Path(tmp); w,h=1024,32
    row=b'\0'+b''.join(struct.pack('>HHHH',32768,32768,32768,round(x*65535/(w-1))) for x in range(w))
    (d/'alpha.png').write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,16,6,0,0,0))+chunk(b'IDAT',zlib.compress(row*h))+chunk(b'IEND',b''))
    plane=struct.pack('<H',500)*(w*h); chroma=struct.pack('<H',512)*(w*h)
    alpha=b''.join(struct.pack('<H',round(x*1023/(w-1))) for _ in range(h) for x in range(w))
    (d/'alpha.yuv').write_bytes((plane+chroma+chroma+alpha)*3)
    subprocess.run([str(a.ffmpeg.resolve()),'-v','error','-y','-f','rawvideo','-pixel_format','yuva444p10le','-video_size',f'{w}x{h}','-framerate','30','-i',str(d/'alpha.yuv'),'-c:v','prores_ks','-profile:v','4','-pix_fmt','yuva444p10le','-threads','2',str(d/'alpha.mov')],check=True,timeout=30)
    subprocess.run([str(a.ffprobe.resolve()),'-v','error','-show_entries','stream=codec_name,pix_fmt,profile','-of','json',str(d/'alpha.mov')],check=True,timeout=15)
    subprocess.run([str(a.probe.resolve()),str(d/'alpha.png'),str(d/'alpha.mov')],check=True,timeout=60)
