# Implicit State Machines — Doc Pack

**Everything from the auditor + remediation for the `hidden_bugs` work lives here.**

| File | What it is | When to read |
|---|---|---|
| `COMBINED_REPORT.md` | Audit findings + remediation report, concatenated with a cover note | Read once — the whole story |
| `REMAINING_REGISTER.md` | Deduped register of the state machines still present after pass 2 (~67 open) | Where to go next |
| `2026-11-12_implicit_state_machines_audit.md` | The ~115 found state machines: evidence, severity, suggestions, remediation order | Reference when fixing one |
| `2026-11-12_remediation_report.md` | The 21 landed fixes, why each, verification evidence, deferred work | Before touching the fixed areas |

## Status snapshot (2026-11-12)

- **Done:** 21 fixes across Rust export + TS/UI; `tsc --noEmit` clean; `cargo test -p ner-evaluation -p ner-preflight` → 541/541 pass; nothing committed.
- **Open (data-loss-critical, deferred by design):** VCS recovery `Phase` rewrite (F-01/02/03/05/10/11/12), migration marker/delete-gate, transport unification, preview-cache cancel asymmetry, CEF/Chromium state (until that browser ships), ~80 MEDIUM/LOW items.
- **Full text of the audit and the fix list, including what NOT to trust, is in the two source files above.**

## Conventions

- Severity labels (`HIGH` / `MEDIUM` / `LOW`) match the audit doc.
- "Deferred" means: real bug, not yet fixed — never claim otherwise.
- Paths under `filmcraft-main/` are third-party reference code and were excluded from the audit.
- The user's in-flight audio/export rework is part of this tree; two preflight test literals were
  extended with `format: None` so it compiles — see the remediation report, fix #6.
