"""Join bounded control traces to command factories as source-review candidates."""
import json
from collections import defaultdict
from pathlib import Path

root = Path(__file__).parent
commands = json.loads((root / 'command-contract-index.json').read_text(encoding='utf-8'))['records']
factories = defaultdict(list)
for wire, command in commands.items():
    for factory in command['factories']:
        factories[factory['name']].append((wire, factory))

counts = dict(controls=0, with_candidates=0, with_bridge_candidates=0,
              unresolved=0, truncated=0)
reverse = defaultdict(list)
with (root / 'control-import-traces.jsonl').open(encoding='utf-8') as source, \
     (root / 'control-command-candidates.jsonl').open('w', encoding='utf-8') as output:
    for line in source:
        control = json.loads(line)
        counts['controls'] += 1
        counts['unresolved'] += bool(control['unresolved'])
        counts['truncated'] += bool(control['truncated'])
        matches = []
        bridges = []
        for call in control['calls']:
            for wire, factory in factories.get(call['callee'], []):
                matches.append(dict(wire=wire, factory=factory, call=call))
            if any(term in call['callee'].lower() for term in ('dispatch', 'invoke', 'commit', 'native')):
                bridges.append(call)
        counts['with_candidates'] += bool(matches)
        counts['with_bridge_candidates'] += bool(bridges)
        identity = {key: control[key] for key in ('file', 'line', 'offset', 'event', 'owner')}
        for wire in sorted({match['wire'] for match in matches}):
            reverse[wire].append(identity)
        output.write(json.dumps(dict(**identity, command_candidates=matches,
                                     bridge_candidates=bridges, unresolved=control['unresolved'],
                                     truncated=control['truncated']), ensure_ascii=False) + '\n')

(root / 'command-control-candidates.json').write_text(
    json.dumps(dict(note='Lexical candidates from bounded traces, not verified dispatches.',
                    counts=counts, commands=reverse), indent=2, ensure_ascii=False) + '\n',
    encoding='utf-8')
print(json.dumps(counts))
