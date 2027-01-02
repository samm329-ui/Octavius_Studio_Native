//! Domain module: preview.rs

use crate::*;

/// Why the program monitor is not showing pixels ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â read by the UI to replace a
/// generic "waiting" banner with the actual reason.
///
/// Added because the failure chain was invisible from the UI: `transport_play`
/// refuses on an empty native timeline, the render worker stays parked, no
/// frame is ever delivered, and the surface reported "Waiting for native
/// previewÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦" forever. From the outside that is indistinguishable from a hang.
/// The user could not tell that play had been rejected, or that a clip's `src`
/// is a `blob:` the resolver cannot open.
///
/// Read-only and cheap: it counts schemes and reads managed state. It never
/// resolves a media source, so it cannot block the IPC thread.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewDiagnosticsView {
    /// Clips in the NATIVE store. The UI's own count is the comparison: if
    /// these diverge, the timeline is not reaching the authoritative store.
    pub native_clip_count: usize,
    /// `select_duration` over the native store ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the exact value
    /// `transport_play` refuses on when it is zero.
    pub native_duration_ms: f64,
    /// Clips whose `src` is a `blob:` URL. Always unresolvable natively, so
    /// each one is a silent-skip source (black video, missing audio).
    pub blob_src_clips: Vec<String>,
    /// Clips whose `src` uses the asset protocol ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the shape native can read.
    pub native_src_clips: usize,
    /// Clips with no `src` at all.
    missing_src_clips: usize,
    /// Whether the native clock believes it is playing.
    pub playing: bool,
    /// Playhead the native clock is at, which is what the renderer asks for.
    playhead_ms: f64,
    /// Whether the render worker is allowed to run at all.
    preview_enabled: bool,
}

#[tauri::command]
pub(crate) fn octavius_preview_diagnostics(state: State<'_, AppState>) -> PreviewDiagnosticsView {
    preview_diagnostics_view(state.inner())
}

/// Body split out from the `#[tauri::command]` wrapper so tests can exercise
/// the real logic. A `State<'_, AppState>` cannot be constructed outside a running
/// Tauri app, so a test that restates this body would keep passing while the
/// command drifts ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the same trap `cached_frame_rgba` was extracted to avoid.
pub(crate) fn preview_diagnostics_view(state: &AppState) -> PreviewDiagnosticsView {
    let (native_clip_count, blob_src_clips, native_src_clips, missing_src_clips) = {
        let s = state.store.lock();
        let mut blob = Vec::new();
        let mut native = 0usize;
        let mut missing = 0usize;
        for (id, clip) in s.project.clips.iter() {
            match clip.details.get("src").and_then(|v| v.as_str()) {
                Some(src) if src.starts_with("blob:") => blob.push(id.clone()),
                Some(_) => native += 1,
                None => missing += 1,
            }
        }
        (s.project.clips.len(), blob, native, missing)
    };
    let transport = state.playback.lock().transport;
    PreviewDiagnosticsView {
        native_clip_count,
        native_duration_ms: content_upper_ms(state),
        blob_src_clips,
        native_src_clips,
        missing_src_clips,
        playing: transport.playing,
        playhead_ms: transport.playhead_ms,
        preview_enabled: state.preview.lock().enabled,
    }
}

// ---------------------------------------------------------------------------
// Native scene evaluation ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â Phase 7.
//
// `octavius_playback::scene::evaluate_scene` returns an `EvaluatedFrame` whose
// fields are NOT serde-serializable (it owns `FrameContext`, a `TextMeasurer`
// trait object, large f32 arrays, ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦). The bridge projects it into a focused,
// JSON-safe view carrying exactly the semantics the UI needs to verify per the
// plan: which clips are active at a time, their transform / opacity / effects /
// transition / typography / media state. Evaluated natively ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â no React change.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedSceneView {
    pub time_ms: f64,
    pub frame_index: u64,
    pub background_color: Option<[u8; 4]>,
    pub clips: Vec<EvaluatedClipView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedClipView {
    pub clip_id: String,
    pub clip_type: String,
    pub visible: bool,
    pub z_index: i32,
    pub transform: EvaluatedTransformView,
    pub compositing: EvaluatedCompositingView,
    pub effects: Vec<EvaluatedEffectView>,
    pub transition: EvaluatedTransitionView,
    pub typography: Option<EvaluatedTypographyView>,
    pub media: Option<MediaRefView>,
    pub track_type: String,
    pub track_order: u32,
    pub is_adjustment: bool,
    pub is_colormatte: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedTransformView {
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotate: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub width: f64,
    pub height: f64,
    pub flip_x: bool,
    pub flip_y: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedCompositingView {
    pub opacity: f64,
    pub blend_mode: String,
    pub blend_mode_param: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedEffectView {
    pub effect_id: String,
    pub kind: String,
    pub order: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedTransitionView {
    pub kind: Option<String>,
    pub pair_clip_id: Option<String>,
    pub progress: f64,
    pub is_incoming: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedTypographyView {
    pub font_family: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaRefView {
    pub src: String,
    pub local_time_ms: f64,
    pub width: f64,
    pub height: f64,
}

pub(crate) fn evaluated_frame_to_view(frame: &EvaluatedFrame) -> EvaluatedSceneView {
    let clips = frame
        .clips
        .iter()
        .map(|clip| {
            let typography = clip.typography.as_ref().map(|t| EvaluatedTypographyView {
                font_family: t.font_family.clone(),
                text: t
                    .words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            });
            let media = clip.media.as_ref().map(|m| MediaRefView {
                src: m.src.clone(),
                local_time_ms: m.local_time_ms,
                width: m.width,
                height: m.height,
            });
            EvaluatedClipView {
                clip_id: clip.clip_id.clone(),
                clip_type: format!("{:?}", clip.clip_type),
                visible: clip.visible,
                z_index: clip.z_index,
                transform: EvaluatedTransformView {
                    x: clip.transform.x,
                    y: clip.transform.y,
                    scale_x: clip.transform.scale_x,
                    scale_y: clip.transform.scale_y,
                    rotate: clip.transform.rotate,
                    anchor_x: clip.transform.anchor_x,
                    anchor_y: clip.transform.anchor_y,
                    width: clip.transform.width,
                    height: clip.transform.height,
                    flip_x: clip.transform.flip_x,
                    flip_y: clip.transform.flip_y,
                },
                compositing: EvaluatedCompositingView {
                    opacity: clip.compositing.opacity,
                    blend_mode: format!("{:?}", clip.compositing.blend_mode),
                    blend_mode_param: clip.compositing.blend_mode_param,
                },
                effects: clip
                    .effects
                    .iter()
                    .map(|e| EvaluatedEffectView {
                        effect_id: e.effect_id.clone(),
                        kind: e.kind.clone(),
                        order: e.order,
                    })
                    .collect(),
                transition: EvaluatedTransitionView {
                    kind: clip.transition_kind.clone(),
                    pair_clip_id: clip.transition_pair_clip_id.clone(),
                    progress: clip.transition_progress,
                    is_incoming: clip.transition_is_incoming,
                },
                typography,
                media,
                track_type: clip.track_type.clone(),
                track_order: clip.track_order,
                is_adjustment: clip.is_adjustment,
                is_colormatte: clip.is_colormatte,
            }
        })
        .collect();
    EvaluatedSceneView {
        time_ms: frame.time_ms,
        frame_index: frame.frame_index,
        background_color: frame.background_color,
        clips,
    }
}

/// Evaluate the scene at `time_ms` against the authoritative project and return
/// a JSON-safe view. The Rust pipeline (`project ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ ProjectState ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢
/// ner-evaluation ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ EvaluatedFrame`) already applies N6 effects and N7
/// transitions, so the view reflects the full chain state at that instant.
#[tauri::command]
pub(crate) fn octavius_evaluate_scene(state: State<'_, AppState>, time_ms: f64) -> EvaluatedSceneView {
    let frame = {
        let s = state.store.lock();
        evaluate_scene(&s.project, time_ms)
    };
    evaluated_frame_to_view(&frame)
}

/// Evaluate at the current store playhead (mirrors the native transport clock).
#[tauri::command]
pub(crate) fn octavius_evaluate_scene_at_playhead(state: State<'_, AppState>) -> EvaluatedSceneView {
    let frame = {
        let s = state.store.lock();
        evaluate_scene(&s.project, s.project.ui.playhead_time)
    };
    evaluated_frame_to_view(&frame)
}

// ---------------------------------------------------------------------------
// Native rendering ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â Phase 8.
//
// `octavius_playback::scene::render_monitor` evaluates + rasterizes the program
// frame through `ner-renderer` (CPU fallback + native GPU path), returning a
// raw `RenderedFrame { width, height, rgba: Vec<u8> }`. The bridge PNG-encodes
// it and ships it as base64 so the UI can display it directly as
// `data:image/png;base64,ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦`. No React change ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â this is the native renderer
// executing existing semantics underneath the editor.
// ---------------------------------------------------------------------------

/// Rejection message for an on-demand render that a newer preview request
/// (play / pause / seek / edit / snapshot rebuild) superseded mid-flight.
/// The UI scrubber matches this string and treats it as benign: no pixels are
/// published and no error is surfaced, because a newer frame is on its way.
pub const RENDER_SUPERSEDED_MESSAGE: &str = "preview render superseded by newer request";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderedFrameView {
    #[serde(default)]
    pub native_presented: bool,
    pub width: u32,
    pub height: u32,
    pub png_base64: String,
    /// See `PreviewFrame::skipped_sources` — the same fact for the scrub/seek
    /// path, which is the one that paints while paused (i.e. exactly when the
    /// user is inspecting a still frame and deciding whether it looks right).
    #[serde(default)]
    pub skipped_sources: Vec<String>,
    /// Project snapshot revision this frame was rendered from. Proves which
    /// slider value a delivered frame represents: the scrub path logs
    /// `done ... rev=<n> PUBLISHED` and the overlay reports the decoded rev,
    /// closing the "renderer worked but did it display" gap. Defaults to 0
    /// for payloads from an older shell.
    #[serde(default)]
    pub revision: u64,
}

/// One delivered preview frame, cloned out of the tap for analysis.
///
/// This is a *read*, not a render: the pixels are the newest frame the
/// delivery worker handed to the sink, with the same identity the monitor
/// presents. Consumers record `sequence` alongside their analysis so
/// "scopes frame N == monitor frame N" is checkable. `None` (as `Err` with
/// a `NO_DELIVERED_FRAME` message) means preview never delivered ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never a
/// fabricated frame. Pixels are base64 RGBA8, always tightly packed
/// (`stride == width * 4`); the tap compacts padded rows at copy time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewReadbackView {
    pub frame_index: u64,
    pub sequence: u64,
    pub timestamp_us: i64,
    pub generation: u64,
    pub revision: u64,
    pub context_id: u64,
    pub context_kind: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pixel_format: String,
    pub rgba_base64: String,
}

/// Encode raw RGBA8 pixels as a PNG (used for IPC transport).
///
/// Uses [`png::Compression::Fast`] (Level 1) on purpose: the preview is a
/// downscaled program monitor where lossless PNG's compression-quality premium
/// is invisible to the eye, but the encode cost is paid on every cache miss.
/// Level 1 is roughly 3-5ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â faster than Level 6 on 640ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â360 RGBA ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â measurable
/// in the report's "preview lagging" measurement window ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â at the cost of a
/// modestly larger payload (~10-20 %).
/// Typed failure for the PNG encode boundary. Wraps the downstream `png`
/// crate error but NEVER lets an empty/short buffer reach it: every caller
/// of [`encode_rgba_to_png`] passes tightly packed RGBA8, so a mismatch is
/// a caller bug and is named as one.
#[derive(Debug)]
pub(crate) enum EncodePngError {
    /// `rgba.len() != width * height * 4`. The buffer does not contain a
    /// frame; do not "fix" it by zero-padding.
    BufferSize { expected: usize, actual: usize },
    /// Wrapped error from the downstream encoder.
    Encoder(png::EncodingError),
}

impl std::fmt::Display for EncodePngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BufferSize { expected, actual } => write!(
                f,
                "RGBA buffer size mismatch: expected {expected} bytes (width * height * 4), got {actual}"
            ),
            Self::Encoder(e) => write!(f, "png encoder failed: {e}"),
        }
    }
}

impl std::error::Error for EncodePngError {}

impl From<png::EncodingError> for EncodePngError {
    fn from(e: png::EncodingError) -> Self {
        Self::Encoder(e)
    }
}

pub(crate) fn encode_rgba_to_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, EncodePngError> {
    encode_rgba_to_png_with_options(rgba, w, h, PREVIEW_PNG_OPTIONS).map(|(buf, _)| buf)
}

/// PNG encoding strategy for the preview path. The contract is decoded-pixel
/// identity (lossless RGBA8 the WebView displays), NOT byte identity: no
/// cache key, test, or wire field depends on exact PNG bytes (the snapshot
/// test compares two renders under the same settings; all other consumers
/// decode first). Strategies are benchmarked, never guessed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PngEncodeOptions {
    pub compression: png::Compression,
    pub filter: png::FilterType,
    pub adaptive: png::AdaptiveFilterType,}

/// Status quo, pinned in one place: Level 1 + Up. Level 1 because the preview
/// is a downscaled program monitor where lossless PNG's compression-quality
/// premium is invisible to the eye, but the encode cost is paid on every
/// cache miss; Up (rather than the crate-default Sub) because it benchmarked
/// faster *and* smaller on real 640ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â360 preview frames
/// (`benchmark_png_strategies_at_production_size`: ~28ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã…â€œ29 ms vs ~32 ms,
/// ~43 KB vs ~66 KB) at identical decoded pixels. Both filters are O(n)
/// per-row prediction, so the worst case for other content is bounded near
/// Sub rather than open-ended.
pub(crate) const PREVIEW_PNG_OPTIONS: PngEncodeOptions = PngEncodeOptions {
    compression: png::Compression::Fast,
    filter: png::FilterType::Up,
    adaptive: png::AdaptiveFilterType::NonAdaptive,
};

/// Sub-stage costs of one Fast PNG encode, in microseconds. Measurement only:
/// the byte path is identical to `encode_rgba_to_png` (the writer shim
/// forwards every byte unchanged); the timers only observe it.
///
/// Fields are read by the timing harness (`#[cfg(test)]`); the `allow` keeps
/// production builds quiet about the measurement-only readers.
// NOTE: `encode_rgba_to_png_timed` constructs this in production, so the
// readers below are test-only by design ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â not accidental dead code.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct PngEncodeTimings {
    setup_us: u64,
    header_us: u64,
    image_data_us: u64,
    writer_writes: u64,
    writer_bytes: u64,
    output_len: u64,
}

#[cfg_attr(not(test), allow(dead_code))]
impl PngEncodeTimings {
    pub(crate) fn setup_us(&self) -> u64 {
        self.setup_us
    }
    pub(crate) fn header_us(&self) -> u64 {
        self.header_us
    }
    pub(crate) fn image_data_us(&self) -> u64 {
        self.image_data_us
    }
    pub(crate) fn writer_writes(&self) -> u64 {
        self.writer_writes
    }
    pub(crate) fn writer_bytes(&self) -> u64 {
        self.writer_bytes
    }
    pub(crate) fn output_len(&self) -> u64 {
        self.output_len
    }
}

/// `Write` shim that forwards every byte to the backing `Vec` unchanged while
/// counting `write()` calls and bytes. Lets the harness separate chunk
/// framing (a handful of small writes: signature, IHDR, IDAT header/CRC)
/// from the compressed payload without changing a single output byte.
struct CountingWriter<'a> {
    inner: &'a mut Vec<u8>,
    writes: u64,
    bytes: u64,
}

impl std::io::Write for CountingWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.writes += 1;
        self.bytes += buf.len() as u64;
        // Fallible growth: a plain `write` grows the output Vec through
        // infallible allocation, which aborts the process under commit
        // exhaustion instead of surfacing as an encode error the caller
        // already handles. Reserve first; on failure report OutOfMemory.
        self.inner
            .try_reserve(buf.len())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::OutOfMemory, "png output reserve failed"))?;
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
pub(crate) fn encode_rgba_to_png_timed(
    rgba: &[u8],
    w: u32,
    h: u32,
) -> anyhow::Result<(Vec<u8>, PngEncodeTimings)> {
    encode_rgba_to_png_with_options(rgba, w, h, PREVIEW_PNG_OPTIONS)
        .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Parameterized PNG encode; `encode_rgba_to_png_timed` pins the production
/// strategy. `filter`/`adaptive` are set explicitly (the pinned values match
/// the `png` crate defaults, so status-quo bytes are unchanged).
pub(crate) fn encode_rgba_to_png_with_options(
    rgba: &[u8],
    w: u32,
    h: u32,
    options: PngEncodeOptions,
) -> Result<(Vec<u8>, PngEncodeTimings), EncodePngError> {
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(EncodePngError::BufferSize { expected: usize::MAX, actual: rgba.len() })?;
    if rgba.len() != expected {
        return Err(EncodePngError::BufferSize { expected, actual: rgba.len() });
    }
    let mut buf: Vec<u8> = Vec::new();
    let timings = {
        let setup_t0 = std::time::Instant::now();
        let mut shim = CountingWriter {
            inner: &mut buf,
            writes: 0,
            bytes: 0,
        };
        let mut enc = png::Encoder::new(&mut shim, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(options.compression);
        enc.set_filter(options.filter);
        enc.set_adaptive_filter(options.adaptive);
        let setup_us = setup_t0.elapsed().as_micros() as u64;
        let header_t0 = std::time::Instant::now();
        let mut writer = enc.write_header()?;
        let header_us = header_t0.elapsed().as_micros() as u64;
        let image_data_t0 = std::time::Instant::now();
        writer.write_image_data(rgba)?;
        let image_data_us = image_data_t0.elapsed().as_micros() as u64;
        // `writer` borrows `shim` borrows `buf`: drop both to read back the
        // counters and release the finished buffer.
        drop(writer);
        let timings = PngEncodeTimings {
            setup_us,
            header_us,
            image_data_us,
            writer_writes: shim.writes,
            writer_bytes: shim.bytes,
            output_len: shim.inner.len() as u64,
        };
        drop(shim);
        timings
    };
    Ok((buf, timings))
}

/// Render the program-monitor frame at `time_ms` to a PNG (base64) for the UI.
/// Width/height of 0 default to the sequence canvas. The native renderer (CPU +
/// GPU) executes the full evaluated scene ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â effects, transitions, text,
/// transforms, opacity ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â so this proves the renderer runs existing semantics.
///
/// ASYNC BY NECESSITY (Phase A): the render body opens media providers
/// (spawns ffmpeg) and rasterizes, so it must never execute on the Tauri IPC
/// thread ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â that synchronous wait is what froze the whole window into "Not
/// Responding" the moment native preview was enabled. The body runs on the
/// blocking pool via `spawn_blocking`; the IPC thread only awaits the handle.
/// `AppHandle` (not `State`) is taken so the blocking closure owns a
/// `'static` handle into managed state.
///
/// `octavius_preview_config` deliberately stays synchronous: it only writes
/// `PreviewConfig` + notifies the waker (no I/O), so wrapping it would add
/// scheduling latency for no reason.
/// Cancel only the matching private export inspection request.
#[tauri::command]
pub(crate) fn octavius_cancel_export_preview(state: State<'_, AppState>, req_id: u64) {
    let mut request = state.export_preview_request.lock();
    if req_id >= request.0 {
        if let Some(cancel) = request.1.take() {
            cancel.store(true, std::sync::atomic::Ordering::Release);
        }
        *request = (req_id, None);
    }
}

#[tauri::command]
pub(crate) async fn octavius_render_frame(
    app: tauri::AppHandle,
    time_ms: f64,
    width: u32,
    height: u32,
    req_id: Option<u64>,
    reason: Option<String>,
    // v13 Phase 2 explicit still quality: `"inspect"` selects the full-canvas
    // InspectRaster policy; absent/any other value keeps Delivered. This is
    // deliberately NOT overloaded onto `reason` (drag/seek/manual, etc.).
    still_quality: Option<String>,
    frontend_timing: Option<crate::preview_production_diag::FrontendTiming>,
) -> Result<RenderedFrameView, String> {
    use crate::state::render_scheduler::{RenderPriority, RenderTargetKey};

    let diagnostic_started = crate::preview_production_diag::now_us();
    crate::preview_production_diag::event("ipc_enter", || serde_json::json!({
        "request_id":req_id, "timeline_ms":time_ms, "reason":reason,
        "frontend_request_epoch_ms":frontend_timing.as_ref().map(|t| t.request_epoch_ms),
        "frontend_ipc_epoch_ms":frontend_timing.as_ref().map(|t| t.ipc_epoch_ms),
        "native_wall_ms":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()
    }));
    let state = app.state::<AppState>();
    // Interactive editor overlays need WebView-visible pixels while the native
    // child is hidden. Render privately so this request cannot supersede a
    // program seek or advance the playback generation. Share the bounded
    // inspection gate with export previews to avoid competing readbacks.
    if reason.as_deref() == Some("editor-overlay-preview") {
        let project_epoch = state.store.lock().epoch();
        let epoch = crate::state::StillEpoch {
            private_project_epoch: Some(project_epoch),
            generation: state.preview_generation.load(std::sync::atomic::Ordering::Acquire),
            revision: state.preview_snapshot.revision(),
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let app_for_still = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let state = app_for_still.state::<AppState>();
            let _work = state.export_preview_work_gate.try_lock()
                .ok_or_else(|| RENDER_SUPERSEDED_MESSAGE.to_string())?;
            state.render_frame_with_cancel(
                Some(&app_for_still), time_ms, width, height, req_id,
                reason.as_deref(), still_quality.as_deref(), None, Some(epoch),
            )
        }).await.map_err(|error| error.to_string())?;
    }
    if reason.as_deref() == Some("export-workspace-preview") {
        // Export inspection owns a private still. It must not advance the
        // program generation, cancel a program seek or publish to its stream.
        let req_id = req_id.ok_or_else(|| "Export preview requires a request id.".to_string())?;
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let mut request = state.export_preview_request.lock();
            if req_id <= request.0 {
                return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
            }
            if let Some(previous) = request.1.take() {
                previous.store(true, std::sync::atomic::Ordering::Release);
            }
            *request = (req_id, Some(cancel.clone()));
        }
        let project_epoch = state.store.lock().epoch();
        let epoch = crate::state::StillEpoch {
            private_project_epoch: Some(project_epoch),
            generation: state.preview_generation.load(std::sync::atomic::Ordering::Acquire),
            revision: state.preview_snapshot.revision(),
            cancel,
        };
        let app_for_still = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let state = app_for_still.state::<AppState>();
            let result = if let Some(_work) = state.export_preview_work_gate.try_lock() {
                state.render_frame_with_cancel(
                Some(&app_for_still), time_ms, width, height, Some(req_id),
                reason.as_deref(), still_quality.as_deref(), None, Some(epoch),
                )
            } else {
                Err(RENDER_SUPERSEDED_MESSAGE.to_string())
            };
            let mut request = state.export_preview_request.lock();
            if request.0 == req_id { request.1 = None; }
            result
        }).await.map_err(|error| error.to_string())?;
    }
    let priority = RenderPriority::from_reason(reason.as_deref());
    // T1: allocate the generation BEFORE submitting. The worker consumes this
    // epoch and never bumps the generation, so the job cannot cancel itself.
    let epoch = state.begin_still_request(time_ms, reason.as_deref() == Some("transport"))?;
    let generation = epoch.generation;
    let revision = epoch.revision;
    crate::preview_production_diag::event("request_admitted", || serde_json::json!({
        "request_id":req_id,"generation":generation,"revision":revision,"timeline_ms":time_ms
    }));
    let target = RenderTargetKey {
        priority,
        width,
        height,
        still_quality: still_quality.clone(),
    };
    let app_clone = app.clone();
    let rx = state.render_scheduler.submit(
        priority,
        generation,
        revision,
        time_ms,
        target,
        RENDER_SUPERSEDED_MESSAGE,
        Box::new(move |ctx| {
            let state = app_clone.state::<AppState>();
            state.render_frame_with_cancel(
                Some(&app_clone),
                time_ms,
                width,
                height,
                req_id,
                reason.as_deref(),
                still_quality.as_deref(),
                Some(&ctx.cancel),
                Some(epoch),
            )
        }),
    );
    // WP4.2: IPC-level deadline. The render itself is bounded by
    // STILL_RENDER_BUDGET inside render_frame_with_cancel; this outer bound
    // covers queue wait + snapshot joins so a frontend request can never
    // pend indefinitely. On expiry the job is cancelled cooperatively and
    // the caller receives a defined terminal error.
    const RENDER_IPC_BUDGET: std::time::Duration = std::time::Duration::from_secs(45);
    let outcome = match tokio::time::timeout(RENDER_IPC_BUDGET, rx).await {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(_)) => Err(RENDER_SUPERSEDED_MESSAGE.to_string()),
        Err(_) => {
            state
                .render_scheduler
                .cancel_generation(generation, revision, RENDER_SUPERSEDED_MESSAGE);
            Err(format!(
                "RENDER_TIMEOUT: render exceeded {}s budget and was cancelled",
                RENDER_IPC_BUDGET.as_secs()
            ))
        }
    };
    if outcome.is_ok() {
        state.render_scheduler.record_frame_publish();
    }
    crate::preview_production_diag::event("ipc_complete", || serde_json::json!({
        "request_id":req_id,"generation":generation,"revision":revision,
        "elapsed_us":crate::preview_production_diag::now_us().saturating_sub(diagnostic_started),
        "outcome":outcome.as_ref().err().map(String::as_str).unwrap_or("accepted")
    }));
    outcome
}

/// Clone the newest DELIVERED preview frame out of the tap for analysis.
///
/// Lock-only and synchronous by construction: no render, no worker wait, no
/// IPC-thread blocking beyond one mutex hold + one memcpy. Scopes, AI
/// vision, genie, rotoscope and the eyedropper read this instead of
/// re-rendering or scraping the DOM, so every consumer analyses the exact
/// frame the monitor presents. `NO_DELIVERED_FRAME` when preview never
/// delivered ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the caller falls back to its legacy path loudly, never to
/// invented pixels.
/// Clone the tap into its wire view (testable half of
/// `octavius_preview_readback` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§10.1: Tauri `State` is untestable, so the
/// command is a one-line delegate).
pub(crate) fn preview_readback_view(state: &AppState) -> Result<PreviewReadbackView, String> {
    let tapped = {
        let _presentation = state.native_presentation_gate.lock();
        state.preview_tap.snapshot()
    }.ok_or_else(|| "NO_DELIVERED_FRAME: preview has not delivered a frame yet".to_string())?;
    if tapped.context_id != state.native_program_context_id
        || !matches!(crate::preview_identity::PreviewContextKind::from_u32(tapped.context_kind),
            Some(crate::preview_identity::PreviewContextKind::Live | crate::preview_identity::PreviewContextKind::PausedStill))
        || !state.render_output_is_current(tapped.generation, tapped.revision)
    {
        return Err("STALE_PREVIEW_FRAME: no current program frame.".into());
    }
    let pixels = tapped.pixels(state.shared_gpu_device.get())?;
    state.preview_tap.sync_accounting();
    if !state.render_output_is_current(tapped.generation, tapped.revision)
        || tapped.context_id != state.native_program_context_id
    {
        return Err("STALE_PREVIEW_FRAME: program changed during readback.".into());
    }
    Ok(PreviewReadbackView {
        frame_index: tapped.frame_index,
        sequence: tapped.sequence,
        timestamp_us: tapped.timestamp_us,
        generation: tapped.generation,
        revision: tapped.revision,
        context_id: tapped.context_id,
        context_kind: tapped.context_kind,
        width: tapped.width,
        height: tapped.height,
        stride: tapped.stride,
        pixel_format: "rgba8".to_string(),
        rgba_base64: base64::engine::general_purpose::STANDARD.encode(pixels),
    })
}

#[tauri::command]
pub(crate) async fn octavius_preview_readback<R: tauri::Runtime>(app: tauri::AppHandle<R>, expected_sequence: Option<u64>) -> Result<PreviewReadbackView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _analysis = state.preview_analysis_gate.try_lock()
            .ok_or_else(|| "PREVIEW_ANALYSIS_BUSY".to_string())?;
        let view = preview_readback_view(&state)?;
        if let Some(expected) = expected_sequence {
            if view.sequence != expected || !state.preview_tap.snapshot().is_some_and(|f| f.sequence == expected) {
                return Err("STALE_PREVIEW_FRAME: requested sequence is no longer current.".into());
            }
        }
        Ok(view)
    }).await.map_err(|error| error.to_string())?
}

/// Configure the native render-preview loop (Phase 9). When `enabled`, the
/// render loop streams frames at `width`ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â`height` while the transport is
/// playing. Scrub/seek frames are requested on demand via `octavius_render_frame`.
///
/// `width`/`height` of `0` mean "follow the sequence canvas" ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the same
/// convention `octavius_render_frame` uses ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â scaled to the streaming budget so
/// the preview keeps the project's framing without paying full-resolution cost.
/// Any other size is clamped into
/// `[PreviewConfig::MIN_DIMENSION, PreviewConfig::MAX_DIMENSION]`.
///
/// This is the *only* way `enabled` becomes true: the toggle is a real user
/// action, never a compiled-in default.
#[derive(serde::Serialize)]
pub(crate) struct PreviewConfigResponse {
    #[serde(flatten)]
    config: PreviewConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    production_diagnostics: Option<bool>,
}

#[tauri::command]
pub(crate) fn octavius_preview_config(
    state: State<'_, AppState>,
    enabled: bool,
    width: u32,
    height: u32,
    rendering_profile: Option<String>,
) -> Result<PreviewConfigResponse, String> {
    // Tauri sends command arguments in camelCase, but the wire value is the
    // canonical snake_case profile spelling. An unknown spelling is rejected:
    // guessing RGBA8 here would silently ignore the application's quality
    // selection, while guessing FP16 would change precision behind the user's
    // back. Legacy callers that omit the field keep the default fast profile.
    let profile = match rendering_profile {
        Some(raw) => ner_protocol::rendering_profile::RenderingProfile::parse(&raw)
            .ok_or_else(|| format!("unknown rendering profile '{raw}'"))?,
        None => ner_protocol::rendering_profile::RenderingProfile::Rgba8Fast,
    };
    Ok(PreviewConfigResponse {
        config: state.preview_configure_with_profile(enabled, width, height, profile),
        production_diagnostics: crate::preview_production_diag::enabled().then_some(true),
    })
}

/// Read the current preview configuration.
#[tauri::command]
pub(crate) fn octavius_preview_get_config(state: State<'_, AppState>) -> PreviewConfig {
    *state.preview.lock()
}

// ---------------------------------------------------------------------------
// Preview performance diagnostics
//
// A MEASURED baseline, not a second guess. The schema lives in
// `ner-protocol::perf` — the crate every engine crate depends on — so the
// desktop shell and the export engine fill ONE definition and the report
// reads the same either way.
//
// The per-frame ring is OPT-IN: it is off until the UI opens the diagnostics
// panel (which calls the reset command) or the process is started with
// `OCTAVIUS_PREVIEW_PERF=1`. When it is off the render thread reads ONE
// relaxed atomic and returns; the resource counters are always on.
// ---------------------------------------------------------------------------

/// A session label that distinguishes two runs of the app on one machine.
pub(crate) fn perf_session_id() -> String {
    format!("native-preview-{}", std::process::id())
}

/// The measured performance report: per-stage percentiles, the deadline-miss
/// rate, the dominant stage, the resource-lifecycle counters, and the
/// retained per-frame samples.
#[tauri::command]
pub(crate) async fn octavius_preview_perf_snapshot(
    state: State<'_, AppState>,
    include_project_memory: Option<bool>,
) -> Result<serde_json::Value, String> {
    let report = preview_perf::snapshot(&perf_session_id(), preview_perf::DEFAULT_BUDGET_US);
    let mut value = serde_json::to_value(report)
        .map_err(|e| format!("cannot serialise the performance report: {e}"))?;
    // Phase 0: expose the bounded frame-latency accumulator without changing
    // any existing field of the report.
    if let serde_json::Value::Object(ref mut fields) = value {
        if include_project_memory == Some(true) {
            let owners = state.preview_snapshot.project_owners();
            let report = tauri::async_runtime::spawn_blocking(move || {
                owners.into_iter().map(|(owner, project)| serde_json::json!({
                    "owner": owner,
                    "known_payload_bytes": crate::preview_pipeline::snapshot_memory::known_payload_bytes(&project),
                })).collect::<Vec<_>>()
            }).await.map_err(|error| error.to_string())?;
            fields.insert("project_memory_estimates".to_string(), serde_json::json!(report));
        }
        fields.insert("snapshot_diagnostics".to_string(), serde_json::json!({
            "live_published": state.preview_snapshot.live_published_count(),
            "build_attempts": state.perf.counter("snapshot.build-attempt"),
            "phase_us": state.perf.percentile_samples().into_iter()
                .filter(|(key, _)| key.starts_with("snapshot.lock-") || key.starts_with("render-loop.project-clone.") || key.starts_with("edit.store-") || key.starts_with("edit.batch-store-"))
                .collect::<std::collections::HashMap<_, _>>(),
        }));
        fields.insert(
            "frame_latency_stats".to_string(),
            serde_json::to_value(state.perf.frame_latency.stats())
                .map_err(|e| format!("cannot serialise frame latency stats: {e}"))?,
        );
    }
    Ok(value)
}

/// Write the performance report as JSON and return the path it was written
/// to. One file per test run is what makes two runs comparable.
#[tauri::command]
pub(crate) async fn octavius_preview_perf_export(
    app: tauri::AppHandle,
    file_name: Option<String>,
) -> Result<serde_json::Value, String> {
    use tauri::Manager as _;
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("perf-reports");
    let path = preview_perf::export_report(
        &perf_session_id(),
        preview_perf::DEFAULT_BUDGET_US,
        &dir,
        file_name.as_deref(),
    )?;
    serde_json::to_value(serde_json::json!({ "path": path.to_string_lossy() }))
        .map_err(|e| format!("cannot serialise the export result: {e}"))
}

/// Clear the retained frame samples and TURN THE COLLECTION ON.
///
/// The collection is opt-IN by this call: the diagnostics panel calls it when
/// it opens, so opening the panel is what starts a measurement, and the
/// "reset" button is what starts the NEXT one. The resource counters are NOT
/// reset — a "reset the samples" and a "reset the counters" are different
/// operations, and conflating them would make a before/after comparison
/// meaningless.
#[tauri::command]
pub(crate) async fn octavius_preview_perf_reset() -> Result<serde_json::Value, String> {
    preview_perf::reset_samples(Some(true));
    Ok(serde_json::json!({
        "ok": true,
        "enabled": preview_perf::perf().is_enabled(),
    }))
}

/// Clone the RGBA pixels for a **cached** frame.
///
/// Cache hits publish raw pixels so the live sink never needs a PNG. The PNG
/// fallback encodes once per key downstream (`encode_png_for_cache`).
pub(crate) fn cached_frame_rgba(cache: &parking_lot::Mutex<FrameCache>, key: FrameKey) -> Option<RgbaFrame> {
    let guard = cache.lock();
    let frame = guard.get(key)?;
    // Fallible clone (same defect class as the cache-insert copy in
    // preview_loop/render.rs): an infallible `.cloned()` of a 1280x720 frame
    // aborted playback under memory pressure ("memory allocation of
    // 3686400 bytes failed", panic=abort). On failure record pressure and
    // report a miss; the render loop holds the last frame for this tick.
    let mut rgba = Vec::new();
    match rgba.try_reserve_exact(frame.rgba.len()) {
        Ok(()) => {
            rgba.extend_from_slice(&frame.rgba);
            Some(RgbaFrame::new(frame.width, frame.height, rgba))
        }
        Err(_) => {
            ner_protocol::resource_pressure::record_allocation_pressure(
                ner_protocol::resource_pressure::AllocationPressure {
                    tag: "preview_cache_read",
                    requested_bytes: frame.rgba.len(),
                },
            );
            tracing::error!(
                target: "native_preview",
                subsystem = "preview_cache_read",
                requested_bytes = frame.rgba.len(),
                width = frame.width,
                height = frame.height,
                "memory allocation failed; cache read dropped"
            );
            None
        }
    }
}

/// Native render-preview loop (Phase 9) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the boundary where the desktop stops
/// being "just a React app in Tauri" and gains a real native editing/rendering
/// backend. A best-effort ~30fps thread reads the mirrored store playhead while
/// the transport is playing, renders the program-monitor frame through the
/// native pipeline (`render_monitor`: evaluate ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ rasterize, CPU + native GPU),
/// and emits `octavius://preview-frame` with the PNG + transport. Scrub/seek
/// frames are requested on demand by the UI via `octavius_render_frame`; this
/// loop only streams while `preview.enabled` AND `playing`, so it is idle
/// otherwise and never blocks the lightweight transport clock.
/// Newest-frame-wins deadline for one render-loop iteration.
///
/// Returns `true` when the frame the loop just produced is still the frame the
/// playhead points at. A slow iteration (clone / snapshot / render slower than
/// the frame budget) must NOT emit its stale result late ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â that is the
/// frame ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ huge-gap ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ frame pattern. The caller keeps the cache insert (loop
/// replay / scrub still benefits) but skips encode + emit, and the next
/// iteration picks up the newest playhead instead.
#[allow(dead_code)] // exercised by `preview_frame_is_fresh_tracks_the_live_playhead` below
pub(crate) fn preview_frame_is_fresh(state: &AppState, cfg: PreviewConfig, key: FrameKey) -> bool {
    current_preview_key(state, cfg) == key
}

/// Structured diagnostic snapshot of the whole preview execution chain.
///
/// This is a SEPARATE command only because `octavius_perf_snapshot` is typed
/// `HashMap<String, u64>` and structurally cannot carry a state name, an error
/// string, or the bounded event history without changing a published
/// contract. It shares the same registry, so the two are always consistent.
#[tauri::command]
pub(crate) fn octavius_preview_diag() -> serde_json::Value {
    preview_diag::diag().structured()
}

/// Fold the streaming decoders' stall counters into the snapshot map.
///
/// WHY THIS IS NEEDED. `render.scene.decode` is a single duration, and the
/// three ways it can be slow have opposite fixes:
///
///   - the ffmpeg child is respawned per frame ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ fix the stream's coverage;
///   - the reader is starved (buffer empty) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ fix prefetch depth;
///   - the provider fell back to one-shot decode ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ the stream is failing.
///
/// A duration cannot separate them, which is why a "decode = 300ms" reading
/// previously led nowhere. `decode.stream.respawns` being ~equal to
/// `decode.stream.calls` is the unambiguous per-frame-spawn signature.
///
/// Counters come from the CURRENT snapshot's providers, so they describe the
/// project on screen rather than a union of every clip the session has opened.
/// While decode diagnosis is off every summary is empty and only
/// `decode.stream.diagnosis` reads 0.
pub(crate) fn decode_stall_totals(state: &AppState) -> std::collections::HashMap<String, u64> {
    let mut out = std::collections::HashMap::new();
    out.insert(
        "decode.stream.diagnosis".to_string(),
        u64::from(ner_decoder::streaming_diagnosis_enabled()),
    );
    let Some(snapshot) = state.preview_snapshot.current() else {
        return out;
    };
    let mut total = ner_decoder::DecodeStallSummary::default();
    let mut providers_reporting = 0u64;
    for provider in snapshot.providers.values() {
        let Some(summary) = provider.stall_summary() else {
            continue;
        };
        providers_reporting += 1;
        total.calls += summary.calls;
        total.cache_hits += summary.cache_hits;
        total.covered += summary.covered;
        total.respawns += summary.respawns;
        total.timeouts += summary.timeouts;
        total.fallbacks += summary.fallbacks;
        total.kill_us += summary.kill_us;
        total.spawn_us += summary.spawn_us;
        total.wait_us += summary.wait_us;
        total.max_total_us = total.max_total_us.max(summary.max_total_us);
    }
    out.insert("decode.stream.providers".to_string(), providers_reporting);
    for (key, value) in [
        ("calls", total.calls),
        ("cache_hits", total.cache_hits),
        ("covered", total.covered),
        ("respawns", total.respawns),
        ("timeouts", total.timeouts),
        ("fallbacks", total.fallbacks),
        ("kill_us", total.kill_us),
        ("spawn_us", total.spawn_us),
        ("wait_us", total.wait_us),
        ("max_total_us", total.max_total_us),
    ] {
        out.insert(format!("decode.stream.{key}"), value);
    }
    out
}

/// Arm or disarm streaming-decode diagnosis (measurement only).
///
/// Off by default, because a diagnosis-enabled `get_frame` pushes a record and
/// takes two extra locks per call. The cost is bounded and the flag is global,
/// so it is a reproduction tool, not a runtime mode: arm it, play, read
/// `octavius_perf_snapshot` once, disarm it.
///
/// Disarming does NOT clear the cumulative totals ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a disarm is not a "forget
/// everything" signal, and losing the evidence on the way out of a
/// reproduction run would defeat the point. Process restart clears them.
#[tauri::command]
pub(crate) fn octavius_preview_decode_diagnosis(enabled: bool) {
    ner_decoder::set_stream_diagnosis(enabled);
    tracing::info!(
        target: "native_preview",
        enabled,
        "preview.decode_diagnosis",
    );
}

/// Read the frame the playhead points at RIGHT NOW without cloning the
/// project: one cheap lock hold for (playhead, fps). The render loop clones
/// the project once per frame and then does expensive work; this is the
/// freshness probe that lets it abandon that work when the playhead has
/// already moved on (newest-frame-wins).
#[allow(dead_code)] // exercised by `preview_frame_is_fresh_tracks_the_live_playhead` below
pub(crate) fn current_preview_key(state: &AppState, cfg: PreviewConfig) -> FrameKey {
    // Locks taken sequentially (never nested): the worker never holds both,
    // so no new lock ordering is introduced here.
    let (playhead, fps, canvas) = {
        let s = state.store.lock();
        (
            s.project.ui.playhead_time,
            select_fps(&s.project),
            select_canvas(&s.project),
        )
    };
    // Same derivation as the render worker's insert key: the atomic carries
    // the scale the worker is actually rasterizing at (display need plus
    // governor), which the PNG fallback sink reads too - three readers, one
    // value, so they can never disagree once the governor moves.
    let scale_milli = state.preview_raster_scale_milli.load(Ordering::Relaxed);
    let (raster_w, raster_h) =
        octavius_playback::scene::raster_size(canvas.0, canvas.1, f64::from(scale_milli) / 1000.0);
    // Exact rational quantisation: the raster cache key must agree with the
    // preview frame identity at 23.976/29.97 boundaries, not with an f64 round.
    let rate = octavius_core::time::FrameRate::from_f64(fps);
    FrameKey::new(
        rate.frame_at_ms(playhead) as i64,
        cfg.width,
        cfg.height,
    )
    .with_raster(raster_w, raster_h)
}

/// Encode once per cache key and serve stored bytes afterwards. Pure with
/// respect to IPC: no emit, so unit tests can pin the encode-once contract.
#[allow(dead_code)]
pub(crate) fn encode_png_for_cache(
    cache: &Mutex<FrameCache>,
    key: FrameKey,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> anyhow::Result<Vec<u8>> {
    if let Some(hit) = cache.lock().get_encoded(key) {
        return Ok(hit.to_vec());
    }
    let bytes = encode_rgba_to_png(rgba, width, height)?;
    cache.lock().set_encoded(key, bytes.clone());
    Ok(bytes)
}

