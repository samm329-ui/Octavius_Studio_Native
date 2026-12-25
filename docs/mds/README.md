# OCTAVIUS MDS Documentation

Master Diagnostic Session (MDS) is a terminal/backend-only runtime measurement
and diagnostic layer. No visible editor UI; inactive by default.

## Core documents

| Document | Contents |
|---|---|
| [OCTAVIUS_MDS_ARCHITECTURE.md](OCTAVIUS_MDS_ARCHITECTURE.md) | Components, session lifecycle, activity model, profiles, collection pipeline, probe reuse, correlation, analysis, invariants, limitations |
| [OCTAVIUS_MDS_EVENT_SCHEMA.md](OCTAVIUS_MDS_EVENT_SCHEMA.md) | Event fields/enums, id and clock domains, correlation rules, examples, session artifact layout, visual-state schema |
| [OCTAVIUS_MDS_MEASUREMENT_COVERAGE.md](OCTAVIUS_MDS_MEASUREMENT_COVERAGE.md) | All 44 architecture regions with status, measurement points, method, frequency, sampling, data, blind spots |
| [OCTAVIUS_MDS_SESSION_GUIDE.md](OCTAVIUS_MDS_SESSION_GUIDE.md) | Terminal/backend control commands, profiles, reading output, overhead/loss accounting, env vars, smoke verification |
| [OCTAVIUS_MDS_IMPLEMENTATION_REPORT.md](OCTAVIUS_MDS_IMPLEMENTATION_REPORT.md) | What was implemented, defects found/fixed, verification results, limitations |
| [OCTAVIUS_MDS_MANUAL_SESSION_GUIDE.md](OCTAVIUS_MDS_MANUAL_SESSION_GUIDE.md) | Step-by-step manual session recipes (preset chain, idle vs background, dev-env baselines, export/mask) |

## Media / qualification documents

| Document | Current status |
|---|---|
| [OCTAVIUS_MEDIA_CAPABILITY_MATRIX.md](OCTAVIUS_MEDIA_CAPABILITY_MATRIX.md) | All 10 rows `UNVERIFIED` |
| [OCTAVIUS_PREVIEW_PIPELINE_QUALIFICATION.md](OCTAVIUS_PREVIEW_PIPELINE_QUALIFICATION.md) | Instrumentation in place; NOT YET QUALIFIED |
| [OCTAVIUS_FRAME_RATE_QUALIFICATION.md](OCTAVIUS_FRAME_RATE_QUALIFICATION.md) | Instrumentation in place; NOT YET QUALIFIED |
| [OCTAVIUS_COLOUR_PRECISION_QUALIFICATION.md](OCTAVIUS_COLOUR_PRECISION_QUALIFICATION.md) | Framework only; NOT YET QUALIFIED |
| [OCTAVIUS_LONG_SESSION_STABILITY_REPORT.md](OCTAVIUS_LONG_SESSION_STABILITY_REPORT.md) | Protocol + instrumentation; NOT YET QUALIFIED |

## Quick start

1. Read `OCTAVIUS_MDS_SESSION_GUIDE.md`.
2. Start a session with `octavius_mds_start` (`profile: "active"`).
3. Operate the editor manually (see `OCTAVIUS_MDS_MANUAL_SESSION_GUIDE.md`).
4. Stop with `octavius_mds_stop`; read `reports/MASTER_SESSION_REPORT.md` and
   `reports/MACHINE_READABLE_SUMMARY.json` in the session directory.
