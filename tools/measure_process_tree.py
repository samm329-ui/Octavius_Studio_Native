"""Sample a Windows application and its descendants. Requires psutil.

Usage: python tools/measure_process_tree.py --pid 1234 --seconds 60 --output metrics.jsonl
The root must be the desktop shell, so WebView2 and media child processes are included.
RSS sums may double-count shared pages. Sampling can miss short-lived children.
"""
import argparse
import json
import time

import psutil


def sample_tree(pid):
    try:
        root = psutil.Process(pid)
        processes = [root] + root.children(recursive=True)
    except (psutil.Error, OSError):
        return None
    rss = private = 0
    members = []
    for proc in processes:
        try:
            memory = proc.memory_info()
            cpu = proc.cpu_times()
            rss += memory.rss
            private += getattr(memory, 'private', 0)
            members.append({'pid': proc.pid, 'created': proc.create_time(), 'name': proc.name(),
                            'rss_bytes': memory.rss, 'private_bytes': getattr(memory, 'private', None),
                            'cpu_seconds': cpu.user + cpu.system})
        except (psutil.Error, OSError):
            continue
    return {'rss_sum_bytes': rss, 'private_sum_bytes': private, 'members': members}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--pid', required=True, type=int)
    parser.add_argument('--seconds', type=float, default=60)
    parser.add_argument('--interval-ms', type=float, default=50)
    parser.add_argument('--output', required=True)
    args = parser.parse_args()
    if args.seconds <= 0 or args.interval_ms <= 0:
        parser.error('duration and interval must be positive')
    start = time.monotonic()
    peak_rss = peak_private = count = 0
    previous, cpu_total = {}, 0.0
    with open(args.output, 'w', encoding='utf-8') as out:
        while time.monotonic() - start < args.seconds:
            sample = sample_tree(args.pid)
            if sample is None:
                break
            for member in sample['members']:
                key = (member['pid'], member['created'])
                if key in previous:
                    cpu_total += max(0, member['cpu_seconds'] - previous[key])
                elif count:
                    cpu_total += member['cpu_seconds']
                previous[key] = member['cpu_seconds']
            peak_rss = max(peak_rss, sample['rss_sum_bytes'])
            peak_private = max(peak_private, sample['private_sum_bytes'])
            sample['elapsed_ms'] = (time.monotonic() - start) * 1000
            out.write(json.dumps(sample) + '\n')
            out.flush()
            count += 1
            time.sleep(args.interval_ms / 1000)
    print(json.dumps({'samples': count, 'peak_sampled_rss_sum_bytes': peak_rss,
                      'peak_sampled_private_sum_bytes': peak_private, 'observed_cpu_seconds': cpu_total}))
    return int(count == 0)


if __name__ == '__main__':
    raise SystemExit(main())
