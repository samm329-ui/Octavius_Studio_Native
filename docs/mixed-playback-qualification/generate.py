"""Generate a disposable one-hour mixed-rate desktop project and synthetic media."""
import argparse
import copy
import json
from pathlib import Path
import subprocess
import uuid

ROOT = Path(__file__).resolve().parents[2]
FIX = ROOT / 'docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures'
TEMPLATE = ROOT / 'docs/final-engineering-investigation-2027-01-02/fixture-project.json'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('output', type=Path)
    parser.add_argument('--reuse-media', action='store_true', help='Reuse existing generated media and write project.json')
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()) and not args.reuse_media:
        raise SystemExit('Output directory must be empty')

    def run(*cmd):
        subprocess.run(['ffmpeg', '-nostdin', '-hide_banner', '-loglevel', 'error', '-y', *map(str, cmd)], check=True)

    def video(name, size, fps, seconds):
        dest = out / name
        if args.reuse_media:
            if not dest.is_file(): raise FileNotFoundError(dest)
            return dest
        run('-f', 'lavfi', '-i', f'testsrc2=size={size}:rate={fps}:duration={seconds}',
            '-c:v', 'libx264', '-preset', 'ultrafast', '-threads', '4', '-pix_fmt', 'yuv420p', dest)
        return dest

    v24 = video('720p24.mp4', '1280x720', 24, 10)
    v25 = video('1080p25.mp4', '1920x1080', 25, 10)
    v4k = video('4k24.mp4', '3840x2160', 24, 4)
    v30 = FIX / 'fixture_720p30_300s.mp4'
    v60 = FIX / 'fixture_1080p60_shortgop_5s.mp4'
    audios = []
    for i, (rate, channels, freq) in enumerate([(44100, 1, 330), (48000, 2, 550),
                                               (48000, 6, 770), (96000, 2, 990)]):
        dest = out / f'audio-{i+1}.wav'
        if args.reuse_media:
            if not dest.is_file(): raise FileNotFoundError(dest)
        else:
            run('-f', 'lavfi', '-i', f'sine=frequency={freq}:sample_rate={rate}:duration=25',
                '-ac', channels, '-c:a', 'pcm_s24le', dest)
        audios.append(dest)

    project = json.loads(TEMPLATE.read_text(encoding='utf-8-sig'))
    video_clip = next(c for c in project['clips'].values() if c['type'] == 'video')
    audio_clip = next(c for c in project['clips'].values() if c['type'] == 'audio')
    vt = project['tracks'][video_clip['trackId']]
    at = project['tracks'][audio_clip['trackId']]
    project.update(id='mixed-qualification-' + uuid.uuid4().hex, name='Mixed playback qualification',
                   clips={}, tracks={}, mediaAssets={}, transitions={}, keyframesByClip={})
    seq = project['sequences'][project['rootSequenceId']]
    seq.update(duration=3600000, fps=30, timebase={'num': 30, 'den': 1}, trackIds=[])
    project['ui'].update(playheadTime=1000, isPlaying=False, selection=[], markIn=0, markOut=3600000)
    assets = []
    project['mediaAssets'] = assets
    video_sources = [(v24, 24, 10), (v25, 25, 10), (v30, 30, 300), (v60, 60, 5), (v4k, 24, 4)]
    for i, (path, fps, seconds) in enumerate(video_sources):
        assets.append(dict(id=f'video-asset-{i}', name=path.name, kind='video', nativePath=str(path),
                           storageMode='linked', fps=fps, duration=seconds))
    for i, path in enumerate(audios):
        assets.append(dict(id=f'audio-asset-{i}', name=path.name, kind='audio', nativePath=str(path),
                           storageMode='linked', duration=25))

    def track(template, ident, order):
        t = copy.deepcopy(template)
        t.update(id=ident, name=ident, order=order, clipIds=[])
        t.pop('pairedTrackId', None)
        project['tracks'][ident] = t
        seq['trackIds'].append(ident)
        return t

    def add(t, template, path, start, length, fps=None, asset=None, scale=1, x=0, volume=20):
        ident = f'clip-{len(project["clips"])}'
        c = copy.deepcopy(template)
        c.pop('assetId', None)
        c.update(id=ident, trackId=t['id'], name=path.name,
                 display={'from': start*1000, 'to': (start+length)*1000},
                 trim={'from': 0, 'to': length*1000},
                 details={'src': str(path), 'nativePath': str(path), 'volume': volume})
        c['transform'].update(scaleX=scale, scaleY=scale, x=x)
        if fps is not None:
            c.update(assetId=f'video-asset-{asset}', sourceFps=fps, sourceDuration=video_sources[asset][2])
        else:
            c.update(sourceDuration=25, assetId=f'audio-asset-{audios.index(path)}')
        project['clips'][ident] = c
        t['clipIds'].append(ident)

    base, overlay, inset = [track(vt, f'V{i+1}', i) for i in range(3)]
    for start in range(0, 3600, 10):
        idx = (start // 10) % 3
        path, fps, _ = video_sources[idx]
        add(base, video_clip, path, start, 10, fps, idx)
    for start in range(0, 3600, 20):
        add(overlay, video_clip, v60, start+5, 5, 60, 3, .5, .25)
    for start in range(0, 3600, 40):
        add(inset, video_clip, v4k, start+6, 4, 24, 4, .35, -.25)
    for i, path in enumerate(audios):
        t = track(at, f'A{i+1}', i+3)
        for start in range(0, 3600, 25):
            add(t, audio_clip, path, start, 25)
    (out / 'project.json').write_text(json.dumps(project), encoding='utf8')
    print(json.dumps(dict(project=str(out/'project.json'), clips=len(project['clips']),
                          video_sources=[str(p) for p, _, _ in video_sources]), indent=2))


if __name__ == '__main__':
    main()
