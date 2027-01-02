"""Stage a Windows GStreamer candidate without libav. Never modifies the SDK.

Static PE closure is necessary but cannot prove dynamic dependencies or codec
coverage. Run desktop and installed-package qualification before promotion.
The destination must not exist.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil

from audit_gstreamer_audio_dependencies import pe_imports

FORBIDDEN = re.compile(r'^(gstlibav|avcodec|avformat|avutil|avfilter|avdevice|swresample|swscale|postproc|ffmpeg)', re.I)
REQUIRED = ('coreelements', 'playback', 'typefindfunctions', 'isomp4', 'matroska',
            'wavparse', 'audioparsers', 'flac', 'mpg123', 'opus', 'ogg', 'vorbis',
            'id3demux', 'audioconvert', 'audioresample', 'mediafoundation',
            'app', 'videoconvertscale')
# Keep discovery bounded. Additional codecs require explicit qualification.
OPTIONAL = ('d3d11', 'openh264', 'vpx', 'dav1d', 'av1', 'videoparsersbad',
            'jpeg', 'png', 'imagefreeze', 'libvisual', 'directsound', 'wasapi',
            'mpegtsdemux', 'avi', 'rawparse', 'audiomixer', 'volume', 'videofilter',
            'subparse', 'subenc', 'assrender', 'timecode')


def stage(root, dest):
    if dest.exists() or dest == root or root in dest.parents:
        raise ValueError('destination must be new and outside the SDK')
    bin_dir = root / 'bin'
    plugins = root / 'lib/gstreamer-1.0'
    scanner = root / 'libexec/gstreamer-1.0/gst-plugin-scanner.exe'
    files = {p.name.lower(): p for p in bin_dir.glob('*.dll')}
    system = Path(os.environ.get('SystemRoot', 'C:/Windows')) / 'System32'
    cache = {}

    def closure(start):
        pending, found = [start], set()
        while pending:
            path = pending.pop()
            if path.name.lower() in found:
                continue
            if FORBIDDEN.match(path.name):
                raise ValueError(f'forbidden {path.name}')
            found.add(path.name.lower())
            if path not in cache:
                cache[path] = pe_imports(path)
            for dep in cache[path]:
                if FORBIDDEN.match(dep):
                    raise ValueError(f'{path.name} imports {dep}')
                if dep in files:
                    pending.append(files[dep])
                elif not (dep.startswith(('api-ms-win-', 'ext-ms-win-')) or (system / dep).is_file()):
                    raise ValueError(f'{path.name} has unresolved import {dep}')
        return found

    selected, skipped, needed = {}, {}, set()
    for plugin in sorted(plugins.glob('*.dll')):
        if plugin.name.lower() not in {f'gst{name}.dll' for name in REQUIRED + OPTIONAL}:
            skipped[plugin.name] = 'outside candidate plugin set'
            continue
        try:
            deps = closure(plugin)
            selected[plugin.name.lower()] = plugin
            needed.update(deps)
        except (ValueError, OSError, IndexError) as exc:
            skipped[plugin.name] = str(exc)
    missing = [f'gst{name}.dll' for name in REQUIRED if f'gst{name}.dll' not in selected]
    if missing:
        raise ValueError(f'required plugins unavailable: {missing}')
    needed.update(closure(scanner))
    # The shell imports GStreamer libraries before main, independently of plugins.
    for name, path in files.items():
        if name.startswith(('gstreamer-', 'gst')) and not FORBIDDEN.match(name):
            needed.update(closure(path))
    dest.mkdir(parents=True)
    (dest / 'bin').mkdir()
    (dest / 'lib/gstreamer-1.0').mkdir(parents=True)
    (dest / 'libexec/gstreamer-1.0').mkdir(parents=True)
    for name in sorted(needed):
        if name in files:
            shutil.copy2(files[name], dest / 'bin' / files[name].name)
    for plugin in selected.values():
        shutil.copy2(plugin, dest / 'lib/gstreamer-1.0' / plugin.name)
    shutil.copy2(scanner, dest / 'libexec/gstreamer-1.0' / scanner.name)
    return {'selected_plugins': sorted(selected), 'skipped_plugins': skipped,
            'runtime_dlls': sorted(n for n in needed if n in files),
            'qualification': 'static imports only, dynamic loading and codec coverage unverified'}


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--sdk', type=Path, required=True)
    p.add_argument('--destination', type=Path, required=True)
    p.add_argument('--manifest', type=Path, required=True)
    args = p.parse_args()
    report = stage(args.sdk.resolve(), args.destination.resolve())
    args.manifest.parent.mkdir(parents=True, exist_ok=True)
    args.manifest.write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(f"staged {len(report['selected_plugins'])} plugins, {len(report['runtime_dlls'])} DLLs")


if __name__ == '__main__':
    main()
