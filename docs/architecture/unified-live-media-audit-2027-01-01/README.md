# Unified live media audit

This folder records the initial investigation and subsequent live-reader implementation and qualification. Offline export remains unchanged. Earlier reports describe the state at the time of each investigation.

## Findings

The current program video path uses GStreamer, but live audio is an Octavius session with native DSP, a bounded PCM ring and a CPAL device stream. Its decoder policy can select Symphonia or FFmpeg. The session and transport contain valuable preparation, seek, clock and recovery behavior. Replacing the session wholesale with a generic GStreamer player would lose those contracts.

The staged Windows GStreamer runtime contains `gstlibav.dll` and FFmpeg DLLs. An isolated inspection of that staged runtime found `avdec_aac` from the libav plugin. Therefore the current staged runtime fails the requested dependency isolation. This does not establish which decoder a particular desktop playback selected.

## Deliverables

1. [Current audio architecture](audio-architecture.md)
2. [Numbered source excerpts](source-evidence.md)
3. [GStreamer capability matrix](gstreamer-capabilities.md)
4. [Dependency and removal matrix](dependency-matrix.md) and [line inventory](dependency-inventory.tsv)
5. [Unified live design](unified-design.md)
6. [Migration and qualification](migration-and-qualification.md)
7. [Dependency audit and release gates](dependency-audit.md)
8. [Live reader implementation](live-reader-implementation.md)
9. [Extended reader qualification](extended-reader-qualification.md)
10. [Second reader qualification](second-qualification.md)
11. [Third desktop qualification](third-desktop-qualification.md)
12. [Fourth GStreamer qualification](fourth-qualification.md)
13. [Fifth GStreamer qualification](fifth-qualification.md)
14. [Sixth GStreamer qualification](sixth-qualification.md)
15. [Seventh GStreamer qualification](seventh-qualification.md)
16. [Eighth GStreamer qualification](eighth-qualification.md)
17. [Ninth GStreamer qualification](ninth-qualification.md)
18. [Tenth GStreamer qualification](tenth-qualification.md)
19. [Eleventh GStreamer qualification](eleventh-qualification.md)
20. [Twelfth GStreamer resource-contention investigation](twelfth-qualification.md)

## Evidence labels

* **Verified** means an explicitly reported command or runtime observation in this audit.
* **Source-confirmed** means the cited implementation shows the behavior.
* **Risk** means a plausible failure requiring a test.
* **Unverified** means evidence is insufficient.

## Inspection context

Branch `docs/readme-studio-gallery`, HEAD `cf95052f76df159df8f2e4017e19c280cfea9edd`. The working tree was dirty and changing concurrently. The audit describes the inspected working files. Recheck affected lines against the revision used for implementation.

The staged plugin inspection was a separate process with its own registry and system plugin search disabled. It verified plugin discovery only. It did not run the desktop application or audio hardware. Standalone ring and clock tests passed 9/9. A targeted Cargo test attempt waited on the build-directory lock and was stopped to avoid interfering with the concurrent build. Full session qualification remains outstanding.

The TSV is a lexical inventory of source/config references, including tests and comments. It is a review aid, not a proof that each match executes. Generated binaries, vendored source and lockfiles require separate dependency inspection.
