# Current-source build evidence

The current-source core library test suite also passed 351 tests with
`cargo test --offline --manifest-path rust/engine/Cargo.toml -p octavius-core --lib -j 1`.
The test phase took 8.15 seconds. This does not supersede the separate
counterexamples for overlapping edits and split behavior.

`cargo test --offline --manifest-path rust/export/Cargo.toml -p ner-color --lib -j 1`
passed 65 tests. The separate [precision probe](FOOTAGE_PRECISION_QUALIFICATION.md)
checks a float ramp and extended values through the actual conversion API.

`cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-format --lib -j 1`
passed 24 tests. The [log](native-format-tests.log) covers format compatibility,
atomic writes and recovery. It does not exercise the desktop save lifecycle.

`cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-app --lib -j 1 -- --test-threads=1`
passed 318 tests, with one ignored ingest-timing diagnostic. The
[application library log](native-app-tests.log) covers native state and service
contracts. It does not establish the mounted UI or physical output behavior.

`cargo test --offline --locked --manifest-path rust/export/Cargo.toml -p ner-evaluation --no-default-features --lib -j 1 -- --test-threads=1`
passed 479 tests. The [evaluation log](native-evaluation-tests.log) excludes
default features including Skia paint. The separate time-remap reproduction
still demonstrates a numerical counterexample outside the passing suite.

The targeted [renderer parity gates](native-render-parity-tests.log) passed
two tests with GPU measurements. The [rendering profile gates](native-render-profile-tests.log)
passed nine tests and reported a GTX 1650 for the FP16 frame test. The
first renderer test build took eight minutes with `-j 1`. See
[render and color contracts](RENDER_AND_COLOR_CONTRACTS.md) for scope.

The previous native reproductions used pre-existing debug libraries. A new offline build now establishes current-source evidence for the evaluation time-remap finding.

| Check | Result |
| --- | --- |
| `cargo test --offline --manifest-path rust/export/Cargo.toml -p ner-curves --lib -j 1` | 19 passed, 0 failed. Built from the current working tree. |
| `cargo build --offline --manifest-path rust/export/Cargo.toml -p ner-evaluation --no-default-features --lib -j 1 --message-format=json` | Exit 0, 10m 10s. Cargo reported fresh=false for the evaluation and curves artifacts. |
| Current-source native time-remap harness | Exit 0. Ease-in-out midpoint 250.000000 ms versus the independent approximately 85.625 ms reference. Linear 0–200% ramp at 500 ms resolves to 250.000000 ms. |
| `cargo build --offline --manifest-path rust/engine/Cargo.toml -p octavius-core --lib -j 1 --message-format=json` | Exit 0, 26.27 s. Cargo reported fresh=false for the core and curves artifacts. |
| Current-source native edit harnesses | Reverse overwrite, keyed split and animated split all reproduced their reported defects. Each harness exited 0 while asserting the observed defective behavior. |

The build used rustc 1.97.1 and the existing `D:\octavius-tauri-target` cache. The harness linked the newly built `libner_evaluation.rlib` and `libner_curves-d52edb8728b82bb7.rlib`. The evaluation build disabled default features, including Skia paint. It does not qualify rendering or the desktop shell.

| Artifact or source | SHA-256 |
| --- | --- |
| Evaluation rlib | `B7A74AA52A79987BE83168971A29E2C7CCFEEAAAFC984A692C29EFF183D6D665` |
| Curves rlib | `8A93265A7A7CA7D1B5FF671CD93799E31D44FFAE25F2D2DB615D6CA014FA1F66` |
| evaluation/src/keyframe_eval.rs | `5F03A726B3CBD4FF4616F8CE753C42EF5C79DF6A7DE4E319B28BCF19E776C522` |
| curves/src/sampler.rs | `EAA9ECFF07DF9293B38CD37CB6D3B7209DC129047B22CBA69D4D5F0C0862B547` |
| Core rlib | `91473F245F483A314D76B6F9721B98F7839D19DEE7F0E56E816FC08AF7993FFF` |
| Engine curves rlib | `99D3B2B30729ECE24789221EDC44C38CF7BCCCB296AFE7C1A77F62FA54866C4D` |

The [harness](verify-native-time-remap.rs) asserts the observed defect. This is a passing reproduction, with the product contract still defective. Full preview and export behavior for the same ramp remains unverified.

The [reverse overwrite](REVERSE_OVERWRITE_FINDING.md), [keyed split](KEYED_SPLIT_FINDING.md) and [animated split](ANIMATED_SPLIT_FINDING.md) harnesses also linked the newly built core and matching engine curves and Serde artifacts. The core build uses the engine workspace dependency graph, which differs from the standalone export workspace graph.

## Native application library

`cargo build --offline --manifest-path rust/engine/Cargo.toml -p octavius-app --lib -j 1 --message-format=json`
completed successfully in 7m 27s with the installed GStreamer SDK. Cargo
reported fresh=false for the application and core libraries. The
[current batch harness](verify-native-batch-ownership.rs) linked these
artifacts without a linker override and reproduced `name=gesture A,
solo=false` after the out-of-order cancellation. The harness exited 0
because it asserts the observed defect.

| Artifact | SHA-256 |
| --- | --- |
| Application library | `9548A2608425ADBA3FDF14603D16E28A83DC263E1FEF1819F80A6F80C55AD18F` |
| Core library in application dependency graph | `A2F293827A12840CC264ABDDF5AF2F8C32906CFFCDC8D8CEF4349807543964A9` |
| dispatch.rs | `40BC1398A409342295E18DFF5378D5C9B6BA075EA96686C4E5889F5B9DCFC427` |

This builds the application library and its dependencies in the development
profile. The Tauri executable, interactive gesture overlap and packaged
release remain unqualified.

## Audio library

`cargo build --offline --manifest-path rust/export/Cargo.toml -p ner-audio --lib -j 1 --message-format=json`
completed successfully in 4m 27s. Cargo reported fresh=false for the audio
and protocol libraries. The [split](verify-native-audio-split.rs) and
[waveform](verify-native-waveform.rs) probes linked the matching current
artifacts without linker overrides. Unfaded split differences were zero for
both 44.1 and 48 kHz fixtures. Copied fades produced boundary peaks of
0.68831974 and 0.73244423 respectively. Waveform extrema and RMS matched the
fixture reference within the harness tolerance, including a second bounded
decode request. The reference normalization difference was 0.000030518.
These checks end at PCM or bucket output and exclude device playback and
mounted canvas rendering.

## Desktop shell development build

`cargo build --offline --manifest-path apps/desktop/src-tauri/Cargo.toml --bin octavius-tauri-shell -j 1 --message-format=json`
completed successfully in 1m 47s using the existing target cache. The
build script verified the pinned browser and FFmpeg runtime files and the
GStreamer SDK prerequisites. The development executable SHA-256 was
`EE19BB04C20D652B9C407D82924741E37CC8839D2F0024232FF8074C6E01154B`.
The cached dependencies and development profile make this a build check
only. Release packaging, embedded frontend freshness and device behavior
require separate evidence.

Audio rlib SHA-256 D07EA661CA8BA36482D89DA9B9F33051A43A7CE9BD3C0660258154D3EC3B957D. Protocol rlib SHA-256 D89CCC7036B39D2ECE31436997A3F7813A764B505526ED03FA1C5D73A6D36930.

## Current-source export runtime

The successful desktop build rebuilt `ner-runtime` with fresh=false in Cargo's
artifact record. Its SHA-256 is
`98F8E60D6967358B33675AAD89319079B826B47EBB4DAAA3C38B052BE4233D38`.
The resulting hash matches the earlier debug artifact. The fractional export
probe linked against the matching shell dependency graph without
`/FORCE:MULTIPLE`. The GStreamer, Windows import and Skia library search
paths were supplied explicitly.

Both exports completed. Independent decoding found 48 and 24 frames with
zero timestamp mismatches at 24000/1001. Audio was stereo 48 kHz AAC with
RMS 0.08822038 and 0.08816387. The marked window matched source frames
12–35 at 47.487925 dB PSNR and the full export at 56.139236 dB.
The zero-offset comparisons were 21.041750 and 19.876337 dB respectively.
Audio RMS error was 0.001831105 at the expected offset and 0.112798074
at zero offset. Video reported full range and omitted primaries, transfer
and color space tags. These results cover the synthetic fixture and
development graph. Preview parity, release performance and physical output
remain unverified.
