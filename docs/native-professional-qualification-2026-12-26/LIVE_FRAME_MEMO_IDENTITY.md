# Live frame fallback enters the exact-request memo

**Defective in the controlled provider reproduction.** The GStreamer live
peek can return the newest available frame when decoding is behind. With a
loop range armed, the provider stores that frame under the requested time.
The blocking `get_frame` path accepts the same memo entry without checking
the returned frame's timestamp. The observed defect crosses the live/exact
request boundary.

## Evidence

The [probe](verify-mixed-device-workload.rs) creates a 640×360, 30 fps,
four-second H.264 source and uses the production GStreamer provider. It
separately decodes the source to RGBA with FFmpeg. In the
[recorded run](preview-provider-blocking-memo.log), a live request at
2,833.333 ms returned a frame with PTS 1,033.333 ms. The mean absolute RGBA
difference was 10.250 against the requested frame and 1.553 against the frame
at the returned PTS. Conversion differences between decoders remain, so the
two reference comparisons are not expected to be byte-identical.

The controlled loop case primes at zero, waits 250 ms and requests 3,000 ms
with a loop range armed. The live peek returned PTS 233.333 ms. Repeating the
request returned the same payload. A subsequent blocking `get_frame(3000)`
also returned PTS 233.333 ms with the same payload. The probe passed because
it checks execution and payload shape and reports the identity discrepancy.
It does not assert that stale output is acceptable.

## Boundary trace

1. Input is the same source identity and requested source time.
2. The live producer supplies a decoded frame with its actual PTS.
   The queue explicitly permits a late fallback for live peeks.
3. `gstreamer_provider.rs::try_get_frame_for` calls `memoize` using the
   requested time when replay retention is enabled. The memo key uses source
   identity and rounded requested frame index. The stored frame retains its
   earlier PTS. This is the first boundary where the exact-request identity
   is lost.
4. `get_frame` returns a `memo_get` hit before attempting a blocking decode.
   `prime_for_consumer` also returns early on a memo hit.
5. GPU media upload accepts a valid non-synthetic frame payload. A valid
   buffer does not establish temporal identity.
6. No actual monitor capture was made in this probe. The full desktop
   occurrence rate and the behavior of other provider instances remain open.

## Correction and acceptance

Keep the live fallback policy explicit and carry actual source PTS with any
held result. Admit a frame to an exact-request memo only when it satisfies
the source's frame-selection contract. Alternatively separate live fallback
retention from exact-request caching. Apply the same check on blocking cache
lookup, including source identity, precision, geometry and color configuration.
Use the source timebase and frame intervals for VFR and fractional rates.

Test a deliberately delayed decoder with loop retention on and off, repeated
requests, backward seeks, source replacement and exact reads after live
fallback. Compare both timestamps and pixels with an independent reference.
Then capture the requested, decoded, uploaded and presented frame identities
through the live worker. This is separate from the
[high-precision canonical stream finding](HELD_CANONICAL_FRAME_FINDING.md).

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --preview-identity`
from the repository root. The timed live probe is sensitive to host scheduling;
the controlled loop case can report `not_ready` on a different run.
