from pathlib import Path
import re
from collections import defaultdict

ROOT = Path(__file__).resolve().parents[2]
OUT = Path(__file__).resolve().parent
REG = ROOT / 'apps/desktop/src-tauri/src/app.rs'
text = REG.read_text(encoding='utf-8')
start = text.index('tauri::generate_handler![')
end = text.index('\n        ]', start)
names = list(dict.fromkeys(re.findall(r'^\s*(octavius_\w+)\s*,', text[start:end], re.M)))
defs = defaultdict(list)
refs = defaultdict(list)
native = ROOT / 'apps/desktop/src-tauri/src'
ui = ROOT / 'apps/editor-ui/src'
for p in native.rglob('*.rs'):
    if any(x in p.parts for x in ('tests', 'target')) or p.name.endswith('_tests.rs'):
        continue
    for n, line in enumerate(p.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
        m = re.search(r'\bfn\s+(octavius_\w+)\s*\(', line)
        if m:
            defs[m[1]].append((p, n))
for p in ui.rglob('*'):
    if p.suffix not in ('.ts', '.tsx') or p.name.endswith('.d.ts') or '.test.' in p.name:
        continue
    for n, line in enumerate(p.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
        if line.lstrip().startswith(('//', '*', '/*')):
            continue
        for name in set(re.findall(r'[\"\'](octavius_\w+)[\"\']', line)):
            refs[name].append((p, n))

def link(p, n):
    import os
    rel = Path(os.path.relpath(p, OUT)).as_posix()
    return f'[{p.name}:{n}]({rel}#L{n})'

def unique_files(items):
    seen = set()
    for p, n in items:
        if p not in seen:
            seen.add(p)
            yield p, n

lines = ['# Registered desktop commands', '',
         'Generated from the Tauri handler list, Rust function definitions and literal frontend references. '
         'A literal reference may be a wrapper, constant or other non-call use. Dynamic strings and indirect callers may be absent. '
         'Registration does not prove runtime reachability. Test-only definitions are excluded where identifiable.', '',
         f'{len(names)} unique registered names. Each link opens the source line.', '']
groups = defaultdict(list)
for name in names:
    ds = defs[name]
    group = ds[0][0].stem if ds else 'unresolved-definition'
    if group == 'mod': group = ds[0][0].parent.name
    groups[group].append(name)
for group in sorted(groups):
    lines += [f'## {group}', '', '| Command | Rust definition | Frontend literal references |', '|---|---|---|']
    for name in groups[group]:
        d = ', '.join(link(p, n) for p, n in defs[name]) or 'Not located by scan'
        r = ', '.join(link(p, n) for p, n in unique_files(refs[name])) or 'No literal found'
        lines.append(f'| `{name}` | {d} | {r} |')
    lines.append('')
(OUT / 'command-index.md').write_text('\n'.join(lines), encoding='utf-8')
print(f'{len(names)} registered commands, {sum(bool(defs[n]) for n in names)} definitions, {sum(bool(refs[n]) for n in names)} with UI literals')

events = defaultdict(lambda: {'native': [], 'ui': []})
for side, base, suffixes in [('native', native, {'.rs'}), ('ui', ui, {'.ts', '.tsx'})]:
    for p in base.rglob('*'):
        if p.suffix not in suffixes or any(x in p.parts for x in ('tests', 'target')):
            continue
        for n, line in enumerate(p.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
            if line.lstrip().startswith(('//', '*', '/*')):
                continue
            for name in set(re.findall(r'["\'](octavius://[\w-]+)["\']', line)):
                events[name][side].append((p, n))
event_lines = ['# Event literal index', '',
               'Literal source references to event names. A reference can be a constant, emitter, listener or test helper. '
               'Names assembled dynamically are not included. Inspect the linked lines to confirm direction.', '',
               '| Event | Native references | Frontend references |', '|---|---|---|']
for name, sides in sorted(events.items()):
    native_links = ', '.join(link(p, n) for p, n in unique_files(sides['native'])) or 'None found'
    ui_links = ', '.join(link(p, n) for p, n in unique_files(sides['ui'])) or 'None found'
    event_lines.append(f'| `{name}` | {native_links} | {ui_links} |')
(OUT / 'event-index.md').write_text('\n'.join(event_lines), encoding='utf-8')
print(f'{len(events)} event names indexed')
