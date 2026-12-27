# Native legacy batch ownership reproduction

**Defective** The existing native `Store` was exercised using `verify-native-batch-ownership.rs`. A begins and renames the project. B begins independently and solos a track. A cancels with restore before B ends. The result is `name=gesture A, solo=false`. Independent ownership would restore the original name and preserve B's solo. The harness asserts the observed result and exited 0.

`dispatch.rs:472-484,621-645` maintains a nesting stack without owner identities. The reproduction shows the consequence of out-of-order close. It does not establish how often independent gestures overlap in the desktop UI. The caller trace in [IPC and reconciliation](IPC_AND_RECONCILIATION.md) identifies separate effect and keyframe gesture owners.

The Windows debug `liboctavius_app-e2f5c79ad2e0cea9.rlib` had SHA-256 `2C7177447718CDDFCFC7D3AF6534A51C50BB308AAE26CD5D2F7AAA89577DC854`. The current dispatch source hash was `40BC1398A409342295E18DFF5378D5C9B6BA075EA96686C4E5889F5B9DCFC427`. The artifact lacks a source-build attestation. The current source independently contains the same stack behavior.

The harness was compiled with rustc 1.97.1, `--edition=2021`, `-C debuginfo=0`, the Cargo debug dependency directory, the matching app and core rlibs, and the GStreamer SDK `lib` search path. The SDK `bin` directory was added to PATH for that process. The executable was written to a unique temporary directory. Rebuild from the intended checkout before release qualification.

The correction belongs at the gesture ownership boundary. Prefer the existing fenced batch mechanism for independently owned gestures. Preserve genuine nesting, and test both close orders, cancellation without restore, undo/redo, and project replacement.

The same defect is reproduced against a freshly built current-source application library. See [current-source build evidence](CURRENT_SOURCE_BUILD.md).
