# 19 — Runtime verification workflow (final gate)

One controlled Windows debug-build session. It uses the existing launcher and
the existing MDS instrumentation. It does not introduce another diagnostics
system. Do not perform a second run unless the first session is invalidated
before editing begins.

## 0. Preflight (optional, already passed on this host)

The physical output endpoint is checked separately from the GUI session:

```powershell
cd D:\Octavius_Studio_Native\rust\engine
cargo test -j 1 -p octavius-playback --features audio-device `
  --test wasapi_loopback_test -- --ignored --nocapture
```

Expected: `hz=440.0 expected=440.0` in the `STAGE0_WASAPI` line. This records
the default output endpoint through WASAPI loopback. It is not a substitute
for listening during the UI session.

## 1. Start the debug application

Use the existing launcher unchanged:

```powershell
cd D:\Octavius_Studio_Native
docs\70_ULTIMATE_STRESS_TEST\tools\launch_tauri.bat
```

Wait for the editor window. Do not close the terminal. Use the real
27-minute media file throughout; the exact path is:

`[REAL_27_MIN_MEDIA]`

The machine must be quiet (no other audio playback, notifications or video)
and the Windows default output endpoint must be the device you can hear.

## 2. Start MDS and establish the import baseline

In a second PowerShell window:

```powershell
cd D:\Octavius_Studio_Native
$env:OCTAVIUS_MDS_ROOT = 'D:\Octavius_Studio_Native\docs\performance-investigation\mds-runtime-gate'
$env:OCTAVIUS_MDS_SCENARIO = 'audio-runtime-gate'

node docs\performance-investigation\tools\mds_cdp_control.mjs start
node docs\performance-investigation\tools\mds_cdp_control.mjs mark baseline_ready "app idle before import"
```

The control script connects only to the WebView2 debugging port opened by the
BAT launcher and invokes the existing `octavius_mds_*` commands. The session
directory is printed as `dir`; keep it for analysis.

Start the MDS session **before** importing the file.

## 3. Import and insert

1. Mark and import the real 27-minute file:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark import_start "27-minute media"
   ```
   Import the file through the normal editor UI.
2. When the asset is complete and selectable, mark:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark import_complete "asset usable"
   ```
3. Insert it onto an audio track. The new code point
   `ui-timeline / waveform_first_paint` records once per clip, after the first
   painted waveform frame, with `clip`, `asset`, `native`, bucket count, tile
   count and trim values in its detail.
4. Mark the insertion:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark timeline_inserted "clip visible on timeline"
   ```

Record the elapsed time from `import_start` to the first
`waveform_first_paint` point and from `timeline_inserted` to the first painted
samples. If no point appears for the clip, the waveform did not paint and that
is a gate failure, not a missing measurement.

## 4. Playback, readiness and seeking

1. Start playback and mark before pressing play:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark playback_start "first playback after import"
   ```
2. Wait for audio to be audible. Existing `pb-audio` points carry
   `device_status`, `buffering`, `playhead_audio_ready`, `underruns` and plan
   revision. Observe the first audible playback and the readiness transition.
3. Seek to 14:00 and let audio resume; observe the waveform and markers in
   the MDS point stream. Then seek backward to about 12:00 and let audio
   resume.
4. Mark `seek_forward` and `seek_backward` immediately after those seeks:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark seek_forward "seek to 14:00"
   ```
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark seek_backward "seek back to about 12:00"
   ```

## 5. Delete during playback and prove the gap is silent

1. While playback is audible, delete the current clip. Do not pause first.
   Mark immediately before and after:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark delete_during_playback_start "audible clip"
   ```
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark delete_during_playback_done "deleted while playing"
   ```
   Listen for continuation of the deleted audio. There must be no stale tail
   after the replacement plan takes over.
2. To test silence in a gap, create a middle section (for example split the
   clip twice so a middle piece can be removed), ensure dialogue/audio is
   audible on both sides, then delete only the middle piece with ripple
   editing off. Play from just before the gap through the whole gap.
3. Listen for silence in the deleted interval and for audio resuming at the
   next clip. Mark the playback span:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark gap_playback_start "play across deleted gap"
   ```
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark gap_playback_end "past gap"
   ```

## 6. Split and trim while playing

1. Start playback and let it run. Split a clip at the current playhead. Mark
   before and after:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark split_during_playback "playhead split"
   ```
2. Without stopping, trim the end of a clip earlier. Mark the trim:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark trim_during_playback "trim while playing"
   ```
3. Observe that the waveform remains aligned and scaled consistently after
   both operations and that playback does not stop, jump back or play stale
   samples.

## 7. Clip and track effects during a live session

Use an audible, live-safe gain effect. If the UI exposes a track-effect
control, also exercise it.

1. While playing, add a gain effect to the active clip. Change its gain
   parameter and disable/re-enable it. Remove it. Mark each action:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark effect_add "gain on clip while playing"
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark effect_param "gain parameter change while playing"
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark effect_toggle "enable/disable while playing"
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark effect_remove "remove while playing"
   ```
2. If track effects are exposed, add one to the track, change it, disable and
   enable it, then remove it. Mark:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark track_effect_change "track effects while playing"
   ```
3. Confirm the change is audible during the same playback session. A
   parameter change uses the continuous path; add/remove/toggle use a
   replacement session. The source code and the focused tests cover both, but
   this session is the audible confirmation.

## 8. Preview, memory and stop

1. Scrub and play while watching the preview. Mark:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark preview_observed "play/scrub preview"
   ```
   Preview frame request/delivery points are emitted by the existing backend
   MDS hooks and appear in the same trace.
2. Let the editor sit on the timeline for a short stable interval after the
   edits. Mark:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs mark memory_observation_end "after edit session"
   ```
   MDS resource samples provide memory, buffer, underrun, plan revision and
   waveform cache bytes. No separate sampler is used.
3. Stop MDS before closing the app so artifacts and automated analysis are
   finalized:
   ```powershell
   node docs\performance-investigation\tools\mds_cdp_control.mjs stop
   ```
   Copy the returned `dir` and confirm `analysis_ok: true`.
4. Close the application normally. Do not kill the process.

## 9. Evidence extraction

The MDS session directory contains the trace and the generated report. The
gate result will use:

| Requirement | Evidence |
|---|---|
| Device output | `wasapi_loopback_test` result above |
| Import completion | `import_start` / `import_complete` marks and the import dispatch span if present |
| First visible waveform pixels | `ui-timeline / waveform_first_paint` point |
| First audible playback/readiness | `pb-audio` readiness points and listening observation |
| Seek forward/back | `seek_*` marks, seek dispatch spans and post-seek readiness |
| Delete + gap | `delete_during_playback_*` and `gap_playback_*` marks, plan revision events, no output in the captured interval |
| Split/trim | `split_*` / `trim_*` marks and `audio_revision` progression |
| Effect add/remove/toggle | effect marks, structural/continuous revision events, audible confirmation |
| Buffering/underruns/revisions/memory | `pb-audio` detail fields and MDS resource samples |
| Preview frame request/delivery | backend preview points in the same MDS session |

**Do not treat the 27-minute session-consumer capture as a physical-device
measurement.** The separate loopback probe covers the physical endpoint.
