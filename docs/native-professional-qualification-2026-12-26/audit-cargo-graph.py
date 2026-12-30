"""Inventory local native package dependencies without building or resolving crates."""
import json
import pathlib
import subprocess

root = pathlib.Path.cwd().resolve()
out = pathlib.Path(__file__).resolve().parent
shell = root / "apps/desktop/src-tauri/Cargo.toml"
allowed = [root / "rust/engine/crates", root / "rust/export/crates"]
pending = [shell]
seen = set()
packages = []
edges = []
errors = []

def relative(path):
    return path.resolve().relative_to(root).as_posix()

while pending:
    manifest = pending.pop().resolve()
    if manifest in seen:
        continue
    seen.add(manifest)
    run = subprocess.run(["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1", "--manifest-path", str(manifest)], capture_output=True, text=True, encoding="utf-8")
    if run.returncode:
        errors.append({"manifest": relative(manifest), "error": run.stderr[-2000:]})
        continue
    data = json.loads(run.stdout)
    package = next((p for p in data["packages"] if pathlib.Path(p["manifest_path"]).resolve() == manifest), None)
    if package is None:
        errors.append({"manifest": relative(manifest), "error": "Package not found in metadata"})
        continue
    source = relative(manifest)
    packages.append({"manifest": source, "name": package["name"], "version": package["version"], "features": package["features"]})
    for dep in package["dependencies"]:
        target = pathlib.Path(dep["path"]).resolve() if dep.get("path") else None
        internal = target is not None and any(target.is_relative_to(base) for base in allowed)
        edges.append({"from": source, "to": relative(target / "Cargo.toml") if internal else None, "name": dep["name"], "rename": dep["rename"], "kind": dep["kind"] or "normal", "target": dep["target"], "optional": dep["optional"], "features": dep["features"], "default_features": dep["uses_default_features"]})
        if internal:
            pending.append(target / "Cargo.toml")

packages.sort(key=lambda p: p["manifest"])
edges.sort(key=lambda e: (e["from"], e["name"], e["kind"], e["target"] or ""))
result = {"scope": "Shell and reachable engine/export path dependencies, including optional, build, dev and target-specific declarations. External and vendor dependencies are terminal. No resolved feature graph or runtime reachability implied.", "packages": packages, "edges": edges, "errors": errors}
(out / "cargo-dependency-graph.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
quote = json.dumps
lines = ["digraph octavius {", "  rankdir=LR;"]
for p in packages:
    lines.append(f'  {quote(p["manifest"])} [label={quote(p["name"])}];')
for e in edges:
    if e["to"]:
        label = e["kind"] + (" optional" if e["optional"] else "")
        lines.append(f'  {quote(e["from"])} -> {quote(e["to"])} [label={quote(label)}];')
lines.append("}")
(out / "cargo-dependency-graph.dot").write_text("\n".join(lines) + "\n", encoding="utf-8")
print(f"{len(packages)} packages, {sum(e['to'] is not None for e in edges)} local edges, {len(edges)} declarations, {len(errors)} errors")
