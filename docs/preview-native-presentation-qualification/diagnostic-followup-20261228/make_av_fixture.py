"""Generate synchronized visual flashes and short tones for local testing."""
import subprocess
import sys

out = sys.argv[1]
subprocess.run([
    "ffmpeg", "-hide_banner", "-loglevel", "error", "-n",
    "-f", "lavfi", "-i",
    "color=c=black:s=640x360:r=30:d=12,drawbox=x=0:y=0:w=iw:h=ih:color=white:t=fill:enable='lt(mod(t+0.8,1),0.1)'",
    "-f", "lavfi", "-i",
    "aevalsrc=0.18*sin(2*PI*1000*t)*lt(mod(t+0.8\\,1)\\,0.1):s=48000:d=12",
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "30",
    "-c:a", "aac", "-b:a", "128k", "-shortest", out
], check=True)
