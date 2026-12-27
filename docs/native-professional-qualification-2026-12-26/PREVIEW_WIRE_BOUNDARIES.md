# Preview wire boundary comparison

**Confirmed for offline source-level fixtures** The current native `write_header` and the actual TypeScript `parseFrame` preserved identity and pixel bytes across a file handoff. This exercise used the current source for both functions.

| Boundary | Evidence |
| --- | --- |
| Input | Deterministic RGBA8 patterns at 1×1, 7×3 and 31×17. Context 23, generation 7, revision 42, sequence 99, frame 1234 and timestamp −123456 µs. |
| Producer | [Rust harness](verify-preview-wire.rs) includes the native header writer and appends the pattern in the same manner as the frame stream. The header is 72 bytes. |
| Transport | Raw file handoff preserved 4, 84 and 2,108 payload bytes. Tauri IPC, backpressure and live generation admission were not exercised. |
| Consumer | [TypeScript harness](verify-preview-wire.mjs) extracts and executes the current canvas parser. All 2,196 payload bytes and identity fields matched. Truncated payloads and invalid magic were rejected. |
| Presentation | GPU upload, blit, scaling and canvas composition remain unverified. |
| Final | Live displayed frame and clock correlation remain unverified. |

Run the Rust harness with the existing matching Serde library and a new temporary fixture directory, then run the TypeScript harness with the repository's `tsx` loader. The harnesses do not mount the application or replace the live IPC channel.

For a live capture, correlate `context_id`, generation, revision, sequence, frame index and timestamp at native send, JS receipt, upload, draw and presentation. Record dimensions, backing geometry, color interpretation, backend, copy bytes and timing. An upload acknowledgement establishes enqueue completion. It does not establish that the physical display presented the frame.

## Admission after parsing

The [admission harness](verify-preview-admission.mjs) executes the current
`preview-context.ts` gate directly. It passes identity, duplicate and stale
sequence rejection, revision and generation ordering, seek fencing, separate
Program and Source authority, and historical context restoration. The gate
accepts the same identity values used by the wire fixture when the matching
binding is installed. These are separate offline checks. They establish the
gate's decision for supplied identities, and leave live IPC delivery, actual
upload and physical presentation unverified.
