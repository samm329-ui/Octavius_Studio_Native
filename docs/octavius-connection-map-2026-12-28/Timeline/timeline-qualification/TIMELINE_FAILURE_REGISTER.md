# Failure register

| ID | Status | Reproduction and disposition |
|---|---|---|
| TML-O001 | Corrected in code | Move onto a clip whose linked companion is locked. Previously the resolver skipped the group and left an overlap. Both planners now reject; drag finalization discards the partial command list. Focused tests cover locked companions at 0, 0.1 and 100 ms offsets. A Rust fenced-batch test confirms exact project rollback and unchanged fence. Desktop GUI remains open. |
| TML-C001 | Corrected in code | Linked boundaries differing by 0.1 ms were treated differently by TS and Rust. TS now uses Rust's existing strict `< 0.5 ms` rule within the same link group. Both test runners read the same eight boundary fixtures, including frame-sized offsets and unrelated groups. Broader differential qualification remains open. |
| TML-A001 | Corrected in frontend | Superseded audio failure could invoke failure handling; a changed token could receive an old success callback. Both callbacks now check sequence, epoch, project generation, switch state and session token. Native handlers already validate ownership under the transport gate. Device and IPC race qualification remain open. |
| TML-O002 | Partially corrected | Linear color sampling works, but an interior color split is declined by the planner. Timeline razor, playhead and toolbar now explain the unsupported property before dispatch. Color interpolation remains unsupported for interior splits; menu and AI paths still need actionable rejection and native error details. |
| TML-C002 | Corrected in code | A delayed track-forward query can overwrite a newer selection. Guard request identity, project generation and clip/track state. GUI verification remains open. |
| TML-O003 | Corrected in code | Ripple confirmation previously reported success before native acceptance. It now waits for the native result and rejects a stale preview. GUI verification remains open. |
| TML-T001 | Corrected in tests | Earlier assertions expected authored keys only and an obsolete error string. Tests now retain authored keys, check synthesized boundary values and compare sampled interpolation. The audio mailbox test installs the required session token. |
| TML-P001 | Open | Media drop rollback, clipboard uncertainty and large-project resource behavior need integration evidence. |
| TML-T002 | Open | The existing GPU manifest adds serde while the engine lockfile omits it. Locked Cargo runs stop. The shared-boundary Rust test used an offline temporary lock adjustment, restored afterward. Coordinate the dependency and lockfile update with its owner. |

Source changes and tests are recorded in the [changelog](TIMELINE_CHANGELOG.md). No native desktop defect is claimed closed from source inspection alone.
