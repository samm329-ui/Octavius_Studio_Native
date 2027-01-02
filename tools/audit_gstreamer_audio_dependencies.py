"""Inspect Windows PE imports for the live reader's allowed GStreamer plugins.

Usage: python tools/audit_gstreamer_audio_dependencies.py --runtime <root> --output <json>
This is a static import audit. Dynamically loaded DLLs and packaged layouts
require separate runtime observation.
"""
import argparse
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile


def pe_imports(path):
    data = path.read_bytes()
    u16 = lambda p: struct.unpack_from('<H', data, p)[0]
    u32 = lambda p: struct.unpack_from('<I', data, p)[0]
    if data[:2] != b'MZ':
        raise ValueError('not a PE file')
    pe = u32(0x3c)
    if data[pe:pe + 4] != b'PE\0\0':
        raise ValueError('invalid PE signature')
    sections = u16(pe + 6)
    opt_size = u16(pe + 20)
    opt = pe + 24
    magic = u16(opt)
    if magic not in (0x10b, 0x20b):
        raise ValueError('unknown optional header')
    dirs = opt + (112 if magic == 0x20b else 96)
    section_table = opt + opt_size
    ranges = []
    for i in range(sections):
        s = section_table + 40 * i
        ranges.append((u32(s + 12), max(u32(s + 8), u32(s + 16)), u32(s + 20)))

    def offset(rva):
        for base, size, raw in ranges:
            if base <= rva < base + size:
                return raw + rva - base
        if rva < u32(opt + 60):
            return rva
        raise ValueError(f'unmapped RVA {rva:x}')

    def name(rva):
        pos = offset(rva)
        return data[pos:data.index(b'\0', pos)].decode('ascii').lower()

    result = set()
    rva = u32(dirs + 8)  # IMAGE_DIRECTORY_ENTRY_IMPORT
    if rva:
        pos = offset(rva)
        for _ in range(65536):
            fields = struct.unpack_from('<IIIII', data, pos)
            if not any(fields):
                break
            result.add(name(fields[3]))
            pos += 20
    # Delay imports use RVAs when the low attribute bit is set.
    rva = u32(dirs + 13 * 8)
    if rva:
        pos = offset(rva)
        for _ in range(65536):
            fields = struct.unpack_from('<IIIIIIII', data, pos)
            if not any(fields):
                break
            if fields[0] & 1:
                result.add(name(fields[1]))
            else:
                raise ValueError('VA-based delay imports require manual review')
            pos += 32
    return sorted(result)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--runtime', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--require-clean-package', action='store_true',
                        help='Fail if forbidden libraries are shipped anywhere in the inspected runtime')
    parser.add_argument('--static-only', action='store_true',
                        help='Use conventional Windows plugin filenames without starting GStreamer')
    args = parser.parse_args()
    root = args.runtime.resolve()
    source = Path(__file__).resolve().parents[1] / 'rust/export/crates/decoder/src/gstreamer_audio.rs'
    match = re.search(r'fn allowed_plugin\(.*?\n}', source.read_text(encoding='utf-8'), re.S)
    if not match:
        raise SystemExit('Cannot locate reader allowlist')
    plugins = re.findall(r'"([a-z0-9_-]+)"', match.group())
    env = os.environ.copy()
    app_dir = root.parent if (root.parent / 'gstreamer-1.0-0.dll').is_file() else None
    search = [root / 'bin'] + ([app_dir] if app_dir else [])
    env['PATH'] = os.pathsep.join(map(str, search)) + os.pathsep + env.get('PATH', '')
    env['GST_PLUGIN_PATH_1_0'] = str(root / 'lib/gstreamer-1.0')
    env['GST_PLUGIN_SYSTEM_PATH_1_0'] = ''
    env['GST_PLUGIN_SCANNER_1_0'] = str(root / 'libexec/gstreamer-1.0/gst-plugin-scanner.exe')
    registry = tempfile.TemporaryDirectory(prefix='octavius-gst-audit-')
    env['GST_REGISTRY'] = str(Path(registry.name) / 'registry.bin')
    inspect = root / 'bin/gst-inspect-1.0.exe'
    files = {p.name.lower(): p for folder in (*search, root / 'lib/gstreamer-1.0')
             for p in folder.glob('*.dll')}
    def label(path):
        return str(path.relative_to(root)) if path.is_relative_to(root) else '../' + path.name
    system = Path(os.environ.get('SystemRoot', 'C:/Windows')) / 'System32'
    forbidden = re.compile(r'^(gstlibav|avcodec|avformat|avutil|avfilter|avdevice|swresample|swscale|postproc|ffmpeg)', re.I)
    report = {'runtime': root.name, 'scope': 'static PE imports including RVA delay imports',
              'plugins': {}, 'dlls': {}, 'forbidden': [], 'unresolved': [], 'errors': [],
              'bundled_forbidden_files': sorted(str(p) for p in files.values() if forbidden.match(p.name))}
    for required in ('coreelements', 'playback', 'typefindfunctions', 'isomp4', 'matroska',
                     'wavparse', 'audioparsers', 'audioconvert', 'audioresample', 'app', 'videoconvertscale'):
        if not (root / 'lib/gstreamer-1.0' / f'gst{required}.dll').is_file():
            report['errors'].append(f'missing required plugin {required}')
    pending = []
    for plugin in plugins:
        if args.static_only:
            path = root / 'lib/gstreamer-1.0' / f'gst{plugin}.dll'
            report['plugins'][plugin] = str(path.relative_to(root)) if path.is_file() else None
            if path.is_file():
                pending.append(path)
            continue
        proc = subprocess.run([str(inspect), '--plugin', plugin], env=env, capture_output=True, text=True, errors='replace')
        filename = re.search(r'^\s*Filename\s+(.+)$', proc.stdout, re.M)
        if proc.returncode or not filename:
            report['plugins'][plugin] = None
            continue
        path = Path(filename.group(1).strip()).resolve()
        if not path.is_relative_to(root):
            report['errors'].append(f'{plugin}: outside runtime: {path}')
            continue
        report['plugins'][plugin] = str(path.relative_to(root))
        pending.append(path)
    seen = set()
    while pending:
        path = pending.pop()
        key = path.name.lower()
        if key in seen:
            continue
        seen.add(key)
        try:
            imports = pe_imports(path)
        except (ValueError, OSError, IndexError, struct.error) as exc:
            report['errors'].append(f'{path}: {exc}')
            continue
        report['dlls'][label(path)] = imports
        for dep in imports:
            if forbidden.match(dep):
                report['forbidden'].append({'from': key, 'import': dep})
            if dep in files:
                pending.append(files[dep])
            elif not (dep.startswith(('api-ms-win-', 'ext-ms-win-')) or (system / dep).exists()):
                report['unresolved'].append({'from': key, 'import': dep})
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(f"{len(plugins)} plugins, {len(report['dlls'])} DLLs, "
          f"{len(report['forbidden'])} forbidden imports, {len(report['unresolved'])} unresolved, "
          f"{len(report['errors'])} errors")
    registry.cleanup()
    return int(bool(not report['dlls'] or report['forbidden'] or report['unresolved'] or report['errors']
                    or (args.require_clean_package and report['bundled_forbidden_files'])))


if __name__ == '__main__':
    raise SystemExit(main())
