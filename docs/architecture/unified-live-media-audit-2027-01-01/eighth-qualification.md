# Eighth GStreamer qualification

## Decision

Keep the legacy reader as the production default. The GStreamer reader and the
new Windows worker integration remain opt-in. Clean deployment and real-media
coverage are outstanding. Six-channel AAC and Matroska AAC timing have failures,
and the worker increased render underruns and CPU in the editing trial.

Rust continues to own media state, CPAL owns the output device, and the
transport owns the clock. Offline FFmpeg is unchanged.

## Startup fault injection

A debug-only, one-shot injection publishes an older audio plan while retaining
the current transport anchor. It uses the normal device callback and transport
reseek paths. The qualification harness requests a 1,000 ms stale offset.

Three of four reader runs reached injection. All three rejected the injected
generation, recorded silent device buffers and zero source advances in that
generation, accepted a replacement seek and resumed consumption in the new
generation. One GStreamer run never reached injection. A buffer handoff is not
proof of acoustic output. The verifier is `tools/verify_gst_stale_start.py`.

## AAC negotiation

The native AAC and Windows Media Foundation encoders both produced usable 5.1
fixtures. Repeated seeks matched the reference channel mapping above 0.996
correlation. Both encoders normalized the requested 5.1(side) input to 5.1;
these runs therefore do not qualify a distinct side layout. Stereo passed too.

The native encoder's six-channel hexagonal fixture failed. The worker exited
with Windows status 3221225477 on one attempt and subsequent attempts returned
preroll errors. The Media Foundation encoder normalized the same input to 5.1.
The exact native failure origin is unconfirmed. No warning was suppressed.

Opt-in caps probes observed the `mfaacdec` sink receiving AAC caps before the
invalid-position warning. Successful six-channel runs subsequently exposed
raw output with mask `0x3f`. This locates the warning during negotiation and
shows valid output metadata for those fixtures. It does not identify the
decoder's internal cause or prove all layouts safe. The matrix includes
repeated seeks and source changes in one worker.

## Desktop worker

The Windows Rust supervisor is enabled only when the GStreamer reader is
selected and `OCTAVIUS_GST_AUDIO_WORKER` names an absolute worker executable.
It serializes requests, uses a 32 MiB mapping, checks IDs and generations,
limits retries, observes cancellation and timeouts, and owns a kill-on-close
Windows job. Decode errors are returned to the caller. The worker is not bundled
in the current installer.

In a 30-second desktop run, a debug-only termination after eight successful
requests caused a fresh worker and mapping to start; the retried request
completed. Two other requests were cancelled during startup. This is controlled
termination evidence, not a native crash or GPU-driver qualification.

In a separate 90-second paired editing run, each reader completed 9 seeks and
17 volume edits. Legacy/GStreamer sampled tree CPU was 175.97/235.22 seconds,
peak private bytes 1,113,686,016/1,157,140,480, and final render underruns 101/274.
Both reported zero device underrun frames. The worker run cancelled 11 requests
and discarded their workers. The endpoint capture reported 94/91 discontinuities
across 7,592/7,000 packets. These counters do not establish audible dropouts.
This is one development-host pair with repeated seeks, and the worker's
startup, cancellation and logging overhead need further measurement.

## Matroska

Generated 190-second FLAC and Opus fixtures matched closely at long positions.
All three codecs rejected windows that crossed the generated timestamp gap,
including seeks whose preroll crossed the gap. Later FLAC and Opus seeks
resumed successfully. FLAC correlation was 1.0 and Opus approximately
0.994–0.995 at the tested long positions.

AAC returned successful windows with a roughly 1,024-sample offset against
the timestamp-aware FFmpeg reference, including at 120 and 180 seconds.
The generated file's first packet reports 1,024 skipped samples and its
container carries a codec delay of about 21.33 ms. Shifting the request by
1,024 samples removed the measured lag in a follow-up check. This is evidence
consistent with an unhandled delay, not a validated general correction. The
reader is unchanged pending qualification of delay handling across files and
decoders. Early noise correlations were lower, so the shift alone does not
establish full sample equivalence.

No independent real-world Matroska or AAC files were supplied. The generated
fixtures and optional `--source-dir` inputs do not replace that coverage.

## Deployment

The curated runtime audit again reported zero forbidden imports, unresolved
imports and errors. The clean-machine preflight detected the local GStreamer
SDK and FFmpeg on PATH. No clean Windows VM or sandbox launcher was available
on this host. Clean installation, lifecycle module tracing, playback and
uninstall remain unqualified. The previous host installation result still
applies only to its own candidate.

## Next acceptance gates

1. Qualify the installer on a clean Windows machine with no SDK or FFmpeg on
   PATH, including module observation throughout install, playback and uninstall.
2. Resolve six-channel layouts that fail negotiation or terminate the worker,
   and test independent real AAC layouts without normalizing them in advance.
3. Correct and validate Matroska AAC delay handling against timestamp-aware
   references, including long seeks and discontinuities in real media.
4. Reduce worker cancellation churn and repeat longer editing and continuity
   trials before considering promotion. Package and qualify the worker as part
   of the installed candidate.

## Evidence

The [eighth-cycle evidence](evidence/eighth/) contains the fault verification,
AAC matrix, Matroska results, desktop summaries, preflight and test logs.
Raw application logs, journals and worker traces are in
[raw-traces.zip](evidence/eighth/raw-traces.zip). Extract it into
`evidence/eighth/` before rerunning the summary scripts.

The relevant scripts are `tools/run_desktop_audio_qualification.py`,
`tools/verify_gst_stale_start.py`, `tools/qualify_gst_aac_layout_matrix.py`,
`tools/qualify_matroska_discontinuities.py` and
`tools/summarize_gst_worker_desktop.py`. Use `--long` for the 190-second
Matroska fixtures. Both media-matrix scripts accept `--source-dir` for
additional local files. The desktop harness supports `--worker`,
`--worker-fail-once`, `--active-edits` and `--stale-start-ms` for isolated
debug qualification.
