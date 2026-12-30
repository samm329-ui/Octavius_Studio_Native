# Timeline changelog

| Date | ID | Files | Change | Evidence |
|---|---|---|---|---|
| 2026-12-28 | TML-O001 | `timeline-overwrite.ts`, `timeline-drag-session.ts`, `timeline_ops.rs` | Reject locked linked groups and discard failed local drag plans | TS focused tests and one Rust rejection test |
| 2026-12-28 | TML-C001 | `timeline-overwrite.ts` | Match the existing Rust boundary rule | Shared TypeScript and Rust boundary fixtures passed |
| 2026-12-28 | TML-C002 | `timeline-clip-interactions.ts` | Ignore obsolete track-forward responses | Source review; GUI test pending |
| 2026-12-28 | TML-O003 | `timeline-ripple-actions.ts` | Await native confirmation and invalidate stale previews | Focused regression suite; GUI test pending |
| 2026-12-28 | TML-T001 | `timeline-locked-overwrite-regression.test.ts`, `timeline_ops_tests.rs` | Add focused regression fixtures | See evidence ledger |
| 2026-12-28 | TML-A001 | `audio-param-sync.ts` | Guard success and failure callbacks with session, sequence and project identity | Focused audio tests passed |
| 2026-12-28 | TML-O002 | `split-guard.ts`, `timeline-split-request.ts`, `timeline-clip-interactions.ts`, `playhead.tsx`, `editing-toolbar.tsx` | Explain unsupported interactive animation splits | Focused keyframe tests and typecheck passed |
| 2026-12-28 | TML-O001 | `dispatch_fenced.rs` | Add native store rollback test for a move followed by rejected overwrite | Native test passed |
| 2026-12-28 | TML-T001 | `command-mailbox.test.ts`, `timeline-overwrite-keyframes.test.ts` | Correct session fixture and verify synthesized boundary values | Focused tests passed |
