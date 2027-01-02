"""Summarize recorded pilot events and describe the generated media without decoding it."""
import collections
import hashlib
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def main():
    paths = sorted(p for p in (HERE / 'generated').iterdir() if p.suffix in ('.mp4', '.wav'))
    fixtures = ROOT / 'docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures'
    paths += [fixtures / 'fixture_720p30_300s.mp4', fixtures / 'fixture_1080p60_shortgop_5s.mp4']
    manifest = []
    for p in paths:
        digest = hashlib.sha256()
        with p.open('rb') as f:
            for block in iter(lambda: f.read(1024 * 1024), b''):
                digest.update(block)
        probe = json.loads(subprocess.check_output(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-of', 'json', str(p)]))
        keys = ('codec_name', 'codec_type', 'width', 'height', 'pix_fmt', 'r_frame_rate', 'sample_rate', 'channels', 'channel_layout', 'duration')
        manifest.append(dict(path=str(p.relative_to(ROOT)), bytes=p.stat().st_size, sha256=digest.hexdigest(),
                             streams=[{k: s[k] for k in keys if k in s} for s in probe['streams']]))
    (HERE / 'media-manifest.json').write_text(json.dumps(manifest, indent=2), encoding='utf8')
    events = []
    for p in (HERE / 'pilot').glob('octavius-preview-diagnostic-*.jsonl'):
        events.extend(json.loads(line) for line in p.read_text(encoding='utf8').splitlines() if line.strip())
    summary = dict(event_counts=dict(collections.Counter(e['event'] for e in events)),
                   first_events={})
    for e in events:
        if e['event'] not in summary['first_events']:
            summary['first_events'][e['event']] = e
    (HERE / 'pilot-diagnostic-summary.json').write_text(json.dumps(summary, indent=2), encoding='utf8')


if __name__ == '__main__':
    main()
