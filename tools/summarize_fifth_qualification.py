"""Summarize isolated desktop trials without treating sampled metrics as proof."""
import argparse
import json
from pathlib import Path
from statistics import median

from summarize_desktop_audio_qualification import summarize


def rows(path):
    return [json.loads(line) for line in path.read_text(encoding='utf-8').splitlines() if line]


def main():
    p = argparse.ArgumentParser()
    p.add_argument('folder', type=Path)
    a = p.parse_args()
    trials = []
    for folder in sorted(a.folder.glob('trial-*')):
        result = {'trial': folder.name}
        for reader in ('legacy', 'gstreamer'):
            stats = summarize(folder, reader)
            playback = rows(folder / f'{reader}-playback.jsonl')
            loop = rows(folder / f'{reader}-loopback.jsonl')
            packets = [r for r in loop if r.get('event') == 'packet']
            stats['first_sink_presented_ms'] = next((r.get('observed_ms') for r in playback
                                                     if r.get('event') == 'first_sink_presented'), None)
            stats['loopback_packets'] = len(packets)
            stats['loopback_discontinuities'] = sum(r['discontinuity'] for r in packets)
            stats['loopback_max_rms'] = max((r['rms'] for r in packets), default=None)
            stats['loopback_tone_packet_fraction'] = round(sum(max(r['tone_strength'].values(), default=0) > 0.002
                for r in packets) / len(packets), 4) if packets else None
            stats['loopback_max_packet_gap_ms'] = max((b['elapsed_ms'] - a['elapsed_ms']
                for a, b in zip(packets, packets[1:])), default=None)
            modules = json.loads((folder / f'{reader}-modules.json').read_text(encoding='utf-8'))
            stats['forbidden_module_samples'] = sorted({path for _, path in modules['sampled_modules']
                if Path(path).name.lower().startswith(('gstlibav', 'avcodec', 'avformat', 'avutil',
                                                        'avfilter', 'swresample', 'swscale'))})
            result[reader] = stats
        trials.append(result)
    medians = {}
    for reader in ('legacy', 'gstreamer'):
        medians[reader] = {}
        for key in ('first_new_frame_ms', 'first_sink_presented_ms', 'peak_tree_private_bytes',
                    'max_valid_drift_us', 'render_underruns_last', 'loopback_discontinuities'):
            values = [t[reader][key] for t in trials if t[reader].get(key) is not None]
            medians[reader][key] = median(values) if values else None
    output = {'trials': trials, 'medians': medians,
              'limits': 'Presentation acknowledgments and WASAPI endpoint mix are proxies. '
                        'Module sampling can miss transient loads. No acoustic measurement.'}
    (a.folder / 'qualification-summary.json').write_text(json.dumps(output, indent=2), encoding='utf-8')
    print(json.dumps(medians, indent=2))


if __name__ == '__main__':
    main()
