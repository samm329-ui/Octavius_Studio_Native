"""Build a lexical source inventory. Run from any directory with Python 3."""
from pathlib import Path
from collections import defaultdict, Counter
import csv
import hashlib
import re
import os
import tomllib
from functools import lru_cache

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
ROOTS = ('apps/editor-ui/src', 'apps/desktop/src-tauri/src', 'rust/engine/crates',
         'rust/export/crates', 'native/cef-host', 'connector/src')
SKIP = {'.git', 'node_modules', 'target', 'dist', 'vendor', 'fixtures', 'build',
        'out', '__snapshots__', 'bindings', 'third_party', 'third-party'}
EXT = {'.rs', '.ts', '.tsx', '.js', '.jsx', '.cpp', '.c', '.h', '.hpp', '.wgsl', '.glsl', '.json'}
DECL = re.compile(r'\b(?:pub(?:\([^)]*\))?\s+(?:async\s+)?fn|(?:async\s+)?fn|(?:export\s+(?:default\s+)?(?:async\s+)?function)|(?:export\s+(?:const|class|interface|type|enum)))\s+([A-Za-z_]\w*)')
CALL = re.compile(r'''["'](octavius_[a-z0-9_]+)["']''')
EVENT = re.compile(r'''["'](octavius://[^"'\s]+)["']''')
REG = re.compile(r'^\s*(octavius_[a-z0-9_]+),\s*$')
ATTR = re.compile(r'#\[\s*(?:tauri::)?command(?:\([^\]]*\))?\s*\]')
FN = re.compile(r'\b(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(octavius_\w+)')
TS_IMPORT = re.compile(r'''(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s*)["']([^"']+)["']''')
RS_MOD = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*;')
RS_CRATE_USE = re.compile(r'^\s*(?:pub\s+)?use\s+crate::([A-Za-z_][\w:]*)')

def rows(path, header, records):
    with (OUT / path).open('w', encoding='utf-8', newline='') as f:
        w = csv.writer(f, delimiter='\t', lineterminator='\n')
        w.writerow(header)
        w.writerows(records)

def cargo_index():
    manifests = [ROOT / 'apps/desktop/src-tauri/Cargo.toml']
    for base in ('rust/engine/crates', 'rust/export/crates'):
        manifests.extend(sorted((ROOT / base).glob('*/Cargo.toml')))
    workspaces = {}
    for base in ('rust/engine', 'rust/export'):
        p = ROOT / base / 'Cargo.toml'
        workspaces[p.parent] = tomllib.loads(p.read_text(encoding='utf-8-sig')).get('workspace', {}).get('dependencies', {})
    packages, deps = [], []
    for p in manifests:
        data = tomllib.loads(p.read_text(encoding='utf-8-sig'))
        name = data.get('package', {}).get('name')
        if not name:
            continue
        rel = p.relative_to(ROOT).as_posix()
        packages.append((name, rel))
        tables = [('', data)] + [(f'target:{target}', value) for target, value in data.get('target', {}).items()]
        for target, table in tables:
            for kind in ('dependencies', 'build-dependencies', 'dev-dependencies'):
                for alias, spec in table.get(kind, {}).items():
                    if not isinstance(spec, dict):
                        continue
                    origin = p.parent
                    if spec.get('workspace'):
                        ws = next((w for w in workspaces if w in p.parents), None)
                        if ws is None:
                            continue
                        spec = workspaces[ws].get(alias, {})
                        origin = ws
                    if not isinstance(spec, dict) or 'path' not in spec:
                        continue
                    dest = (origin / spec['path'] / 'Cargo.toml').resolve()
                    try:
                        dest = dest.relative_to(ROOT).as_posix()
                    except ValueError:
                        dest = str(dest)
                    deps.append((name, alias, kind, target or 'all', str(spec.get('optional', False)).lower(), dest))
    rows('crate-index.tsv', ('package','manifest'), sorted(packages))
    rows('crate-dependencies.tsv', ('from','alias','kind','target','optional','to_manifest'), sorted(deps))

def source_edges(paths):
    known = set(paths)
    edges = set()
    ts_ext = ('', '.ts', '.tsx', '.js', '.jsx', '/index.ts', '/index.tsx', '/index.js')
    rs_ext = ('', '.rs', '/mod.rs')
    @lru_cache(maxsize=None)
    def resolve_ts(base):
        for ext in ts_ext:
            candidate = Path(str(base) + ext)
            try:
                rel = candidate.resolve().relative_to(ROOT).as_posix()
            except ValueError:
                continue
            if rel in known:
                return rel
        return None
    @lru_cache(maxsize=None)
    def resolve_rs(base):
        for ext in rs_ext:
            candidate = Path(str(base) + ext)
            try:
                rel = candidate.resolve().relative_to(ROOT).as_posix()
            except ValueError:
                continue
            if rel in known:
                return rel
        return None
    @lru_cache(maxsize=None)
    def crate_src(folder):
        return next((q / 'src' for q in (folder, *folder.parents) if (q / 'Cargo.toml').is_file()), None)
    for rel in paths:
        p = ROOT / rel
        if p.suffix not in ('.rs', '.ts', '.tsx', '.js', '.jsx'):
            continue
        lines = p.read_text(encoding='utf-8-sig', errors='replace').splitlines()
        crate_root = None
        if p.suffix == '.rs':
            crate_root = crate_src(p.parent)
        for n, line in enumerate(lines, 1):
            if re.match(r'^\s*(//|/\*|\*)', line):
                continue
            if p.suffix != '.rs':
                for match in TS_IMPORT.finditer(line):
                    spec = match.group(1)
                    if spec.startswith('.'):
                        target = resolve_ts(p.parent / spec)
                    elif spec.startswith('@/') and rel.startswith('apps/editor-ui/src/'):
                        target = resolve_ts(ROOT / 'apps/editor-ui/src' / spec[2:])
                    else:
                        continue
                    if target:
                        edges.add((rel, n, 'ts-import', spec, target))
            else:
                m = RS_MOD.match(line)
                if m:
                    parent = p.parent if p.name in ('lib.rs', 'main.rs', 'mod.rs') else p.with_suffix('')
                    target = resolve_rs(parent / m.group(1))
                    if target:
                        edges.add((rel, n, 'rust-mod', m.group(1), target))
                m = RS_CRATE_USE.match(line)
                if m and crate_root:
                    parts = m.group(1).rstrip(':').split('::')
                    for end in range(len(parts), 0, -1):
                        target = resolve_rs(crate_root.joinpath(*parts[:end]))
                        if target:
                            edges.add((rel, n, 'rust-crate-use', m.group(1), target))
                            break
    rows('source-edges.tsv', ('from','line','kind','specifier','resolved_candidate'), sorted(edges))

def main():
    files, commands, mentions, events = [], defaultdict(list), defaultdict(list), defaultdict(list)
    registration = set()
    app = ROOT / 'apps/desktop/src-tauri/src/app.rs'
    in_macro = app.read_text(encoding='utf-8-sig').split('macro_rules! octavius_registered_commands', 1)[1].split('pub fn run()', 1)[0]
    registration.update(m.group(1) for line in in_macro.splitlines() if (m := REG.match(line)))
    inventory = []
    for base in ROOTS:
        for folder, dirs, names in os.walk(ROOT / base):
            dirs[:] = sorted(d for d in dirs if d not in SKIP or
                             (d == 'vendor' and Path(folder).relative_to(ROOT).as_posix() == 'rust/export/crates/renderer/src'))
            for name in sorted(names):
                p = Path(folder) / name
                if p.suffix.lower() not in EXT:
                    continue
                rel = p.relative_to(ROOT).as_posix()
                raw = p.read_bytes()
                s = raw.decode('utf-8-sig', errors='replace')
                lines = s.splitlines()
                kind = ('data' if p.suffix == '.json' else 'test' if re.search(r'(^|/)(tests?|__tests__)(/|\.)|[._](test|spec)\.', rel)
                        else 'vendored-source' if '/src/vendor/' in rel else 'source')
                symbols = []
                for n, line in enumerate(lines, 1):
                    # Lexical candidates only. Skip ordinary comment-only lines.
                    if re.match(r'^\s*(//|/\*|\*|#\s)', line):
                        continue
                    symbols.extend(f'{m.group(1)}@{n}' for m in DECL.finditer(line))
                    for m in CALL.finditer(line):
                        mentions[m.group(1)].append(f'{rel}:{n}')
                    for m in EVENT.finditer(line):
                        events[m.group(1)].append(f'{rel}:{n}')
                if p.suffix == '.rs':
                    for a in ATTR.finditer(s):
                        tail = s[a.end():a.end()+450]
                        m = FN.search(tail)
                        if m and not re.search(r'\bfn\s+\w+', tail[:m.start()]):
                            n = s.count('\n', 0, a.end()+m.start()) + 1
                            commands[m.group(1)].append(f'{rel}:{n}')
                inventory.append((rel, kind, len(lines), hashlib.sha256(raw).hexdigest(), ' '.join(symbols)))
    rows('source-index.tsv', ('path','kind','lines','sha256','declarations_name_at_line'), inventory)
    rows('ipc-index.tsv', ('command','in_registration_macro','command_attribute_candidates','quoted_source_mentions'),
         ((k, 'yes' if k in registration else 'no', ' | '.join(commands[k]), ' | '.join(mentions[k]))
          for k in sorted(set(commands) | set(mentions) | registration)))
    rows('event-index.tsv', ('event_literal','source_locations'),
         ((k, ' | '.join(v)) for k,v in sorted(events.items())))
    cargo_index()
    source_edges([row[0] for row in inventory])
    print(f'{len(inventory)} files, {len(registration)} registration names, {len(events)} event literals')
    print(dict(Counter(row[0].split('/')[0] for row in inventory)))

if __name__ == '__main__':
    main()
