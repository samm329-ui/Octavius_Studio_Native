# Octavius Studio â€” Master System Reconstruction (2026-12-24)

Independent, code-first reconstruction of the implemented Octavius Studio system and a
replacement master system diagram.

## Ground truth

- Repository: `D:\Octavius_Studio_Native`
- Audited branch: `production-readiness`
- Baseline audited HEAD (2026-12-24): `580b2983ce29e351c98b5b8d2c14832e40af645a`
- Current base HEAD: `a6db34f0fbff74739cf98d7d9320f0baf9b4978e` on
  `production-readiness`.
- Current model includes the working-tree implementation as inspected on 2026-12-26.
  `data/working-tree-evidence.json` fingerprints the changed implementation files.
  See `11_CURRENT_ARCHITECTURE_2026-12-26.md` for scope and verification.
- `07_` through `09_` preserve the original audit. `10_UPDATE_2026-12-26.md`
  records the earlier committed-HEAD update. Register entries retain their historical
  verdicts alongside the newer working-tree entries.

## Deliverables

| # | Deliverable | File |
|---|---|---|
| 1 | Master system diagram (interactive, navigable) | `MASTER_SYSTEM_DIAGRAM.html` |
| 1b | Master diagram data model | `data/system-model.json` |
| 2 | Implementation traceability index | `data/traceability-index.json` |
| 3 | Coverage matrix | `data/coverage-matrix.json` |
| 4 | Discrepancy register | `data/discrepancy-register.json` |
| 5 | Failure and risk register | `data/failure-register.json` |
| 6 | Technology and dependency map | `data/technology-map.json` |
| 7 | Audit closure report (2026-12-24 baseline, preserved) | `07_AUDIT_CLOSURE_REPORT.md` |
| 8 | Architecture verification report, 7 subjects (2026-12-24 baseline, preserved) | `08_VERIFICATION_REPORT.md` |
| 8b | Verification findings (machine-readable; `update2026-12-26` blocks added) | `data/verification-findings.json` |
| 8c | IPC surface / IPC usage audit | `data/ipc-surface.json`, `data/ipc-usage-audit.json` |
| 8d | Source file inventory | `data/file-inventory.json` |
| 9 | Update report 2026-12-26 (baseline â†’ current HEAD: changes, good/bad, regeneration) | `10_UPDATE_2026-12-26.md` |

The pre-existing Mermaid master diagram
(`docs/architecture-forensics-2026-12-23/MASTER_DEEP_ARCHITECTURE.md`) is preserved untouched.
It is a static Mermaid flowchart, which cannot express per-node evidence, status classes,
collapsible hierarchy, edge semantics and navigation at the required scale, so the replacement
above is delivered alongside it (the reason is recorded in the discrepancy register).

## Evidence conventions

Every node and edge in the diagram carries:

- `evidence`: repository-relative file path plus the symbol or line region that proves it.
- `status`: one of `confirmed`, `partial`, `declared-unused`, `dead`, `fallback`,
  `gated`, `inferred`, `unverified`.

No documentation was used as evidence for existence. Docs were consulted only after the
independent reconstruction, for the discrepancy comparison.

## Method

1. Repository and execution-surface inventory (manifests, entry points, workspace members).
2. Parallel subsystem sweeps of the actual source: every file structurally inspected, key
   files read in full, callers/callees traced.
3. Central-spine deep reads by the lead: AppState, playback clock/engine, preview pipeline,
   export pipeline, OAMR (`ner_protocol::resource_pressure`).
4. Merge into one node/edge model with per-item evidence.
5. Coverage audit against the AST index (`graft/.graph/wiring.json`; 41,912 nodes /
   69,720 edges at baseline, 42,566 / 70,949 at the 2026-12-26 update).
6. Discrepancy comparison against the existing master diagram and architecture docs.

## Regenerating

Edit `data/system-model.source.txt` for architectural changes. Update its
`@meta` revision and snapshot labels and refresh the evidence manifest when
reviewing a new working tree. From the repository root, run

```powershell
$g = 'docs/master-system-reconstruction-2026-12-24/generators'
foreach ($script in @('generate-file-inventory.mjs', 'extract-ipc-surface.mjs',
  'audit-ipc-usage.mjs', 'build-model.mjs', 'generate-indexes.mjs',
  'build-diagram.mjs', 'validate-deliverables.mjs')) {
  node "$g/$script"
  if ($LASTEXITCODE) { throw "Failed: $script" }
}
```

The tracked generators reproduce the model, indexes, inventory, IPC audit and
self-contained diagram. The inventory walks the documented source roots and
excludes build outputs. IPC usage counts literal mentions and can miss dynamic
calls. The historical `build/` directory contains earlier local audit scripts.
Register verdicts and narrative reports require review and are maintained separately.
