"""Generate independent precision fixtures in a temporary directory and run the native probe."""
import os, pathlib, struct, subprocess, tempfile, zlib

def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)

def png(path, depth):
    w, h = 1024, 16
    rows = bytearray()
    for y in range(h):
        rows.append(0)
        for x in range(w):
            v = round(x * ((1 << depth) - 1) / (w - 1))
            rows.extend(struct.pack('>HHH', v, v, v) if depth == 16 else bytes([v]*3))
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w,h,depth,2,0,0,0)) + chunk(b'IDAT',zlib.compress(rows)) + chunk(b'IEND',b''))

def main():
    with tempfile.TemporaryDirectory(prefix='octavius-precision-') as tmp:
        d = pathlib.Path(tmp)
        png(d/'rgb8.png', 8)
        png(d/'rgb16.png', 16)
        w,h=1024,16
        y = b''.join(struct.pack('<H', round(64 + x*876/(w-1))) for _ in range(h) for x in range(w))
        uv = struct.pack('<H',512) * (w*h)
        (d/'ramp.yuv').write_bytes((y+uv+uv)*3)
        subprocess.run(['ffmpeg','-v','error','-y','-f','rawvideo','-pixel_format','yuv444p10le','-video_size',f'{w}x{h}','-framerate','30','-i',str(d/'ramp.yuv'),'-c:v','ffv1','-pix_fmt','yuv444p10le','-color_range','tv','-colorspace','bt709','-color_trc','bt709','-color_primaries','bt709',str(d/'yuv10.mkv')],check=True)
        subprocess.run(['ffprobe','-v','error','-select_streams','v:0','-show_entries','stream=codec_name,pix_fmt,color_range,color_space,color_transfer,color_primaries','-of','json',str(d/'yuv10.mkv')],check=True)
        subprocess.run([str(pathlib.Path(os.environ['TEMP'])/'octavius-footage-precision.exe'),str(d/'rgb8.png'),str(d/'rgb16.png'),str(d/'yuv10.mkv')],check=True,timeout=90)

if __name__ == '__main__': main()
