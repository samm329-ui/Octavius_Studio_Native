"""Create an isolated desktop qualification project with independent AAC sources.

FFmpeg is used only to generate test media. The project template and video are
local repository fixtures. The output directory must be empty.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import uuid


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--duration-seconds', type=int, default=60)
    parser.add_argument('--ffmpeg', default='ffmpeg')
    parser.add_argument('--ffprobe', default='ffprobe')
    parser.add_argument('--template', type=Path, default=Path('verify/parity/native-project.json'))
    parser.add_argument('--video', type=Path, default=Path('verify/parity/media/clip663.mp4'))
    parser.add_argument('--matroska-gaps', action='store_true',
                        help='Use a timestamp-gapped Matroska AAC source for the first audio track')
    args = parser.parse_args()
    video_seconds = float(subprocess.check_output([
        args.ffprobe, '-v', 'error', '-show_entries', 'format=duration',
        '-of', 'default=noprint_wrappers=1:nokey=1', str(args.video)
    ], text=True).strip())
    if args.duration_seconds < 1 or video_seconds < args.duration_seconds:
        parser.error('duration must be positive and within the video fixture')
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        parser.error('output directory must be empty')
    duration_ms = args.duration_seconds * 1000.0
    project = json.loads(args.template.read_text(encoding='utf-8-sig'))
    seq = project['sequences'][project['rootSequenceId']]
    audio = next(c for c in project['clips'].values() if c['type'] == 'audio')
    video = next(c for c in project['clips'].values() if c['type'] == 'video')
    audio_track = project['tracks'][audio['trackId']]
    video_track = project['tracks'][video['trackId']]
    project['clips'] = {}
    project['tracks'] = {}
    seq['trackIds'] = []
    seq['duration'] = duration_ms
    # The parity template predates the native timebase consistency gate.
    # Preserve its rational timebase and align the display frame rate.
    seq['fps'] = seq['timebase']['num'] / seq['timebase']['den']
    project['ui'].update(playheadTime=1000.0, isPlaying=False, selection=[],
                         markIn=0.0, markOut=duration_ms)
    project['id'] = 'audio-qualification-' + uuid.uuid4().hex
    project['name'] = 'Audio qualification'
    media = []

    def add_track(template, track_id, clip_template, clip_id, path, order):
        track = copy.deepcopy(template)
        track.update(id=track_id, clipIds=[clip_id], order=order)
        track.pop('pairedTrackId', None)
        clip = copy.deepcopy(clip_template)
        clip.update(id=clip_id, trackId=track_id, name=path.name,
                    display={'from':0.0, 'to':duration_ms}, trim={'from':0.0, 'to':duration_ms})
        clip['sourceDuration'] = video_seconds if clip['type'] == 'video' else float(args.duration_seconds)
        clip['details'] = {'src':str(path), 'nativePath':str(path), 'volume':70}
        if clip['type'] == 'video':
            # An absolute src without nativePath exercises the legacy unregistered
            # source resolver. A nativePath is project-contained unless linked.
            clip['details'].pop('nativePath')
        project['tracks'][track_id] = track
        project['clips'][clip_id] = clip
        seq['trackIds'].append(track_id)

    video_path = out / 'picture.mp4'
    shutil.copyfile(args.video, video_path)
    media.append(video_path)
    add_track(video_track, 'qual-v1', video, 'qual-video', video_path, 0)
    for i, (rate, channels, frequency) in enumerate([(44100, 1, 330), (48000, 2, 550), (48000, 6, 770)]):
        gapped = args.matroska_gaps and i == 0 and args.duration_seconds >= 25
        path = out / f"audio-{i+1}.{'mka' if gapped else 'm4a'}"
        command = [args.ffmpeg, '-v', 'error', '-nostdin', '-y', '-f', 'lavfi',
                        '-i', f'sine=frequency={frequency}:sample_rate={rate}:duration={args.duration_seconds}',
                        '-ac', str(channels), '-c:a', 'aac', '-b:a', '192k']
        if gapped:
            command += ['-af', "aselect='not(between(t,20,21)+between(t,40,41))'"]
        subprocess.run([*command, str(path)], check=True)
        media.append(path)
        add_track(audio_track, f'qual-a{i+1}', audio, f'qual-audio-{i+1}', path, i+1)
    (out / 'project.json').write_text(json.dumps(project), encoding='utf-8')
    manifest = [{'file':p.name, 'bytes':p.stat().st_size,
                 'sha256':hashlib.file_digest(p.open('rb'), 'sha256').hexdigest()} for p in media]
    (out / 'media-manifest.json').write_text(json.dumps(manifest, indent=2), encoding='utf-8')


if __name__ == '__main__':
    main()
