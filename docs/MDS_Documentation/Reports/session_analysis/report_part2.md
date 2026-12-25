## 1. Pipeline Graph Analysis

- **`pipeline_graph.json`**: Empty edges (`edges=[]`) because every recorded event has `parent_span_id=0`
- **No causal edges** can be inferred across frame production, delivery, ack, decode, rendering, audio, cache, or pressure dimensions
- **`analysis_builds_pipeline_graph_and_findings_from_traces()`** (analysis.rs:1319): Asserts `edges.len() >= 3` would fail for this session

**Evidence**:
- `read_events()` from session dir returns 3 dispatch/activity events + 2 frame_stream events
- All events have `parent_span_id=0` (schema.rs:446, session.rs:434)
- `analysis.rs:980`: "No explicit parent_span_id links were recorded; no causal edges are inferred."

**Limitation**: Without `parent_span_id` links, real causal relationships across subsystems cannot be established.