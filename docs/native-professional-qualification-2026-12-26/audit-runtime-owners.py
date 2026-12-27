"""Inventory native worker and subprocess creation sites without executing them."""
import collections
import json
import os
from pathlib import Path
import re

here = Path(__file__).parent
roots = [Path('apps/desktop/src-tauri/src'), Path('rust/engine/crates'), Path('rust/export/crates')]
patterns = {
    'supervised_thread': r'\.spawn_thread\s*\(',
    'blocking_worker': r'\b(?:tokio::task::|tokio::)?spawn_blocking\s*\(',
    'async_task': r'\b(?:tokio::spawn|tauri::async_runtime::spawn)\s*\(',
    'thread': r'\b(?:std::thread::spawn|thread::spawn|thread::Builder::new|std::thread::Builder::new)\s*\(',
    'process_constructor': r'\b(?:std::process::Command::new|(?:StdCommand|Command|ProcessCommand)::new)\s*\(',
}
regex = re.compile('|'.join(f'(?P<{k}>{v})' for k,v in patterns.items()))
counts = collections.Counter()
by_owner = collections.defaultdict(collections.Counter)
with (here / 'runtime-owner-sites.jsonl').open('w', encoding='utf-8') as out:
    for root in roots:
        for parent, dirs, files in os.walk(root):
            dirs[:] = sorted(d for d in dirs if d not in ('target', 'node_modules', '.git', 'tests', 'benches'))
            for name in sorted(files):
                if not name.endswith('.rs') or name == 'tests.rs' or name.endswith('_tests.rs'):
                    continue
                file = Path(parent) / name
                content = file.read_text(encoding='utf-8-sig')
                owner = 'desktop-shell' if root == roots[0] else '/'.join(file.parts[:4])
                for match in regex.finditer(content):
                    line = content.count('\n', 0, match.start()) + 1
                    excerpt = content[match.start():match.start()+160].split('\n')[0]
                    row = dict(file=file.as_posix(), line=line, owner=owner, kind=match.lastgroup,
                               excerpt=excerpt)
                    counts[match.lastgroup] += 1
                    by_owner[owner][match.lastgroup] += 1
                    out.write(json.dumps(row, ensure_ascii=False) + '\n')
summary = dict(note='Lexical call-site inventory, including inline test modules and possible comments. '
                    'Excludes tests directories. Does not establish reachability, thread count or execution.',
               counts=dict(counts), owners={k:dict(v) for k,v in sorted(by_owner.items())})
(here / 'runtime-owner-summary.json').write_text(json.dumps(summary, indent=2)+'\n', encoding='utf-8')
print(json.dumps(dict(counts=counts, owners=len(by_owner))))
