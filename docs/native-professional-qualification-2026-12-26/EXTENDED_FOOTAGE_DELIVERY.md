# Extended footage delivery

The [canonical provider probe](verify-extended-provider.rs) and
[fixture comparison](verify-extended-footage-delivery.py) exercise the native
GStreamer provider on RGB8 AVC, YCbCr8 AVC, VP9 10-bit, AV1 10-bit and
ProRes 422 HQ. [Results](extended-footage-canonical.log) compare sampled
pixels against independently decoded FFmpeg RGBA8 references.

At 1500 ms, RGB8 AVC, YCbCr8 AVC and ProRes returned PTS 1500 ms and
matched reference frame 45 most closely. VP9 and AV1 returned PTS 1467 ms
and matched frame 44. All five failed the subsequent backward seek to
1000 ms in this run. RGB AVC matched the sampled reference exactly.
The other pixel differences include codec, conversion and color handling
effects. This comparison does not isolate their causes.

The 1533 ms request is within 0.333 ms of frame 46. The recorded log's
expected index uses floor without a rounding tolerance. The updated script
allows 0.5 ms at a boundary. Returned PTS and nearest reference remain
available in the log.

This is a decoded-frame boundary test. The attempted full GPU edit probe
exceeded the host's memory commit limit during compilation. The earlier
[high-depth edit test](HIGH_DEPTH_EDIT_PARITY.md) covers a different set of
codecs. The [native scene edit probe](verify-footage-edit-scene.rs) now
exercises split, move, JSON reopen, source-time evaluation and canonical
decoding for these five fixtures. See [the run](extended-edit-scene.log).
All three scene requests resolve to 1500 ms for each fixture. RGB8 AVC,
ProRes and their reopened frames have identical hashes across the three
requests. YCbCr8 AVC changes from PTS 1500 to 1466.667 ms after reopen
in this run. VP9 and AV1 retain PTS 1467 ms across all three requests,
so equality alone does not establish the expected frame identity.

The [composed codec probe](CODEC_EDIT_DELIVERY.md) adds separate GPU and
delivery comparisons against losslessly decoded controls for six codecs and
records rejection of tagged RGB AVC.

This scene probe opens independent providers and compares their hashes in
the log. It does not exercise the GPU compositor or desktop save/open
commands. Effects, masks, retime and final output parity for these fixtures
remain unqualified. The initial legacy-frame harness also assumed
four bytes per pixel and rejected the eight-byte outputs. The canonical
probe preserves the native payload before the comparison converts it.

Compile the Rust probe against the current `ner_decoder` artifact and
GStreamer SDK, then pass the executable, pinned FFmpeg and ffprobe paths
to the Python script. Its sampled RGBA8 comparison is a frame-identity
check. It does not establish full-depth color accuracy.

For the scene run, compile the scene probe with the matching
`octavius_core`, `octavius_playback`, `ner_decoder` and `serde_json`
artifacts. Pass its executable as the fourth script argument. The
[panel build script](run-panel-harness.ps1) shows the native library
search paths used for the core and playback artifacts. The decoder
artifact used here was `libner_decoder-2969d7c420c313d0.rlib`.
