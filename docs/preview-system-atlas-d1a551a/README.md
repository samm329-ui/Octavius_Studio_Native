# Octavius Studio Preview system atlas

This is a code-level and system-level map of the Native Program Monitor at commit `d1a551a1063434d064548e0b35a6bbc1dde548d0` on `production-readiness`. The tracked working tree and index were clean when inspected. Existing untracked files were preserved. The atlas describes source behavior, including conditional paths, and does not certify desktop output.

## Reading order

| Chapter | What it shows |
|---|---|
| [01 System and connections](01-system.md) | UI, IPC, project state, clock, providers, renderer, native surface, inspection and export |
| [02 Bits and frame representations](02-bits.md) | Byte layout, precision, timestamps, conversion, GPU formats and row alignment |
| [03 CPU processing](03-cpu.md) | Decode, source-time mapping, scene evaluation, queues, copies and cancellation |
| [04 GPU processing](04-gpu.md) | Upload, textures, shader passes, compositing, completion and presentation |
| [05 Scheduling and ownership](05-scheduling.md) | Live and still scheduling, frame identity, audio clock, handoff, window lifecycle |
| [06 Connection ledger](06-connections.md) | Incoming and outgoing contracts, source locations, error paths and alternative paths |
| [07 Current changes and evidence](07-changes.md) | Changes since the previous audit, diagnostic controls and what remains unverified |
| [08 Rust API index](08-rust-api.md) | Current source signatures with file and line links |
| [09 Frontend API index](09-frontend-api.md) | Exported TypeScript declarations for Preview controls and surface |
| [10 Types](10-types.md) | Struct, enum and trait declaration locations |
| [11 GPU ABI](11-gpu-abi.md) | Uniform layout, shader arithmetic and resource lifetime |
| [12 Events](12-events.md) | Twenty editing and lifecycle events |

The diagrams use editable Mermaid. Arrows show code-level data or control flow, with conditional branches labeled. They do not represent measurements or a guarantee that every branch executes.

## Main conclusion

The Program Monitor receives a native GPU texture through the swapchain. The editor controls the requested position, geometry and tool guides. The live renderer can reject or hold work before presentation. Audio has its own preparation and device callback. A successful GPU submission or native present is not proof of physical display.

The current indexes are generated from selected implementation modules. They include internal and conditional declarations. Function bodies, macro-generated declarations and full call-site relationships require following the source links. The [previous audit](../preview-architecture-audit-20261229/README.md) remains available for historical comparison.

## Scope

The atlas follows the Windows native Program Monitor, paused requests, inspection and export boundaries. It includes dependencies on editing state without changing Timeline or protected subsystems. Native presentation remains the intended sole program-image path. Legacy modules are listed where relevant. No source edits, builds, test runs or desktop qualification were performed for this documentation pass.
