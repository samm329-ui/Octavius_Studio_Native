"""Run isolated cold-registry live-reader trials without a job memory cap."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--exe', type=Path, required=True)
    p.add_argument('--runtime', type=Path, required=True)
    p.add_argument('--sources', type=Path, nargs='+', required=True)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--trials', type=int, default=3)
    p.add_argument('--timeout', type=float, default=60)
    a = p.parse_args()
    if os.name != 'nt' or a.trials < 1 or a.timeout <= 0:
        p.error('requires Windows and positive trial count and timeout')
    if not a.exe.is_file() or not a.runtime.is_dir() or not all(s.is_file() for s in a.sources):
        p.error('missing executable, runtime or sources')
    a.output.mkdir(parents=True, exist_ok=True)
    runtime = a.runtime.resolve()
    results = []
    for trial in range(a.trials):
        with tempfile.TemporaryDirectory(prefix='octavius-cold-gst-') as td:
            env = os.environ.copy()
            env.update(PATH=str(runtime / 'bin') + os.pathsep + env.get('PATH', ''),
                GST_REGISTRY=str(Path(td) / 'registry.bin'),
                GST_PLUGIN_PATH=str(runtime / 'lib/gstreamer-1.0'),
                GST_PLUGIN_PATH_1_0=str(runtime / 'lib/gstreamer-1.0'),
                GST_PLUGIN_SYSTEM_PATH='', GST_PLUGIN_SYSTEM_PATH_1_0='',
                GST_PLUGIN_SCANNER_1_0=str(runtime / 'libexec/gstreamer-1.0/gst-plugin-scanner.exe'),
                OCTAVIUS_LIVE_AUDIO_READER='gstreamer',
                OCTAVIUS_STRESS_SOURCES=json.dumps([str(s.resolve()) for s in a.sources]))
            for key in ('OCTAVIUS_STRESS_RECOVERY_DIR', 'OCTAVIUS_STRESS_EXPECT_DEFERRED'):
                env.pop(key, None)
            start = time.monotonic()
            try:
                run = subprocess.run([str(a.exe.resolve()), '3', '4'], env=env, capture_output=True,
                                     timeout=a.timeout)
                code, stdout, stderr = run.returncode, run.stdout, run.stderr
            except subprocess.TimeoutExpired as e:
                code, stdout, stderr = None, e.stdout or b'', e.stderr or b''
            (a.output / f'{trial + 1}-stdout.jsonl').write_bytes(stdout)
            (a.output / f'{trial + 1}-stderr.log').write_bytes(stderr)
            rows = []
            for line in stdout.decode('utf-8', 'replace').splitlines():
                try: rows.append(json.loads(line))
                except ValueError: pass
            summary = next((r for r in rows if r.get('event') == 'summary'), {})
            results.append(dict(trial=trial + 1, exit_code=code, elapsed_ms=round((time.monotonic()-start)*1000),
                                failures=summary.get('failures'), passed=code == 0 and summary.get('failures') == 0))
        (a.output / 'summary.json').write_text(json.dumps(results, indent=2), encoding='utf-8')
    print(json.dumps(results))
    return int(any(not r['passed'] for r in results))


if __name__ == '__main__':
    raise SystemExit(main())
