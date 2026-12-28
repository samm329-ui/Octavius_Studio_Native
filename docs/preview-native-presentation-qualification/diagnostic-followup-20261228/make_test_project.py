"""Make a separate local qualification project from the prior test project."""
import copy
import hashlib
import json
import sys
import urllib.parse
import uuid
from pathlib import Path

template, media, output = map(Path, sys.argv[1:4])
if output.exists():
    raise SystemExit("Output already exists")
doc = json.loads(template.read_text(encoding="utf-8-sig"))
p = doc["project"]
p["id"] = uuid.uuid4().hex[:22]
p["name"] = "Preview A/V synchronization qualification"
video = copy.deepcopy(p["clips"]["b398b5744b3e47ae830e5"])
audio = copy.deepcopy(p["clips"]["76e34c9c5a4f4a2986ec9"])
asset = copy.deepcopy(p["mediaAssets"][0])
upload = copy.deepcopy(p["uploads"][0])
path = str(media.resolve())
url = "http://asset.localhost/" + urllib.parse.quote(path, safe="")
aid = str(uuid.uuid4())
for clip in (video, audio):
    clip.update(assetId=aid, name=media.name, display={"from": 0, "to": 12000},
                trim={"from": 0, "to": 12000}, sourceDuration=12, insertionOut=12000)
    clip["details"].update(nativePath=path, src=url, name=media.name)
video["details"].update(width=640, height=360, volume=0)
video["metadata"].update(duration=12, fps=30, width=640, height=360, previewUrl=url)
audio["details"]["volume"] = 100
audio["metadata"]["duration"] = 12
asset.update(id=aid, assetRef=aid, name=media.name, duration=12, width=640, height=360,
             fps=30, nativePath=path, storageMode="external", probe=None,
             contentHash=hashlib.sha256(media.read_bytes()).hexdigest(), sizeBytes=media.stat().st_size)
upload.update(id=aid, fileName=media.name, filePath=path, nativePath=path, objectUrl=url,
              fileSize=media.stat().st_size, duration=12, width=640, height=360, fps=30, probe=None)
p["clips"] = {video["id"]: video, audio["id"]: audio}
for track in p["tracks"].values():
    track["clipIds"] = []
for clip in (video, audio):
    p["tracks"][clip["trackId"]]["clipIds"].append(clip["id"])
p["mediaAssets"], p["uploads"] = [asset], [upload]
p["sequences"][p["rootSequenceId"]]["duration"] = 12000
p["ui"].update(playheadTime=0, isPlaying=False)
output.write_text(json.dumps(doc), encoding="utf-8")
