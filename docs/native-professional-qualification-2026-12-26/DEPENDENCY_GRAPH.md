# Native dependency graph

The [Graphviz graph](cargo-dependency-graph.dot) and [metadata inventory](cargo-dependency-graph.json) were generated from the current manifests with `python docs/native-professional-qualification-2026-12-26/audit-cargo-graph.py` from the repository root. Cargo metadata ran offline with `--no-deps` for each reachable local package. It found 34 packages, 119 local dependency declarations and 362 total declarations, with no metadata errors.

The graph begins at the Tauri shell. Edges include normal, build, development, optional and target-specific declarations. The JSON records target conditions and feature requests. External and vendor packages remain terminal. This is a declaration graph, not a resolved feature graph or proof that a runtime path executes. Separate auxiliary workspaces and unreferenced crates fall outside its scope.

The shell manifest explicitly depends on the engine project, playback and media crates alongside the rendering and evaluation crates. The same package graph contains the gated VCS dependency. Its presence in the graph does not establish that the desktop enables its commands. The separate `apps/editor-ui/package.json` describes the frontend build and linked connector, while the desktop package owns Tauri CLI scripts. The shell manifest explicitly avoids linking the alternate window shell.

Use the graph to locate ownership and dependency direction. For release-specific conclusions, capture the actual target, feature selection, packaged binaries and live process tree. The repository root has an empty `Cargo.toml`, so invoke Cargo with the intended manifest path.

The [runtime ownership map](RUNTIME_OWNERSHIP.md) adds source-level worker startup, queue and shutdown ownership.
