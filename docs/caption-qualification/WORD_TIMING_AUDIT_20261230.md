# Caption word timing audit — 2026-12-30

## Result

The 3 ms median is a real alignment failure. The 20 shortest intervals are each 2.5 ms, created by dividing the 50 ms gap from 23.650 to 23.700 seconds across 20 words. All 36 alignment trace entries match the published intervals. The source is the 25.1008125 s candidate recording, not a confirmed match to the original Hindi sample.

## Cause

1. Chunk 0 (0–15 s) transcribed `UW!` with very low confidence. The reconstructed word spans 0.020–14.960 s. The existing quality gate rejects it with `low_asr_confidence:0.00`.
2. `pipeline.rs` adds its evidence to the global list before the gate. Global deduplication in `alignment/evidence.rs` drops overlapping later evidence. This removes 13 of the 35 reconstructed words from chunk 1, including the words at 12.020–15.210 s.
3. The greedy matcher then assigns the first “पहले” to 21.290–22.000 s and an early “के” to 23.540–23.650 s. These are later occurrences. The next 20 words have no remaining usable anchors before “लिए,” at 23.700 s. Interpolation divides that 50 ms gap by 20, across four sentence groups.

## Controlled offline counterfactual

Replayed the captured token evidence with the same Rust alignment functions. The original replay matched every published interval. Excluding only the chunk rejected by the existing quality gate gave 35 measured words, 1 interpolated word and 0 intervals under 20 ms, compared with 7 measured, 29 interpolated and 20 under 20 ms. This is an offline experiment. No production behavior was changed or qualified by it. The remaining word is “War”.

## Evidence and limitations

- Input WAV SHA-256 `49546E720BDD5FAF9F1B58FFA02583084944DE39A8C2441E097735E96611458D`. Model `ggml-small-q5_1.bin`, language `hi`, default pipeline configuration.
- The reported RMS values measure waveform energy only. They do not establish speech identity or word boundaries. Direct listening was unavailable in this environment. An independent transcript or manually aligned reference is still needed to establish timing accuracy.
- The candidate was selected by duration and recency. The identities of the original three recordings remain unconfirmed. Whisper `-6` did not occur in this run.
- Full captured token evidence and replay output remain in `C:\Users\jishu\AppData\Local\Temp\octavius-caption-qualify-b558a481eafd40bd870ce7a5eac5943b` on this machine.
- Source trace is opt-in at DEBUG target `caption_timing_audit`. The test captures the trace and token evidence locally. No functional correction was applied.

## Per-word audit

Times are seconds. `W` means the current code labels the interval Whisper-token evidence, not independently verified speech. `I` means interpolated. The replay column excludes the rejected chunk’s evidence.

| # | Sentence | Word | Published start–end | Duration ms | Type | RMS | Replay start–end | Replay type |
|---:|---:|---|---|---:|:---:|---:|---|:---:|
| 0 | 0 | आप | 12.0000–13.3271 | 1327.1 | I | 0.1062 | 12.0200–12.1400 | W |
| 1 | 0 | आद | 13.3271–14.6543 | 1327.1 | I | 0.0641 | 12.1400–12.2800 | W |
| 2 | 0 | बद़ | 14.6543–15.9814 | 1327.1 | I | 0.0566 | 12.2800–12.4900 | W |
| 3 | 0 | बद्यब | 15.9814–17.3086 | 1327.1 | I | 0.0816 | 12.4900–12.8600 | W |
| 4 | 0 | पर | 17.3086–18.6357 | 1327.1 | I | 0.1232 | 12.8600–12.9500 | W |
| 5 | 0 | सब | 18.6357–19.9629 | 1327.1 | I | 0.0755 | 13.0500–13.1600 | W |
| 6 | 0 | से | 19.9629–21.2900 | 1327.1 | I | 0.0657 | 13.1600–13.2200 | W |
| 7 | 0 | पहले | 21.2900–22.0000 | 710.0 | W | 0.0542 | 13.3200–13.6300 | W |
| 8 | 1 | हिंदू | 22.0000–22.7700 | 770.0 | I | 0.1495 | 13.6300–14.0100 | W |
| 9 | 1 | मुसलिम | 22.7700–23.5400 | 770.0 | I | 0.1070 | 14.0100–14.4800 | W |
| 10 | 1 | के | 23.5400–23.6500 | 110.0 | W | 0.0969 | 14.4800–14.6300 | W |
| 11 | 1 | दंगे | 23.6500–23.6525 | 2.5 | I | 0.0111 | 14.6400–14.9400 | W |
| 12 | 1 | हुए, | 23.6525–23.6550 | 2.5 | I | 0.0354 | 14.9400–15.2100 | W |
| 13 | 1 | आप्टरासो | 23.6550–23.6575 | 2.5 | I | 0.0412 | 15.2100–15.8100 | W |
| 14 | 1 | त्रेपन | 23.6575–23.6600 | 2.5 | I | 0.0173 | 15.8200–16.2800 | W |
| 15 | 1 | में | 23.6600–23.6625 | 2.5 | I | 0.0379 | 16.2800–17.3100 | W |
| 16 | 2 | आप्टरासो | 23.6625–23.6650 | 2.5 | I | 0.0286 | 17.3200–18.2800 | W |
| 17 | 2 | संटावन, | 23.6650–23.6675 | 2.5 | I | 0.0143 | 18.3500–19.0500 | W |
| 18 | 2 | 1857, | 23.6675–23.6700 | 2.5 | I | 0.0206 | 19.1700–19.6800 | W |
| 19 | 2 | First | 23.6700–23.6725 | 2.5 | I | 0.0296 | 19.7700–19.9800 | W |
| 20 | 2 | War | 23.6725–23.6750 | 2.5 | I | 0.0171 | 19.9800–20.1300 | I |
| 21 | 2 | of | 23.6750–23.6775 | 2.5 | I | 0.0133 | 20.1300–20.2000 | W |
| 22 | 2 | Independence | 23.6775–23.6800 | 2.5 | I | 0.0132 | 20.2000–20.7300 | W |
| 23 | 2 | के | 23.6800–23.6825 | 2.5 | I | 0.0093 | 20.7300–20.9900 | W |
| 24 | 3 | भी | 23.6825–23.6850 | 2.5 | I | 0.0103 | 20.9900–21.1700 | W |
| 25 | 3 | पहले | 23.6850–23.6875 | 2.5 | I | 0.0095 | 21.2900–22.0000 | W |
| 26 | 4 | अंगरेजोने | 23.6875–23.6900 | 2.5 | I | 0.0109 | 22.1700–22.6400 | W |
| 27 | 4 | मामला | 23.6900–23.6925 | 2.5 | I | 0.0136 | 22.6400–22.9400 | W |
| 28 | 4 | ठान्डा | 23.6925–23.6950 | 2.5 | I | 0.0119 | 22.9400–23.3000 | W |
| 29 | 4 | करने | 23.6950–23.6975 | 2.5 | I | 0.0151 | 23.3000–23.5400 | W |
| 30 | 4 | के | 23.6975–23.7000 | 2.5 | I | 0.0089 | 23.5400–23.6500 | W |
| 31 | 4 | लिए, | 23.7000–23.8800 | 180.0 | W | 0.0897 | 23.7000–23.8800 | W |
| 32 | 4 | बहापर | 23.8800–24.1800 | 300.0 | W | 0.0859 | 23.8800–24.1800 | W |
| 33 | 4 | एक | 24.1800–24.2600 | 80.0 | W | 0.1195 | 24.1800–24.2600 | W |
| 34 | 5 | दिवार | 24.3000–24.5700 | 270.0 | W | 0.1114 | 24.3000–24.5700 | W |
| 35 | 5 | बरच्यागा | 24.6100–25.0400 | 430.0 | W | 0.1198 | 24.6100–25.0400 | W |

## Trace and reproduction

- `pipeline.rs` collects evidence before `validate_chunk`, then deduplicates all evidence at the sentence stage.
- `alignment/evidence.rs` removes overlapping evidence and greedily takes the next matching text. The interpolation run is bounded by the selected anchors.
- Run the ignored `audit_word_timing` test in `tests/timing_audit.rs` with `OCTAVIUS_CAPTION_TEST_WAVS`, `OCTAVIUS_CAPTION_TEST_MODEL`, `OCTAVIUS_CAPTION_TEST_LANG=hi` and `OCTAVIUS_CAPTION_AUDIT_OUTPUT` set. Run `replay_saved_timing_evidence` with `OCTAVIUS_CAPTION_AUDIT_INPUT` pointing to the resulting JSON. Optional `OCTAVIUS_CAPTION_AUDIT_REPLAY_OUTPUT` saves both replay timelines.

Release timing accuracy remains unqualified. No commit, push or merge was performed.
