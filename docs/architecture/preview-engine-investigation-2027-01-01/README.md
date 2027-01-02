# Preview and playback ownership investigation

This is a source investigation of the current working tree. The goal is a Rust-owned editing and media engine with React/TypeScript retained for presentation, controls and interaction. It does not propose rebuilding the UI. The two supplied specifications are treated as target requirements and design suggestions. Findings below come from source inspection.

## Read in order

1. [Ownership and data flow](ownership-and-gaps.md) maps the implemented paths and remaining frontend logic.
2. [Media backends](media-backends.md) identifies where FFmpeg is actually used and the conditions for removing it.
3. [Implementation and qualification](qualification-plan.md) gives the order of work and acceptance evidence.
4. [Subsystem review](subsystem-review.md) compares the reference architecture against concrete native mechanisms and remaining verification gaps.

## Decision

Keep the existing Rust engine and native program monitor. First measure and fix latency, audio readiness and preview contention. Then move the remaining authoritative frontend calculations behind native contracts, including browser-only rotoscoping and media extraction. Preserve local pointer handling, rendering of controls and transient visual feedback. Do not put a synchronous IPC round trip on every pointer event.

GStreamer already serves the program-preview video path. Export and several media utilities still rely on FFmpeg. Removing those today would remove working capabilities. Isolate the dependencies and qualify replacements per capability before retiring them.

## Scope and confidence

The investigation follows source paths for dispatch, timeline timing, preview delivery, audio, export, media extraction, scopes, masks and rotoscoping. It distinguishes active callers from definitions where checked. It is a targeted architectural investigation, not proof that every file in the repository was audited. Runtime plugin selection, hardware acceleration, actual performance and cross-platform behavior require execution on the target machine.

The working tree contained concurrent, uncommitted changes during inspection. Findings describe the inspected working tree around commit `cf95052f76df159df8f2e4017e19c280cfea9edd`, not a clean immutable revision. Recheck affected paths after concurrent work lands. No application code was changed by this investigation and no live playback benchmark or full test suite was run.
