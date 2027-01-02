# Octavius branding and licensing audit

This folder collects the repository naming investigation and open-source readiness evidence. Start with [Audit findings](AUDIT.md) for priorities, examples, licensing risks and the proposed migration.

## Contents

| Document | Purpose |
|---|---|
| [AUDIT.md](AUDIT.md) | Findings, suggested actions, provenance and release review limits |
| [Reference index](evidence/OCTAVIUS_BRAND_REFERENCE_INDEX.csv) | Deduplicated path, line, scope, term and match records, including the supplemental registry scan |
| [Raw scan with context](evidence/OCTAVIUS_BRAND_SCAN_CONTEXT.csv) | Original 18,522 lexical matches with source-line excerpts, truncated to 450 characters |
| [Dependency license inventory](licenses/OCTAVIUS_DEPENDENCY_LICENSE_INVENTORY.csv) | Declared licenses from Cargo, the installed editor pnpm dependency listing and npm lockfiles |

## Reading the evidence

Paths in the CSV files are relative to the repository root at the time of the scan. Line 0 denotes a filename match. A record is a lexical match and does not establish infringement or code provenance. Scope labels are heuristic. Review the actual source before changing any label or identifier.

The reference index includes ordinary words such as “resolve” and historical documentation. The raw scan predates the supplemental registry search and therefore has a different row count. The index also includes specific effect-family identifiers found by the supplemental search.

The initial scan covered tracked and non-ignored untracked paths. It searched selected product names and variants in filenames and UTF-8 text, skipped binary contents and files larger than 8 MB, and could not decode three files. The supplemental search covered application, engine, export and tooling source for additional effect names and identifiers. Neither search covers visual similarity, ignored files or Git history comprehensively.

## License inventory limits

Cargo metadata was collected with locked, offline resolution for the engine, export and desktop manifests. The package records span targets and workspaces and do not establish which components ship. The editor pnpm listing covers installed packages. The desktop pnpm license listing failed because a package index was missing. Two npm lockfiles were included separately.

Complete the desktop and release-target inventories, inspect third-party source notices and verify the actual installer before treating this as a release notice bundle. Preserve upstream attribution and review FFmpeg distribution obligations. No source code or project identifiers were renamed during this audit.

## Related work

- [Earlier naming implementation report](../OCTAVIUS_NAMING_STAGE_A_IMPLEMENTATION_REPORT.md)
- [Naming strategy revision 03](../OCTAVIUS_NAMING_STRATEGY_REVISION_03.md)
- [Third-party audio notices](../../../20_SUBSYSTEM_SPECS/audio/THIRD-PARTY-NOTICES.md)
