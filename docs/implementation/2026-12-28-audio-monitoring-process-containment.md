# Audio monitoring selection and complete child-process containment

Date: 2026-12-28

## What changed

### Audio monitoring output

The desktop audio path previously opened only the system default output device
and had no way to enumerate or switch devices. The implementation now:

- exposes host output devices through
  `octavius_playback::audio_session::output_devices`;
- resolves an explicit preferred device when a CPAL output stream is created,
  with an automatic fallback to the system default;
- adds the native commands `octavius_audio_output_devices` and
  `octavius_audio_output_set`;
- restarts the live audio session on a successful device change, so the choice
  applies to the running transport rather than only to the next session;
- rolls the preference back and restores the previous stream if opening the
  new device fails;
- persists the preference in the app data directory (`audio-output.txt`) and
  restores it during application setup;
- adds a native-shell Audio preference containing the monitor output selector.
  Browser-only previews show the system-default state without attempting native
  IPC.

The monitoring path remains 48 kHz stereo. Source-stream selection, preroll
seeking and the audio-master clock are unchanged.

### Export and helper process lifetime

Windows child processes previously relied on per-child job assignment. Exports
and muxers spawn descendants several crates below the shell, so a hard kill of
the shell could leave those helpers alive. The shell now:

- creates one private job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`;
- joins the current shell process to that job before startup work spawns
  children;
- inherits the job into every subsequent decoder, audio, muxer and export
  helper process, regardless of which Rust crate spawned it;
- keeps per-child assignment and cooperative cancel/reap as a fallback when
  the OS refuses self-assignment.

The existing per-child containment hook remains valid. When the shell is
already in the job, `assign_kill_on_close` reports success immediately instead
of attempting a redundant assignment.

## Files

- `rust/engine/crates/octavius-playback/src/audio_session.rs`
- `apps/desktop/src-tauri/src/commands/audio_output.rs`
- `apps/desktop/src-tauri/src/commands/mod.rs`
- `apps/desktop/src-tauri/src/app.rs`
- `apps/desktop/src-tauri/src/process_lifecycle.rs`
- `apps/editor-ui/src/features/editor/bridge/native-audio-output.ts`
- `apps/editor-ui/src/features/editor/settings/preferences-dialog.tsx`

## Evidence

| Check | Result |
| --- | --- |
| `pnpm --dir apps/editor-ui typecheck` | Pass |
| `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --quiet` | Pass (`CARGO_EXIT=0`) |
| Native audio bridge/transport regression set (35 tests) | Pass, 0 failures |
| `cargo test -p octavius-playback --lib` focused audio preparation test | 1 passed |
| `cargo test -p octavius-playback --lib` acceptance 3 output-quality test | 1 passed |

The bridge regression set covered native-authority routing, stream-preserving
source patches, and the controls used by the new preference.

## Verification boundary

Self-assignment to the containment job is a Windows process operation and is
covered by the build check, not by an in-process unit test; a process cannot
fully simulate its own hard kill from inside the test runner. Device switching
can only be exercised on a machine with two live audio outputs. Neither
physical playback nor a hard-kill injection was available during this change,
so those remain manual release checks rather than automated evidence.
