# Native export pipeline exploration

**Partial** Two synthetic exports completed through the existing `run_export_job` profiling example. This is exploratory debug-artifact evidence. It does not qualify the current checkout or establish a release performance baseline.

## Execution

The example in `rust/export/crates/runtime/examples/export_profile.rs` generated a 640×360, 30 fps, 30-frame H.264/AAC MP4 workload. It used a test-pattern video and a separate 48 kHz tone. Two sequential runs used the same source files. Outputs and fixtures were written to a unique temporary directory.

The host reported an i5-10300H, 8 logical cores, 7.8 GB RAM, Windows 11 Home, GTX 1650 driver 32.0.16.1091 and Intel UHD driver 30.0.100.9805. The recorded counters identify GPU frames, without identifying the selected adapter.

| Measurement | Run 0 | Run 1 |
| --- | --- | --- |
| Wall time | 4,858.6 ms | 1,432.5 ms |
| Pipeline initialization | 2,060.9 ms | 375.0 ms |
| Audio mix | 1,173.1 ms | 61.1 ms |
| Render/evaluation | 745.8 ms | 382.7 ms |
| Probe validation | 436.8 ms | 377.8 ms |
| Sampled process working-set peak | 183.5 MB | 211.6 MB |
| GPU frames | 30 | 30 |
| Readback bytes | 27,648,000 | 27,648,000 |

The [observed log](export-profile-observed.log) contains the complete stage counters. Nested stage times overlap and must not be summed. The memory sampler observes only the process working set at roughly one-second intervals. Two runs cannot establish a stable tail distribution or attribute the difference to a particular cache.

## Output checks

The [independent inspection script](verify-export-outputs.py) used the system FFmpeg/ffprobe 8.1.2 to decode both outputs. Each had 30 video frames, no timestamp mismatches against the exact 30 fps grid, 640×360 H.264 video and stereo 48 kHz AAC. The video time base was 1/15360 and timestamps advanced by 512 ticks. The container and audio reported one second. Decoded video and float PCM hashes matched between runs. Audio RMS was 0.08830445 and peak was 0.12929238. The decoder returned 96,256 interleaved samples including codec padding.

Video reported full range, with no reported color space, transfer or primaries. This is a metadata observation for this profile, with no independent color oracle. Both runs warned that the video-only source lacked an audio stream. The separate tone still produced non-silent audio. Determine whether the audio mixer should skip video clips with no audio stream before treating the warning as a product defect.

## Provenance and limits

The example was compiled from the current example source using pre-existing debug rlibs. `libner_runtime-17562d0134dd8d1e.rlib` had SHA-256 `98F8E60D6967358B33675AAD89319079B826B47EBB4DAAA3C38B052BE4233D38`. The executable had SHA-256 `99E70375758963334381D41243F55E1FFB2D746E23E2F1D22FB6915FE0F5606A`. The example source hash was `6C812F16502CF737C648267C5526A52ACFDF1B54DCAB51FA3FB972DEB66ECF24`.

The manually linked build required `/FORCE:MULTIPLE` because two prebuilt variants of the same pulp version exported duplicate SIMD symbols. The linker ignored second definitions. This limits the reliability of both performance and numerical conclusions. The artifacts have no source-build attestation. Rebuild using the normal Cargo graph before using any result as a release gate.

The runtime reported FFmpeg 9.0.2 with pinned SHA-256 `3256173F3F8BFFD7DF12227C68ADF68025EDB1832273A9530688A7BB1ED8EDEC`. Source hashes were `7B8F348271DC178545C960489094A0220C25693D236768A9970E835D73EF5B8B` for video and `A112DF7324236AF8114637D78CAFBF60C1C3A793E3B0777C942E7C8DCB59222A` for audio.

For a properly built release run, use the repository's `export_profile` example with a fresh `OCTAVIUS_PROFILE_OUT` directory, explicit dimensions, frames, runs and `OCTAVIUS_EXPORT_PROFILE=1`. The example reuses existing source files in that directory. Compare larger and multilayer workloads, record adapter and fallback reasons, and validate decoded content against an independent reference. Matching the two outputs establishes repeatability for this workload only.

## Fractional-rate exploration

The [fractional export harness](verify-fractional-export.rs) passed 24000/1001 through settings, configuration and the native pipeline. Its disposable 48-frame output reported 24000/1001, time base 1/24000, 2.002 seconds and stereo 48 kHz AAC. Independent inspection found zero timestamp mismatches against the rational grid. Decoded audio was non-silent with RMS 0.08822038. Output SHA-256 was `4F9AB8028A68ABA77BBABAF53EACEEF5A26E66FE189BF5AEC7EBFFF64B629470`.

This exercises the historical fractional-rate risk beyond the time-grid utility. It shares the same debug-artifact and forced-link limitations. It does not establish desktop submission parity, preview parity or compressed audio alignment.

## Marked-range exploration

The same harness accepts a `window` argument and exports timeline frames [12, 36) at 24000/1001. The output had 24 frames and duration 1.001 seconds. The source video hashes matched between the full and window fixtures.

The [window comparison](verify-export-window.py) measured 56.139236 dB PSNR against full-export frames 12–35 and 19.876337 dB against frames 0–23. The first half-second of decoded audio had RMS error 0.001831105 at the expected 24,024-stereo-frame offset and 0.112798074 at zero offset. These comparisons support correct window positioning for this fixture. Lossy encoding prevents exact sample and pixel equality.

The comparison uses the full export as the reference and a periodic tone, so it cannot exclude all shared evaluation errors or periodic audio offsets. Add independently coded frame identifiers and nonperiodic audio impulses for release qualification.

The optional source-video comparison also measured 47.487925 dB against source frames 12–35 and 21.041750 dB against source frames 0–23. This provides a separate decoded source reference for the video window.

## Multilayer exploration

The same debug executable ran the example's multilayer workload once at 640×360, 30 fps, 30 frames. It includes overlapping clips, a fade, a scaled 10-bit FFV1 overlay, brightness and global grading. The [stage log](export-multilayer-observed.log) records 6,589.0 ms wall time, 1,862.9 ms render/evaluation, 1,106.8 ms media fetch, 346.3 ms effects, 108.3 ms grading and 1,802.4 ms audio mix. Sampled process working-set peak was 174.2 MB. The run reported 30 GPU frames and 27,648,000 readback bytes. Stage times overlap.

Independent probing found 30 frames with no timestamp mismatch, one second of H.264/AAC output and non-silent audio. The decoded video was inspected as a contact sheet. No independent effect, transition, grading or overlay pixel oracle was available, so visual correctness remains unverified. The mixer warned about the three video-only sources lacking audio streams.

This single run shares the forced-link and provenance limits above. It cannot establish a comparative speedup or qualify higher resolutions.

## Current-source confirmation

The current desktop development build rebuilt the native runtime. The same
fractional fixture was linked against its matching artifacts without the
previous linker override. Results and provenance are in
[Current-source build evidence](CURRENT_SOURCE_BUILD.md). The original
profile timings above retain their debug-artifact limitations.
