"""Index repository-local Cargo dependency edges, excluding dev dependencies."""
from pathlib import Path
import os
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
workspaces = [ROOT / 'rust/engine', ROOT / 'rust/export', ROOT / 'apps/desktop/src-tauri']
manifests = [workspaces[2] / 'Cargo.toml']
for ws in workspaces[:2]:
    manifests += list((ws / 'crates').glob('*/Cargo.toml'))

def read(p):
    return tomllib.loads(p.read_text(encoding='utf-8'))

packages = {}
for p in manifests:
    data = read(p)
    if 'package' in data:
        packages[p.parent.resolve()] = data['package']['name']

lines = ['# Native crate dependency map', '',
         'Direct repository-local Cargo dependencies in normal and target-specific dependency tables. '
         'Optional edges are marked. This is a build dependency map, not a runtime call graph. '
         'Dev and build dependencies are excluded. Vendored dependencies outside the indexed crate directories are omitted.', '',
         '| Crate | Local dependencies | Manifest |', '|---|---|---|']
for folder, name in sorted(packages.items(), key=lambda x: x[1]):
    manifest = folder / 'Cargo.toml'
    data = read(manifest)
    ws = next((w for w in workspaces if folder.is_relative_to(w)), None)
    ws_data = read(ws / 'Cargo.toml').get('workspace', {}).get('dependencies', {}) if ws else {}
    tables = [data.get('dependencies', {})]
    tables += [v.get('dependencies', {}) for v in data.get('target', {}).values()]
    deps = set()
    for table in tables:
        for alias, spec in table.items():
            if not isinstance(spec, dict):
                continue
            base = folder
            optional = spec.get('optional', False)
            if spec.get('workspace'):
                spec = ws_data.get(alias, {})
                base = ws
            if not isinstance(spec, dict) or 'path' not in spec:
                continue
            target = (base / spec['path']).resolve()
            if target in packages:
                deps.add((packages[target], optional))
    rel = Path(os.path.relpath(manifest, HERE)).as_posix()
    desc = ', '.join('`' + dep + '`' + (' (optional)' if opt else '') for dep, opt in sorted(deps)) or 'None indexed'
    lines.append(f'| `{name}` | {desc} | [Cargo.toml]({rel}) |')
(HERE / 'crate-map.md').write_text('\n'.join(lines), encoding='utf-8')
print(f'Indexed {len(packages)} local crates')
