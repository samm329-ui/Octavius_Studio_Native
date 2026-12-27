# Timeline trim with unequal source and display windows

**Confirmed for the fixture** The mounted right-edge handle receives a
500 ms inward drag. B initially displays 2000–4000 ms and has a source
window of 1500–4000 ms at the default 1× rate. The local preview changes
the source out point to 3500 ms while the display end remains 4000 ms.
Escape restores the original source window. Committing reproduces the
preview in the native project and reopened clip.

The next identical drag changes the source window to 1500–3000 ms and
the display interval to 2000–3500 ms. Local, native and reopened values
agree. See [the runtime log](timeline-drag-stage.log) and
[mounted runner](run-timeline-drag-stage.py).

## Interpretation and limits

The trim handler converts pointer displacement into a source-edge delta.
Both `engine/trim-logic.ts::computeTrimEdge` and
`octavius-core/src/reducer/trim.rs::compute_trim_edge` then derive the
display duration from the entire source window divided by rate. When
those windows begin with different durations, the first edge movement can
be consumed by the difference. The trace establishes this behavior for the
seeded project. It does not establish how often ordinary imports create
such a mismatch or whether the extra source extent is intended as a handle.

Trace source insertion and transition creation to establish that invariant.
If unequal windows are valid, preserve the original display-to-source
mapping and any separate handles while computing the requested edge.
If they are invalid, validate and migrate them at the owning boundary.
Compare forward, reverse, static-rate and keyed-rate cases with transitions,
linked clips and ripple enabled. Verify the requested edge, evaluated source
time, native receipt, reopen and undo/redo.
