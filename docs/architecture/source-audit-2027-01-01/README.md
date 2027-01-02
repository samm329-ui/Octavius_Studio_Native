# Octavius Studio editor source architecture audit

## Verdict

Both supplied diagrams are useful subsystem sketches. Neither is an accurate execution or data-flow diagram. The second improves the separation of native state and UI, but still places preview rendering behind the playback engine and connects playback to offline audio export. The first also reverses the monitor/renderer relationship and identifies telemetry and a third-party header as processing stages.

Read [the edge-by-edge assessment](diagram-verdicts.md) for each supplied arrow, [the replacement diagrams](system-diagrams.md) for high and low levels, [the execution traces](execution-traces.md) for implementation details and source entry points, [the subsystem map](subsystem-map.md) for ownership across crates, and [the event boundaries](events-and-boundaries.md) for notifications and failure paths.

## Evidence and scope

The evidence is executable source and build configuration in the working tree, including uncommitted source visible during the scan. No existing architecture documents were used to establish the paths. The supplied text files are the objects being evaluated. Links in the assessment point to local source. The working tree was changing during this audit, so the file hashes in the inventory identify what was indexed. The base Git commit was `cf95052f76df159df8f2e4017e19c280cfea9edd`.

The source inventory covers 2,706 files under the editor UI, Tauri shell, engine crates, export crates and connector source. It includes 345 test files, 35 vendored renderer source files and 5 JSON data files. Other vendor directories, build outputs, dependencies and fixtures are excluded. Rust inline tests can appear in source files. The native CEF directory was checked and contained no source files at scan time. Source indexing is automated coverage, not a claim that every line was manually reviewed. The detailed tracing concentrates on runtime ownership, actual calls and the edges in both diagrams. No desktop execution or performance measurement was performed.

## Evidence indexes

| File | Contents |
| --- | --- |
| [source-index.tsv](source-index.tsv) | Every indexed file, line count, SHA-256 and lexical declaration candidates with line numbers |
| [source-edges.tsv](source-edges.tsv) | Resolved local TypeScript import and Rust module/use candidates with source lines |
| [ipc-index.tsv](ipc-index.tsv) | Command names in the registration macro, command-attribute candidates and quoted source references |
| [event-index.tsv](event-index.tsv) | Literal Octavius event names and source locations |
| [crate-index.tsv](crate-index.tsv) | Rust package manifests |
| [crate-dependencies.tsv](crate-dependencies.tsv) | Declared local path dependencies, including build, development and target-specific edges |
| [build_index.py](build_index.py) | Rebuilds the indexes using Python 3.11 or newer |

Run `python docs/architecture/source-audit-2027-01-01/build_index.py` from the repository root to refresh the indexes. These are lexical indexes. A quoted name may be a test, diagnostic registry entry or constant rather than a call. An event occurrence does not establish a producer or subscriber. Registration does not establish reachability, feature enablement or success. Source edges resolve common relative imports, the UI alias and simple Rust module and crate-use declarations. Multiline imports, macros, re-exports, conditional compilation and dynamic names are not fully resolved. These edges describe source dependencies, not runtime calls. Follow the source links in the traces for verified relationships.

## How to read the diagrams

Solid arrows represent calls, data movement or explicit notifications identified in source. Dashed arrows represent conditional or alternate paths. The diagrams describe source-level wiring and do not guarantee a platform backend or feature succeeds at runtime. UI-local presentation state, transport state and the authoritative project store have distinct lifetimes.
