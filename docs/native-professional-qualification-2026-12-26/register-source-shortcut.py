"""Register the focused Source Monitor modifier test."""
import json
from pathlib import Path

path = Path(__file__).with_name("stage-register.json")
data = json.loads(path.read_text(encoding="utf-8"))
name = "source-monitor-modified-i"
stages = [
    ("input", "confirmed", "Ctrl+I on focused Source Monitor", "browser key event"),
    ("producer", "defective", "source root handled Ctrl+I as plain I", "React key handler"),
    ("transport", "confirmed", "default prevented and source mark dispatched", "mock Tauri IPC"),
    ("consumer", "confirmed", "native source review inMs=0", "native project"),
    ("presentation", "partial", "source range projection inMs=0", "mounted React"),
    ("final", "unverified", "unknown", "physical desktop"),
]
boundaries = []
incoming = "unknown"
for stage, status, observed, backend in stages:
    outgoing = "unknown" if status == "unverified" else name + "/" + stage
    boundaries.append(dict(stage=stage, status=status, identity="Source Monitor Ctrl+I",
        input_identity=incoming, output_identity=outgoing, position="source 0 ms",
        geometry="focused monitor", representation="keyboard and source review state",
        backend=backend, transformations="See SOURCE_SHORTCUT_OWNERSHIP.md",
        copies="unknown", timing="key event then asynchronous native review update",
        errors="See observed result", expected="modified shortcut does not mark source",
        observed=observed, evidence="source-shortcut.log"))
    incoming = outgoing
data["records"] = [r for r in data["records"] if r["id"] != name]
data["records"].append(dict(id=name, last_good="input", first_bad="producer", boundaries=boundaries))
path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
