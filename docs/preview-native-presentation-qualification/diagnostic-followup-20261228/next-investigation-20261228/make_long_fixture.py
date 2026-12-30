"""Create a new local 120-second flash/tone fixture and isolated project."""
import copy, hashlib, json, os, subprocess, urllib.parse, uuid
from pathlib import Path

temp = Path(os.environ["TEMP"])
media = temp / "oct-preview-120s-av-qualification.mp4"
project = temp / "oct-preview-120s-av-qualification.octavius"
if media.exists() or project.exists():
    raise SystemExit("Output exists; choose a fresh filename before running")
subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-n",
    "-f", "lavfi", "-i", "color=c=black:s=640x360:r=30:d=120,drawbox=x=0:y=0:w=iw:h=ih:color=white:t=fill:enable='lt(mod(t+0.8,2),0.1)'",
    "-f", "lavfi", "-i", r"aevalsrc=0.18*sin(2*PI*1000*t)*lt(mod(t+0.8\,2)\,0.1):s=48000:d=120",
    "-c:v", "libx264", "-threads", "1", "-preset", "ultrafast", "-crf", "24",
    "-pix_fmt", "yuv420p", "-g", "30", "-c:a", "aac", "-b:a", "128k", "-shortest", str(media)], check=True)
doc = json.loads((temp / "octavius-av-sync-qualification-20261228.octavius").read_text(encoding="utf-8-sig"))
p = doc["project"]
p["id"], p["name"] = uuid.uuid4().hex[:22], "Preview 120 second A/V qualification"
aid = str(uuid.uuid4())
url = "http://asset.localhost/" + urllib.parse.quote(str(media), safe="")
for c in p["clips"].values():
    c.update(assetId=aid, name=media.name, display={"from": 0, "to": 120000},
             trim={"from": 0, "to": 120000}, sourceDuration=120, insertionOut=120000)
    c["details"].update(nativePath=str(media), src=url, name=media.name)
    c["metadata"]["duration"] = 120
asset, upload = p["mediaAssets"][0], p["uploads"][0]
asset.update(id=aid, assetRef=aid, name=media.name, duration=120, nativePath=str(media),
             contentHash=hashlib.sha256(media.read_bytes()).hexdigest(), sizeBytes=media.stat().st_size)
upload.update(id=aid, fileName=media.name, filePath=str(media), nativePath=str(media),
              objectUrl=url, fileSize=media.stat().st_size, duration=120)
p["sequences"][p["rootSequenceId"]]["duration"] = 120000
p["ui"].update(playheadTime=0, isPlaying=False)
project.write_text(json.dumps(doc), encoding="utf-8")
print(media, project, hashlib.sha256(media.read_bytes()).hexdigest())
