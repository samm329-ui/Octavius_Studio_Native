"""Run the headless native session stress example and sample its process tree.

Requires psutil and the GStreamer runtime on PATH. The example does not open
an audio device. Run with --help for arguments.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

from measure_process_tree import sample_tree


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--exe', required=True, type=Path)
    parser.add_argument('--runtime', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--iterations', default=100, type=int)
    parser.add_argument('--clips', default=1, type=int)
    parser.add_argument('--reader', choices=('legacy', 'gstreamer'), default='gstreamer')
    args = parser.parse_args()
    if args.iterations < 1 or not 1 <= args.clips <= 16:
        parser.error('iterations must be positive and clips must be in 1..16')
    args.output.mkdir(parents=True, exist_ok=True)
    stem = args.output / f'window-release-{args.reader}-{args.clips}'
    env = os.environ.copy()
    env['PATH'] = str(args.runtime.resolve() / 'bin') + os.pathsep + env.get('PATH', '')
    if args.reader == 'gstreamer':
        env['OCTAVIUS_LIVE_AUDIO_READER'] = 'gstreamer'
    else:
        env.pop('OCTAVIUS_LIVE_AUDIO_READER', None)
    env['OCTAVIUS_AUDIO_DIAGNOSTICS'] = '1'
    count = peak_rss = peak_private = 0
    with Path(str(stem) + '.jsonl').open('wb') as out, \
         Path(str(stem) + '-diagnostics.log').open('wb') as err, \
         Path(str(stem) + '-tree.jsonl').open('w', encoding='utf-8') as tree:
        process = subprocess.Popen([str(args.exe.resolve()), str(args.iterations), str(args.clips)],
                                   env=env, stdout=out, stderr=err)
        start = time.monotonic()
        while process.poll() is None:
            sample = sample_tree(process.pid)
            if sample:
                sample['elapsed_ms'] = (time.monotonic() - start) * 1000
                tree.write(json.dumps(sample) + '\n')
                count += 1
                peak_rss = max(peak_rss, sample['rss_sum_bytes'])
                peak_private = max(peak_private, sample['private_sum_bytes'])
            time.sleep(0.02)
        status = process.wait()
    print(json.dumps({'exit_code': status, 'samples': count,
                      'peak_sampled_rss_sum_bytes': peak_rss,
                      'peak_sampled_private_sum_bytes': peak_private}))
    return int(status != 0 or count == 0)


if __name__ == '__main__':
    raise SystemExit(main())
