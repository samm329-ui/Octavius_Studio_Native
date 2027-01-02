# Seventh GStreamer qualification

## Decision

Keep the legacy live reader as the production default. GStreamer remains opt-in. CPAL owns the output device, the transport owns the clock, Rust owns media state, and offline FFmpeg remains unchanged. The persistent worker is a qualification prototype and is not connected to desktop playback.

## Startup admission

The device callback now checks the device-ready status, current generation, ring priming and the transport position before reading the first buffer. A position outside the 50 ms admission tolerance is held silent and requests a transport-owned reseek. The transport's start observation is carried through preparation so elapsed work is included in the comparison. Normal output continues after admission. The projection uses the session playback rate.

The opt-in bounded journal records device initialization and readiness, transport start, seek and plan events, window readiness, first callback, admission or rejection, and first valid device cursor. Event times are monotonic within the journal. A valid device cursor and a buffer handoff do not establish acoustic output time.

Two focused arithmetic and stale-position tests passed. Two short paired desktop trials produced three admitted playback generations across four reader runs. No pre-eligibility consumption or rejection was observed in those generations. One GStreamer trial did not reach valid playback, and the desktop runs did not exercise the rejection path. The per-session journals and summaries are in `evidence/seventh/startup-admission/`.

## Channel mapping

The generated mono, stereo, 5.1 back and 5.1 side PCM fixtures matched exactly. The native stereo fold uses the same left/right surround positions for the two six-channel layouts and omits LFE.

The warning reproduced with six-channel AAC and the selected GStreamer factory was `mfaacdec`. The warning occurred during decoder setup before the raw pad exposed a six-channel `0x3f` mask. The same warning was absent for the tested mono and stereo AAC. Independent per-channel tones in the encoded six-channel fixture matched the corresponding FFmpeg reference channels with correlations above 0.995. This supports the tested output mapping. It does not prove the warning is harmless for all AAC layouts. The two AAC fixtures may be normalized to the same encoded layout by the fixture encoder. The warning remains visible and unresolved pending an upstream decoder fix or a separately qualified decoder. No warning suppression or libav plugin was added.

## Persistent worker

The Windows qualification worker accepts one request at a time over bounded JSON control messages and writes PCM into a named, 32 MiB shared mapping. Acknowledgements include request ID and generation. The supervisor rejects stale responses, creates a new mapping and generation on restart, permits one transport retry, and owns shutdown. Cancellation and timeout terminate the owned worker. A qualification delay makes the in-flight termination tests deterministic.

The controlled cancellation, timeout and process-termination tests passed, as did PCM parity and mapping-size rejection. These tests do not establish containment of a native decoder or graphics-driver crash. The desktop does not use this worker.

## Matroska

Long seeks previously rejected normal millisecond-quantized timestamps. The reader now seeks to a preceding key unit with one second of preroll and checks cumulative sample timing for Matroska. Short requests still decode from the origin. A generated 190-second FLAC Matroska fixture matched the reference at 125, 9,000, 15,000, 60,000, 120,000 and 180,000 ms, including a repeated seek. Warm request times were 15â€“31 ms in that run. The first request included cold initialization. Real-world discontinuities, other codecs and unusual timestamps remain open.

## Desktop playback

A paired two-minute test on the development machine used an isolated WebView profile and a generated project. The legacy reader reported four render underruns, GStreamer two. Both reported zero audio-output underrun frames. WASAPI reported two and seven endpoint discontinuities respectively. These counters describe different events. The loopback capture includes startup and shutdown, and zero-RMS packets alone do not establish an audible dropout. Clock maxima were 21.409 ms and 27.120 ms respectively. Surface acquisition medians were 0.094 ms and 0.072 ms. These are API timings, with no physical scanout measurement.

The additional short runs record render-hold events and timestamped loopback packets for approximate correlation. See the evidence directory for individual results.

## Packaging

The separate curated runtime contains 38 plugins and 74 runtime DLLs. Static audit reported zero forbidden imports, unresolved imports and errors. An unsigned debug NSIS candidate was built and installed on the development host. All 11 decoder tests passed against the installed runtime, and both readers completed a 30-second desktop trial. Sampled GStreamer modules came from the temporary installation. Sampling can miss short-lived modules and reported two errors in the legacy run. The installer was uninstalled and no Octavius uninstall registration remained.

The clean-machine preflight rejected this host because FFmpeg was on PATH. It detected no SDK directory or GStreamer executable on PATH. The host result does not establish clean-machine isolation. A clean Windows VM or machine remains required, including installation, codec tests, loaded-module observation, playback and uninstall. The qualification script supports `--clean-machine` preflight and an explicit FFmpeg fixture encoder.

The eighth-cycle preflight was updated to check the user's standard SDK directory as well and detected the installed GStreamer SDK there.

## Evidence and reproduction

The [evidence directory](evidence/seventh/) contains build and test logs, channel comparisons, long Matroska results, worker results, runtime audit, installer configuration and desktop summaries. Raw journals and application logs are in [raw-traces.zip](evidence/seventh/raw-traces.zip). Extract the archive into `evidence/seventh/` before rerunning the summary scripts. The temporary runtime and generated media were removed after qualification. Recreate the runtime with `tools/stage_gstreamer_clean_candidate.py` using the Windows SDK and a new destination, then audit it with `tools/audit_gstreamer_audio_dependencies.py --static-only --require-clean-package`.

The other qualification scripts in `tools/` are `qualify_persistent_gst_worker.py`, `qualify_gst_channel_layouts.py`, `qualify_long_matroska.py`, `run_desktop_audio_qualification.py`, `summarize_gst_startup_admission.py`, `summarize_render_loopback.py` and `qualify_nsis_candidate.py`.

Production promotion remains blocked on clean-machine deployment, the AAC warning and broader failure and continuity qualification.
