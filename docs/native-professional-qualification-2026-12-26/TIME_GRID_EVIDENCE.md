# Native time-grid arithmetic

**Confirmed** `verify-native-time-grid.rs` ran against the existing Windows debug core artifact. It checked 150,045 CFR and audio-grid cases over 24, 24000/1001, 30000/1001, 60000/1001 and 25 fps. It compared exact frame boundaries and last-frame-before selection with integer indices. Audio sample positions at 44.1 and 48 kHz were compared with independent integer ties-to-even arithmetic. Additional VFR boundary and reverse cases passed. Exit status was 0.

The harness exercises the public functions in `octavius-core/src/time_convert.rs`, including `frame_at`, `last_frame_before`, `source_at` and `audio_source_at`. The linked artifact hash is in [reverse overwrite](REVERSE_OVERWRITE_FINDING.md). It lacks source-build attestation. Source inspection confirms the checked rational arithmetic on these paths.

**Partial** The renderer and playback engine also use millisecond and sample-domain paths. A passing utility test does not show that every caller uses it, or that decoder timestamps, audio resampling and muxed timestamps remain aligned. The VFR map assumes ordered PTS values. Test malformed tables and actual media boundaries separately.

**Recommendation** Retain this integer oracle for boundary tests. Trace each production conversion to its actual rounding policy and compare decoded output at fractional rates, nonzero source starts, seeks and splits. Use absolute sample positions or carried remainders across blocks. Keep the nonlinear and keyed-split defects separate from the passing grid utilities.
