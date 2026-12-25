---
name: setup
description: Initialize OpsHarness for a new RCA dataset — profile, schema analysis, schema bindings, knowledge bootstrap
when_to_use: "First time setting up OpsHarness or connecting to a new dataset"
---

# setup — Initialize OpsHarness for Any RCA Dataset

OpsHarness supports ANY RCA dataset. Setup is an interactive pipeline that profiles the dataset, binds its schema, and bootstraps domain knowledge. It generates no tool code — the algorithm tools are idea cards implemented at diagnosis time, and the agent loads data itself using the profile + L1 knowledge.

## Input

```
/ops-harness:setup             # Claude Code
$setup                         # Codex (or /skills → setup)
```

## Artifacts

**Every artifact is dataset-scoped under `configs/<dataset_name>/`** so multiple
datasets never overwrite each other. The shared, dataset-agnostic algorithm idea cards
(`tools/<stage>/<tool>/README.md` + `tools/_utils.py`) stay where they are.

| Artifact | Location | Description |
|----------|----------|-------------|
| Dataset Profile | `<PLUGIN_ROOT>/configs/<dataset_name>/dataset_profile.yaml` | Metadata — path, format, schema mappings, domain context |
| Tool Config | `<PLUGIN_ROOT>/configs/<dataset_name>/_config.json` | Schema bindings (post-normalization column names) + any per-tool parameter hints |
| L1 Knowledge | `<PLUGIN_ROOT>/configs/<dataset_name>/knowledge/L1/<topic>.md` | Domain knowledge docs — architecture, fault patterns, metric semantics, on-disk layout |
| Active Pointer | `<PLUGIN_ROOT>/tools/_active.json` | `{"dataset_name": ...}` — selects which dataset is live |

Setup produces **text artifacts only** — a profile, schema bindings, and L1 knowledge.
It does **not** generate any executable "adapted tool" code, and there is **no data-access
tool**. The algorithm tools under `tools/` are **idea cards** the diagnosis agent
implements itself against this dataset's schema; the agent also writes its own data loading,
using the profile + L1 knowledge (on-disk layout, file patterns, schema, timestamp units).

The *active dataset* is selected by `tools/_active.json` (or the `OPSHARNESS_DATASET`
env var, which overrides it) — so switching datasets is a one-line pointer change.

The profile schema is defined in `configs/template.yaml` with a concrete example in `configs/example_rcaeval_ob.yaml`.

## Pipeline Overview

```
Phase 1: Dataset Profile          → Locate data, collect domain context & external knowledge
Phase 2: Schema Analysis           → Explore data structure, auto-detect column semantics
Phase 3: Schema Bindings           → Bind schema columns in _config.json
Phase 4: Knowledge Bootstrap       → Build L1 knowledge from schema + external docs
Phase 5: Persist & Verify          → Save all artifacts, efficient-query sanity check
```

**Time**: < 10 minutes | **Mode**: Interactive via the agent's structured question tool

## Interaction Style

**CRITICAL**: All structured user interaction during setup MUST use the current agent's structured question tool when it is available. Avoid dumping a text prompt and stopping when the structured tool can collect the answer inline — that breaks the setup flow.

- **Claude Code**: use `AskUserQuestion`. Batch related questions into one call when possible (up to 4 questions per call). For free-form input, include a clear choice such as "Enter path below" and let the user type in the free-form field.
- **Codex**: use `request_user_input` when available. Batch related questions into one call when possible (up to 3 questions per call). Each question needs a short `header`, stable `id`, `question`, and 2-3 mutually exclusive `options`, where each option has a short `label` and one-sentence `description`; put the recommended option first and mark its label with "(Recommended)" when there is a clear default. For free-form input, rely on the client's automatically-added free-form "Other" field; do not add an explicit "Other" option yourself.
- After receiving answers, **continue the pipeline immediately** — do not stop between phases
- Auto-detect as much as possible first, then confirm with the user
- If `request_user_input` is unavailable in the current Codex mode, ask the minimum necessary question in normal chat and resume the pipeline as soon as the user answers.

**Good** (inline prompt, flow continues):
```
Claude Code:
  AskUserQuestion: "What is your dataset root directory path?"

Codex:
request_user_input:
  questions:
    - header: "Data path"
      id: "dataset_path"
      question: "What is your dataset root directory path?"
      options:
        - label: "Use workspace"
          description: "Start from the current project directory and auto-detect candidate data roots."
        - label: "Specific path"
          description: "Use the free-form field to provide the dataset root path."
  → user selects/types → agent continues immediately
```

**Bad** (text dump, flow breaks):
```
"Please provide:
 1. Dataset path: ...
 2. Description: ..."
→ agent stops, user must send new message → setup interrupted
```

---

## Phase 1: Dataset Profile & Context

**Goal**: Locate the dataset, collect domain context, identify external knowledge sources.

**NOT in scope here**: Browsing data files, reading CSV headers, exploring schema — that's Phase 2.

**Profile fields filled**:
- `dataset.name`, `dataset.path`, `dataset.description` (initial)
- `dataset.external_knowledge_paths` (if user provides doc paths)
- `domain_context.scenario`, `domain_context.characteristics` (initial)
- `notes` (initial — user-provided notes)

### 1.1 Gather Essential Info (via structured question tool)

**Call 1** — 2 questions. Use these as the question spec, translated to `AskUserQuestion` on Claude Code or `request_user_input` on Codex:

```
Q1:
  id: "dataset_path"
  question: "What is your dataset root directory path?"
  header: "Data path"
  options:
    - label: "Use workspace"
      description: "Start from the current project directory and auto-detect candidate data roots."
    - label: "Specific path"
      description: "Use the free-form field to provide the dataset root path."

Q2:
  id: "profile_yaml"
  question: "Do you have a dataset profile YAML?"
  header: "Profile"
  options:
    - label: "Create interactively (Recommended)"
      description: "Build the profile from the dataset and a few confirmations."
    - label: "Use YAML"
      description: "Use the free-form field to provide the profile YAML path."
```

After receiving answers, **immediately continue** to 1.2.

### 1.2 Load or Create Dataset Profile

**If user provides profile YAML**: Read the YAML and extract all available info (path, format, domain, schema hints, etc.). Skip to 1.4 with what's already filled.

**If no profile**: We'll build one incrementally through the remaining phases. Continue to 1.3.

### 1.3 Collect Domain Context (via structured question tool)

**Call 2** — up to 3 questions. Use these as the question spec, translated to `AskUserQuestion` on Claude Code or `request_user_input` on Codex:

```
Q1:
  id: "system_description"
  question: "Describe your system in one sentence (optional)"
  header: "System"
  options:
    - label: "Skip (Recommended)"
      description: "Proceed with schema-driven setup and infer context from the data."
    - label: "Add description"
      description: "Use the free-form field to provide a short system description."

Q2:
  id: "external_docs"
  question: "Do you have external knowledge docs? (architecture docs, runbooks, fault pattern references, etc.)"
  header: "Knowledge"
  options:
    - label: "No docs (Recommended)"
      description: "Continue using dataset structure and user notes only."
    - label: "Add docs"
      description: "Use the free-form field to provide one or more document paths."

Q3:
  id: "additional_notes"
  question: "Any other notes? (timezone, naming conventions, known noisy metrics, etc.)"
  header: "Notes"
  options:
    - label: "No notes (Recommended)"
      description: "Continue without extra user-provided caveats."
    - label: "Add notes"
      description: "Use the free-form field to provide setup notes."
```

After receiving answers, record all context and **immediately continue** to Phase 2.

If external knowledge doc paths are provided, save them to `dataset.external_knowledge_paths` in the profile. The docs themselves will be read and processed in Phase 4.

### 1.4 Validate Dataset Path

Confirm the dataset directory exists and is non-empty. Do NOT explore file contents or schema yet — just verify the path is accessible.

---

## Phase 2: Schema Analysis

**Goal**: Explore the dataset, understand its structure, and auto-detect column semantics for all data sources.

**Profile fields filled**:
- `dataset.organization`, `dataset.format`, `dataset.description` (refined)
- `time.*` (timezone, timestamp_unit, time_range)
- `entities.*` (types, id_col, values)
- `sources.*` (metrics, logs, traces — file_pattern, format, columns, schema, categories)
- `extra_sources.*` (ground truth, topology files, etc.)
- `stats.*` (num_cases, num_entities, num_metrics)
- `quality.known_missing_sources` (if any expected source is absent)

### 2.1 Explore Dataset Structure

Browse the dataset root directory to understand file organization:

1. List top-level directory structure
2. Recursively locate data files (csv, json, parquet)
3. Check file sizes for rough dataset scale
4. Determine: case-based vs time-series vs mixed? Separate dirs for metrics/logs/traces?

### 2.2 Load Sample Data

Select a sample metrics file and read the first ~20 rows. Analyze:

- **Column names**: What columns exist?
- **Format**: Wide table (one column per metric) or Long table (metric_name + metric_value columns)?
- **Timestamp format**: Unix epoch, ISO8601, or custom?
- **Entity identifier**: Which column identifies service/host/node?

For case-based datasets: load from the first case's metrics file (NOT record.csv — that is ground truth).
For time-series datasets: load the first metrics file, or a 1-hour sample.

### 2.3 Detect Column Semantics

Metrics data has 4 core semantic columns (actual column names vary by dataset):

| Semantic Role | Possible Column Names | Maps to Profile Field |
|---|---|---|
| Timestamp | `timestamp`, `ts`, `time`, `datetime` | `sources.metrics.schema.timestamp` |
| Entity ID | `cmdb_id`, `service`, `host`, `pod`, `node` | `sources.metrics.schema.entity.<type>` |
| Metric Name | `kpi_name`, `metric`, `name`, `key` | `sources.metrics.schema.metric_name` |
| Metric Value | `value`, `val`, `metric_value` | `sources.metrics.schema.metric_value` |

If ambiguous, fall back to the structured question tool (`AskUserQuestion` on Claude Code, `request_user_input` on Codex when available).

**Edge cases**:
- **Wide-format** (no metric_name column): Set `metric_name` to null. Tools iterate columns individually.
- **Multi-file structure** (e.g., metric_container.csv + metric_node.csv): Note different schemas per file.
- **Non-standard timestamps**: Detect format and record in `time.timestamp_unit`.
- **Changing timestamp precision**: In the permitted onboarding data, check a few
  rows per source across multiple partitions when available. Decode them and
  compare with the partition date or known time range. Record per-file variation
  consistently in the profile, bindings and L1. Include a sample check for the
  diagnosis agent to repeat on new partitions. Verify duration units separately.

### 2.4 Analyze All Data Sources

Repeat schema detection for logs and traces if they exist. Also identify extra sources (ground truth files, topology data) and set appropriate `access_policy`.

### 2.5 Build Entity Inventory and Metric Categories

- Enumerate all unique entity values → `entities.types.*.values`
- Group metrics by prefix/suffix pattern → `sources.metrics.categories`
- Count entities, metrics, cases → `stats.*`

---

## Phase 3: Schema Bindings

**Goal**: Record the schema column bindings in `_config.json` so the diagnosis agent
knows which columns are timestamp / component / metric-name / value. **No executable
"adapted tool" code is generated here, and there is no data-access tool** — the algorithm
tools are idea cards the agent implements at diagnosis time, and the agent loads data
itself from the on-disk layout captured in the profile + L1 knowledge (Phase 2 / Phase 4).

> **Why no code generation?** Setup-time scripts are guesses the agent never ran — they
> tend to carry subtle bugs and, worst of all, default to "read the whole file then
> filter", the 36 GB full-table-scan failure mode. The diagnosis agent writes better,
> faster code when it implements against the schema and layout it can see. Setup's job is
> to make that easy: pin down the column bindings, and make sure Phase 2/4 capture the
> on-disk layout, timestamp units, and quirks the agent needs to query efficiently.

### 3.1 Save Schema Bindings → `_config.json`

Write `configs/<dataset_name>/_config.json` — lean; dataset metadata lives in the profile.

```json
{
  "dataset_name": "<name>",
  "schema": {
    "timestamp_col": "<timestamp column>",
    "component_col": "<entity/component column>",
    "metric_name_col": "<metric-name column, or null for wide-format>",
    "metric_value_col": "<value column>"
  },
  "tool_parameters": {}
}
```

- **`schema`**: the four semantic metric columns — the raw file columns the agent reads.
  Note any per-source differences (e.g. traces use a different entity/timestamp column) so
  the agent's queries pick the right columns.
- **`tool_parameters`**: leave `{}` at setup — setup does not tune algorithms.

The on-disk layout, timestamp units, partitioning, and format quirks the agent needs to
query efficiently belong in the **profile** (Phase 2) and **L1 knowledge** (Phase 4) — see
those phases' "directory structure", "data schema per source", and "data clarifications".

---

## Phase 4: Knowledge Bootstrap

**Goal**: Build L1 knowledge documents that help the diagnosis agent understand the system, and backfill any profile fields informed by external knowledge.

**Input sources** (in priority order):
1. **External knowledge docs** — if `dataset.external_knowledge_paths` is non-empty, read each doc thoroughly and extract diagnosis-relevant information
2. **User notes** — from Phase 1 Q3 (timezone, naming conventions, etc.)
3. **Phase 2 schema analysis** — entity inventory, metric categories, data organization, timestamp formats

**Profile fields filled / backfilled**:
- `possible_root_cause_components` (from external docs if explicitly listed; otherwise default to all `entities.types.*.values` from Phase 2)
- `possible_root_cause_reasons` (from external docs, user input, or domain inference)
- `domain_context.architecture`, `domain_context.topology_description` (from external docs)
- `domain_context.characteristics` (refined from external docs)
- `notes` (finalized — merge user notes + auto-discovered facts)
- `quality.known_issues` (noisy metrics, constant metrics, data quality problems)
- Any other profile fields that external docs provide information for (e.g., `time.timezone`, `entities.description`, `sources.*.description`)

### 4.1 Read External Knowledge Docs

If `dataset.external_knowledge_paths` contains paths, read each document in full. Extract information relevant to RCA diagnosis:

- System architecture and service topology
- Entity types and their relationships (which services call which)
- Known fault types / failure modes
- Component lists (possible root cause targets)
- Metric naming conventions and semantics
- Timestamp and timezone details
- Data quality caveats

Use extracted information to both (a) build L1 knowledge and (b) backfill profile fields that benefit from this context.

### 4.2 Build L1 Knowledge Document

L1 knowledge is stored as markdown in `configs/<dataset_name>/knowledge/L1/`. Produce a document (or multiple if the material is extensive) that a diagnosis agent can read to understand the system. Make sure the **on-disk layout, file patterns, timestamp units, and format quirks** are captured here (and in the profile) concretely enough that the agent can write efficient time-window queries itself — this is what replaces a data-access tool.

**What makes effective L1 knowledge** — the document should be:

- **Diagnosis-oriented**: Every section should help the agent make better RCA decisions. Ask: "would a diagnosis agent need this to identify root cause?"
- **Concrete and specific**: Include actual column names, sample data rows, exact entity names — not abstract descriptions
- **Multi-source aware**: When different data sources (metrics, logs, traces) have different schemas, timestamp units, or entity identifier formats, spell out each difference explicitly
- **Structured for reference**: Use clear section headers so the agent can jump to the relevant part during diagnosis

**Recommended sections** (include what's applicable):

1. **Telemetry directory structure**: How files are organized on disk. Path patterns, file naming conventions. The agent needs to know where to find data.

2. **Data schema per source**: For each data source (metrics, logs, traces), list the column names and show a sample row. If there are multiple metric files with different schemas (e.g., `metric_container.csv` vs `metric_node.csv`), document each one separately.

3. **Possible root cause components**: Enumerated list. If components span multiple entity levels (node, pod, service), group by level and explain what each level means.

4. **Possible root cause reasons**: Enumerated list of fault types or failure reasons the agent should choose from.

5. **Data clarifications**: Non-obvious facts critical for correct diagnosis:
   - Timestamp unit differences across sources (e.g., metrics in seconds, traces in milliseconds)
   - Entity identifier format differences across sources (e.g., `cmdb_id` in metrics is `node-1.adservice-0` but in traces is `adservice-0`)
   - Timezone (e.g., "use UTC+8 for all analysis")
   - Which metric files contain which types of KPIs
   - Special entities (e.g., load generators that aren't real services, stateful services)
   - Naming conventions (e.g., `{component}_{metric_type}`)

### 4.3 Determine Root Cause Candidates

**Components**: If external knowledge docs or user notes explicitly list root cause components, use that list directly. Otherwise, default to all `entities.types.*.values` discovered in Phase 2.

**Reasons**: Extract from external knowledge docs (look for sections like "fault types", "failure modes", "injection types"). If no external docs, infer common reasons from the domain (e.g., CPU saturation, memory exhaustion, network latency for cloud-microservice scenarios).

---

## Phase 5: Persist & Verify

### 5.1 Save Artifacts

Assemble the complete profile from all phases and confirm all artifacts are in place
(all under `configs/<dataset_name>/`):

1. **Profile** → `configs/<dataset_name>/dataset_profile.yaml`
2. **Tool Config** (schema bindings) → `configs/<dataset_name>/_config.json`
3. **L1 Knowledge** → `configs/<dataset_name>/knowledge/L1/`

There are **no adapted tool scripts** to save — the algorithm tools are idea cards the
diagnosis agent implements itself.

### 5.2 Activate the Dataset

Write the active-dataset pointer so diagnosis targets this dataset:

```json
// tools/_active.json
{ "dataset_name": "<dataset_name>" }
```

This is the only file outside `configs/<dataset_name>/` that setup writes. It makes
the just-built dataset live without touching any other dataset's artifacts. (To
switch later, repoint this file or set `OPSHARNESS_DATASET`.)

### 5.3 Efficient-Query Sanity Check

There are no adapted tools to smoke-test. Instead verify the **schema bindings and the
documented on-disk layout** actually work — that an agent can pull a window from this
dataset *efficiently* (using only the profile + L1) and get correctly-shaped data. This is
also the moment to confirm the layout docs are concrete enough to avoid the full-table-scan
trap.

**Use a tiny time window** (typically 10–30 minutes). Using only the profile/L1 layout,
write a short query that opens **only** the overlapping partition(s), prunes columns, and
filters on read:

```python
# per the profile/L1 layout — open only the overlapping file(s), usecols-prune,
# filter the window on the way in (no whole-file read)
import pandas as pd
df = pd.read_csv(part_path, usecols=cols)            # or chunked / predicate-pushdown
df = df[(df[ts_col] >= start_ts) & (df[ts_col] <= end_ts)]
print(df.shape, df[comp_col].nunique(), "metrics:", df[metric_col].nunique())
```

- Confirm the window returns **non-empty, correctly-typed** rows and the four schema
  columns resolve. Repeat for traces/logs if present (chunked — never the full file).
- Sanity-check the cost: a 15-min window should load quickly and stay small in memory. If
  it balloons, the layout docs are missing what's needed to scope the read — fill that gap
  in the profile/L1 before finishing.

Report the check result and flag any binding/layout problem for the user.

---

## Success Criteria

- Phase 1: Dataset path validated, domain context and external knowledge paths collected
- Phase 2: All source schemas detected, entity inventory built, metric categories identified
- Phase 3: Schema columns bound in `_config.json`
- Phase 4: L1 knowledge docs generated (incl. on-disk layout), root cause candidates determined
- Phase 5: All artifacts saved; schema + layout verified by one efficient small-window query

## Reference

- Profile schema: `configs/template.yaml`
- Profile example: `configs/example_rcaeval_ob.yaml`
- Algorithm idea cards: `tools/<stage>/<algorithm>/README.md` (read, then implement)
