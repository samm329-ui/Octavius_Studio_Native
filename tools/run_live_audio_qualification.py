"""Run the live-reader comparison and isolated-process benchmarks on Windows.

Build ner-audio's live_reader_qualify example first. Each benchmark trial uses
a fresh process. Generated AAC fixtures exercise encoder delay and seeking;
provide real media with --case to qualify a representative corpus as well.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def run_with_tree_memory(command, env):
    from measure_process_tree import sample_tree
    peak_rss = peak_private = samples = 0
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        process = subprocess.Popen(command, env=env, stdout=stdout, stderr=stderr)
        while process.poll() is None:
            sample = sample_tree(process.pid)
            if sample:
                peak_rss = max(peak_rss, sample['rss_sum_bytes'])
                peak_private = max(peak_private, sample['private_sum_bytes'])
                samples += 1
            time.sleep(0.02)
        stdout.seek(0)
        stderr.seek(0)
        result = subprocess.CompletedProcess(command, process.returncode,
            stdout.read().decode('utf-8', 'replace'), stderr.read().decode('utf-8', 'replace'))
    return result, {'peak_sampled_rss_sum_bytes': peak_rss,
                    'peak_sampled_private_sum_bytes': peak_private, 'samples': samples, 'interval_ms': 20}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--exe', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--case', nargs=3, action='append', default=[], metavar=('FILE', 'START_MS', 'END_MS'))
    parser.add_argument('--generate-aac', action='store_true')
    parser.add_argument('--trials', type=int, default=3)
    parser.add_argument('--tree-memory', action='store_true', help='Sample process-tree memory with psutil')
    args = parser.parse_args()
    if args.trials < 1 or not (args.case or args.generate_aac):
        parser.error('provide at least one case or --generate-aac and a positive trial count')
    env = os.environ.copy()
    env['PATH'] = str(args.runtime.resolve() / 'bin') + os.pathsep + env.get('PATH', '')
    env.pop('OCTAVIUS_QUALIFY_MODULES', None)
    exe = str(args.exe.resolve())
    args.output.parent.mkdir(parents=True, exist_ok=True)
    failures = 0
    with tempfile.TemporaryDirectory(prefix='octavius-aac-qualify-') as temp, args.output.open('w', encoding='utf-8') as out:
        cases = [(Path(p).resolve(), start, end, str(p)) for p, start, end in args.case]
        if args.generate_aac:
            for rate, channels, ext in [(44100, 1, 'm4a'), (48000, 2, 'm4a'), (32000, 1, 'aac')]:
                path = Path(temp) / f'aac-{rate}hz-{channels}ch.{ext}'
                source = f'aevalsrc=0.2*sin(2*PI*(220*t+30*t*t)):s={rate}:d=8'
                subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', source,
                                '-ac', str(channels), '-c:a', 'aac', '-b:a', '128k', str(path)], check=True)
                cases.extend((path, str(start), str(end), path.name) for start, end in
                             [(0, 250), (125, 375), (3500, 4500), (7000, 7500)])
        for path, start, end, label in cases:
            for mode, trial in [('compare', 0)] + [(mode, i) for mode in ('legacy', 'gstreamer') for i in range(args.trials)]:
                command = [exe, mode, str(path), start, end, '1']
                tree = None
                if args.tree_memory:
                    result, tree = run_with_tree_memory(command, env)
                else:
                    result = subprocess.run(command, env=env, capture_output=True, text=True, errors='replace')
                row = {'case': label, 'start_ms': float(start), 'end_ms': float(end), 'mode': mode, 'trial': trial}
                if tree is not None:
                    row['tree_memory'] = tree
                if result.returncode:
                    row.update(error=result.stderr.strip(), exit_code=result.returncode)
                    failures += 1
                else:
                    row['result'] = json.loads(result.stdout.strip().splitlines()[-1])
                    row['result']['file'] = label
                    if mode == 'compare' and not row['result'].get('parity_pass', False):
                        failures += 1
                out.write(json.dumps(row) + '\n')
                out.flush()
    print(f'Qualification complete with {failures} failed invocations: {args.output}')
    return int(failures > 0)


if __name__ == '__main__':
    raise SystemExit(main())
