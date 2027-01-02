//! Opt-in live audio source reader. The offline decoder is intentionally independent.
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, ensure, Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app::AppSink;

mod aac_timeline;
mod diagnostics;
mod matroska_delay;
pub use diagnostics::{
    enabled as live_audio_diagnostics_enabled, with_context as with_live_audio_trace_context,
};

/// Interleaved source-rate PCM. start_ms identifies the first returned sample.
pub struct LiveAudioPcm {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    pub start_ms: f64,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct ReaderStageTimes {
    pub discovery_ms: f64,
    pub init_ms: f64,
    pub build_ms: f64,
    pub preroll_ms: f64,
    pub seek_request_ms: f64,
    pub drain_ms: f64,
    pub teardown_ms: f64,
}

#[derive(Debug, thiserror::Error)]
#[error("source has no audio stream")]
pub struct NoAudioStream;

// The Media Foundation plugin can initialize graphics drivers while opening
// AAC. Under 64 and 96 MiB Windows job limits this path has terminated the process.
// Defer the experimental reader under very small explicit job limits. This
// admission check cannot protect against other native allocations or races.
const MIN_LIVE_READER_JOB_BYTES: usize = 160 * 1024 * 1024;

fn matroska_sample_time_ns(origin_ns: u64, frames: u64, rate: u32) -> u64 {
    origin_ns.saturating_add((u128::from(frames) * 1_000_000_000 / u128::from(rate)) as u64)
}

fn matroska_timestamp_matches(time_ns: u64, expected_ns: u64, rate: u32) -> bool {
    time_ns.abs_diff(expected_ns) <= 1_000_000 + 1_000_000_000 / u64::from(rate)
}

#[cfg(windows)]
fn live_reader_job_limit() -> Option<usize> {
    #[repr(C)]
    struct BasicLimits {
        process_time: i64,
        job_time: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
    }
    #[repr(C)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io: [u64; 6],
        process_memory: usize,
        job_memory: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn QueryInformationJobObject(
            job: *mut std::ffi::c_void,
            class: i32,
            info: *mut std::ffi::c_void,
            length: u32,
            returned: *mut u32,
        ) -> i32;
    }
    // A null job queries the job associated with the calling process.
    let mut limits: ExtendedLimits = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        QueryInformationJobObject(
            std::ptr::null_mut(),
            9,
            (&mut limits as *mut ExtendedLimits).cast(),
            std::mem::size_of::<ExtendedLimits>() as u32,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    let process = (limits.basic.flags & 0x100 != 0).then_some(limits.process_memory);
    let job = (limits.basic.flags & 0x200 != 0).then_some(limits.job_memory);
    process.into_iter().chain(job).min()
}

#[cfg(not(windows))]
fn live_reader_job_limit() -> Option<usize> {
    None
}

fn admit_live_reader() -> Result<()> {
    if live_reader_job_limit().is_some_and(|limit| limit < MIN_LIVE_READER_JOB_BYTES) {
        let pressure = ner_protocol::resource_pressure::AllocationPressure {
            tag: "gst_live_reader_job_limit",
            requested_bytes: MIN_LIVE_READER_JOB_BYTES,
        };
        ner_protocol::resource_pressure::record_allocation_pressure(pressure);
        return Err(pressure.into());
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("multiple audio streams require explicit stream discovery")]
struct MultipleAudioStreams;

// Autoplug only reviewed plugin families. Packaging must also audit their
// transitive DLL dependencies and restrict the process plugin search path.
fn allowed_plugin(name: &str) -> bool {
    matches!(
        name,
        "coreelements"
            | "playback"
            | "typefindfunctions"
            | "isomp4"
            | "matroska"
            | "wavparse"
            | "audioparsers"
            | "flac"
            | "mpg123"
            | "opus"
            | "ogg"
            | "vorbis"
            | "id3demux"
            | "audioconvert"
            | "audioresample"
            | "mediafoundation"
            | "faad"
    )
}

// The native stereo fold assumes canonical channel order. Reject layouts
// whose positions cannot be represented by the current count-only PCM API.
fn supported_channel_mask(channels: u16, mask: Option<u64>) -> bool {
    match channels {
        1 => mask.is_none_or(|m| matches!(m, 0 | 4)),
        2 => mask.is_none_or(|m| m == 3),
        3 => mask == Some(0x7),
        4 => mask.is_some_and(|m| matches!(m, 0x33 | 0xc03)),
        5 => mask.is_some_and(|m| matches!(m, 0x37 | 0xc07)),
        6 => mask.is_some_and(|m| matches!(m, 0x3f | 0xc0f)),
        8 => mask == Some(0xc3f),
        _ => false,
    }
}

struct StopPipeline(gst::Pipeline);
impl Drop for StopPipeline {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}

fn preroll_failure(bus: &gst::Bus, error: impl std::fmt::Display) -> anyhow::Error {
    let detail = bus
        .pop_filtered(&[gst::MessageType::Error])
        .and_then(|msg| {
            if let gst::MessageView::Error(e) = msg.view() {
                Some(format!("{} ({:?})", e.error(), e.debug()))
            } else {
                None
            }
        });
    anyhow!("GStreamer audio preroll failed: {error}; {}. Check the source and approved audio decoder plugins", detail.as_deref().unwrap_or("no additional bus error"))
}

// AAC-LC with channel_configuration=0 requires a program config element.
// The Windows decoder failed on the qualified hexagonal fixture.
fn aac_program_config(caps: &gst::Caps) -> bool {
    caps.structure(0).is_some_and(|s| {
        if s.name() != "audio/mpeg" || s.get::<i32>("mpegversion") != Ok(4) {
            return false;
        }
        let Ok(data) = s.get::<gst::Buffer>("codec_data") else {
            return false;
        };
        let Ok(map) = data.map_readable() else {
            return false;
        };
        let b = map.as_slice();
        b.len() >= 2
            && b[0] >> 3 == 2
            && ((b[0] & 7) << 1 | b[1] >> 7) != 15
            && ((b[1] >> 3) & 15) == 0
    })
}

fn restrict_autoplug(
    element: &gst::Element,
    plugin_allowed: fn(&str) -> bool,
    blocked_pce: Arc<AtomicBool>,
) -> Result<()> {
    let signal = gst::glib::subclass::SignalId::lookup("autoplug-select", element.type_())
        .context("element lacks autoplug-select")?;
    let enum_type = signal.query().return_type().type_();
    ensure!(
        gst::glib::EnumClass::with_type(enum_type)
            .and_then(|c| c.to_value(2))
            .is_some(),
        "invalid autoplug result type"
    );
    element.connect("autoplug-select", false, move |args| {
        let factory = args[3].get::<gst::ElementFactory>().ok();
        let allowed = factory
            .as_ref()
            .and_then(|f| f.plugin_name())
            .is_some_and(|name| plugin_allowed(name.as_str()));
        let video_decoder = factory
            .as_ref()
            .and_then(|f| f.metadata("klass"))
            .is_some_and(|klass| klass.contains("Decoder") && klass.contains("Video"));
        let unsafe_layout = factory.as_ref().is_some_and(|f| f.name() == "mfaacdec")
            && args[2]
                .get::<gst::Caps>()
                .ok()
                .is_some_and(|caps| aac_program_config(&caps));
        if unsafe_layout {
            blocked_pce.store(true, Ordering::Release);
        }
        gst::glib::EnumClass::with_type(enum_type).and_then(|c| {
            c.to_value(if allowed && !video_decoder && !unsafe_layout {
                0
            } else {
                2
            })
        })
    });
    Ok(())
}

// Discover only for multistream files. The collection provides stream IDs in
// container order; pad-added callback order is not a stable stream ordinal.
fn discover_audio_streams(path: &Path, cancel: &dyn Fn() -> bool) -> Result<Vec<String>> {
    ensure!(!cancel(), "audio read cancelled");
    let trace = diagnostics::GraphTrace::new(path, "discovery", None);
    crate::gstreamer_init()?;
    let pipeline = gst::Pipeline::new();
    let _stop = StopPipeline(pipeline.clone());
    let source = gst::ElementFactory::make("filesrc")
        .property(
            "location",
            path.to_str().context("audio path is not UTF-8")?,
        )
        .build()?;
    let parse = gst::ElementFactory::make("parsebin").build()?;
    restrict_autoplug(&parse, allowed_plugin, Arc::new(AtomicBool::new(false)))?;
    pipeline.add_many([&source, &parse])?;
    source.link(&parse)?;
    let weak = pipeline.downgrade();
    parse.connect_pad_added(move |_, pad| {
        if let (Some(pipeline), Ok(sink)) = (
            weak.upgrade(),
            gst::ElementFactory::make("fakesink")
                .property("sync", false)
                .property("async", false)
                .build(),
        ) {
            if pipeline.add(&sink).is_ok() {
                if let Some(input) = sink.static_pad("sink") {
                    let _ = pad.link(&input);
                    let _ = sink.sync_state_with_parent();
                }
            }
        }
    });
    let bus = pipeline.bus().context("missing GStreamer bus")?;
    trace.attach(&pipeline, &bus);
    pipeline
        .set_state(gst::State::Playing)
        .map_err(|e| preroll_failure(&bus, e))?;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        ensure!(!cancel(), "audio read cancelled");
        ensure!(
            Instant::now() < deadline,
            "audio stream discovery timed out"
        );
        let Some(msg) = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(50),
            &[
                gst::MessageType::StreamCollection,
                gst::MessageType::Error,
                gst::MessageType::Eos,
            ],
        ) else {
            continue;
        };
        match msg.view() {
            gst::MessageView::StreamCollection(c) => {
                let collection = c.stream_collection();
                let mut ids = Vec::new();
                for i in 0..collection.size() {
                    if let Some(stream) = collection.stream(i) {
                        if stream.stream_type().contains(gst::StreamType::AUDIO) {
                            ids.push(
                                stream
                                    .stream_id()
                                    .context("audio stream has no ID")?
                                    .to_string(),
                            );
                        }
                    }
                }
                if !ids.is_empty() {
                    return Ok(ids);
                }
            }
            gst::MessageView::Error(e) => {
                bail!("audio stream discovery: {} ({:?})", e.error(), e.debug())
            }
            gst::MessageView::Eos(_) => {
                bail!("container did not expose an audio stream collection")
            }
            _ => (),
        }
    }
}

/// Read a bounded source-time interval. No alternate decoder is used on failure.
/// Audio ordinals follow GStreamer's stream collection order. Multistream
/// files without a usable collection fail closed.
pub fn read_live_audio(
    path: &Path,
    start_ms: f64,
    end_ms: Option<f64>,
    stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
) -> Result<LiveAudioPcm> {
    read_live_audio_selected(path, start_ms, end_ms, stream, cancel, None)
}

fn read_live_audio_selected(
    path: &Path,
    start_ms: f64,
    end_ms: Option<f64>,
    stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
    mut profile: Option<&mut ReaderStageTimes>,
) -> Result<LiveAudioPcm> {
    admit_live_reader()?;
    let ordinal = stream.unwrap_or(0);
    let discovery_start = Instant::now();
    if ordinal == 0 {
        match read_live_audio_with_policy(
            path,
            start_ms,
            end_ms,
            stream,
            cancel,
            allowed_plugin,
            None,
            profile.as_deref_mut(),
        ) {
            Err(e) if e.downcast_ref::<MultipleAudioStreams>().is_some() => {}
            other => return other,
        }
    }
    let ids = discover_audio_streams(path, cancel)?;
    let id = ids
        .get(ordinal)
        .with_context(|| format!("audio stream {ordinal} unavailable ({} streams)", ids.len()))?;
    let discovery_ms = discovery_start.elapsed().as_secs_f64() * 1000.0;
    let result = read_live_audio_with_policy(
        path,
        start_ms,
        end_ms,
        stream,
        cancel,
        allowed_plugin,
        Some(id),
        profile.as_deref_mut(),
    );
    if let Some(profile) = profile {
        profile.discovery_ms = discovery_ms;
    }
    result
}

pub fn read_live_audio_profiled(
    path: &Path,
    start_ms: f64,
    end_ms: Option<f64>,
    stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
) -> Result<(LiveAudioPcm, ReaderStageTimes)> {
    let mut profile = ReaderStageTimes::default();
    let pcm = read_live_audio_selected(path, start_ms, end_ms, stream, cancel, Some(&mut profile))?;
    Ok((pcm, profile))
}

fn read_live_audio_with_policy(
    path: &Path,
    start_ms: f64,
    end_ms: Option<f64>,
    stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
    plugin_allowed: fn(&str) -> bool,
    selected_id: Option<&str>,
    profile: Option<&mut ReaderStageTimes>,
) -> Result<LiveAudioPcm> {
    let began = Instant::now();
    let trace = diagnostics::GraphTrace::new(path, "decode", stream);
    ensure!(!cancel(), "audio read cancelled");
    ensure!(
        start_ms.is_finite() && start_ms >= 0.0,
        "invalid audio start"
    );
    ensure!(
        stream.unwrap_or(0) == 0 || selected_id.is_some(),
        "multiple audio stream selection is not yet qualified"
    );
    if let Some(end) = end_ms {
        ensure!(end.is_finite() && end > start_ms, "invalid audio end");
    }
    crate::gstreamer_init()?;
    let initialized = Instant::now();
    let pipeline = gst::Pipeline::new();
    if let Some(id) = trace.id() {
        pipeline.connect_deep_element_added(move |_, _, element| {
            diagnostics::element(id, element);
        });
    }
    let _stop = StopPipeline(pipeline.clone());
    let source = gst::ElementFactory::make("filesrc")
        .property(
            "location",
            path.to_str().context("audio path is not UTF-8")?,
        )
        .build()?;
    let decode = gst::ElementFactory::make("decodebin").build()?;
    let caps = gst::Caps::builder("audio/x-raw")
        .field("format", "F32LE")
        .field("layout", "interleaved")
        .build();
    let sink = AppSink::builder()
        .caps(&caps)
        .sync(false)
        .max_buffers(8)
        .build();
    let convert = gst::ElementFactory::make("audioconvert").build()?;
    pipeline.add_many([&source, &decode, &convert, sink.upcast_ref()])?;
    // Force ADTS to raw AAC before decodebin. The Windows Media Foundation
    // decoder accepts raw AAC, while aacparse can emit either raw or ADTS.
    let mut header = [0u8; 4];
    let is_adts = std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok()
        && header[0] == 0xff
        && header[1] & 0xf6 == 0xf0;
    let is_matroska = header == [0x1a, 0x45, 0xdf, 0xa3];
    let codec_delay = if is_matroska {
        matroska_delay::aac_delay(path)?
    } else {
        None
    };
    let mf_aac = Arc::new(AtomicBool::new(false));
    if is_matroska {
        let found = Arc::clone(&mf_aac);
        pipeline.connect_deep_element_added(move |_, _, element| {
            if element.factory().is_some_and(|f| f.name() == "mfaacdec") {
                found.store(true, Ordering::Release);
            }
        });
    }
    // Accurate seeks in millisecond-quantized Matroska can clip a decoded
    // buffer at a rounded PTS, losing the true sample offset. For short
    // prefixes, decode from the origin and count samples instead.
    let scan_matroska_prefix = is_matroska && start_ms <= 10_000.0;
    if is_adts {
        ensure!(
            plugin_allowed("audioparsers"),
            "approved AAC parser unavailable"
        );
        let parser = gst::ElementFactory::make("aacparse").build()?;
        let raw = gst::ElementFactory::make("capsfilter")
            .property(
                "caps",
                gst::Caps::builder("audio/mpeg")
                    .field("mpegversion", 4i32)
                    .field("stream-format", "raw")
                    .field("framed", true)
                    .build(),
            )
            .build()?;
        pipeline.add_many([&parser, &raw])?;
        gst::Element::link_many([&source, &parser, &raw, &decode])?;
    } else {
        source.link(&decode)?;
    }
    convert.link(&sink)?;

    // Expose compressed video pads directly to a discard sink. Decoding
    // video is unnecessary for audio discovery and can require an unavailable
    // video decoder even when the audio codec is supported.
    decode.connect("autoplug-continue", false, |args| {
        let video = args[2].get::<gst::Caps>().ok().is_some_and(|caps| {
            caps.structure(0).is_some_and(|s| {
                matches!(
                    s.name().as_str(),
                    "video/x-h264"
                        | "video/x-h265"
                        | "video/x-raw"
                        | "video/x-vp8"
                        | "video/x-vp9"
                        | "video/x-av1"
                        | "video/x-divx"
                        | "video/x-xvid"
                ) || (s.name() == "video/mpeg" && s.get::<bool>("systemstream") == Ok(false))
            })
        });
        Some((!video).to_value())
    });

    // SKIP is the documented autoplug-select value 2.
    let blocked_pce = Arc::new(AtomicBool::new(false));
    restrict_autoplug(&decode, plugin_allowed, Arc::clone(&blocked_pce))?;

    let audio_count = Arc::new(AtomicUsize::new(0));
    let no_more_pads = Arc::new(AtomicBool::new(false));
    let unknown_audio = Arc::new(AtomicBool::new(false));
    let done = no_more_pads.clone();
    decode.connect_no_more_pads(move |_| {
        done.store(true, Ordering::Release);
    });
    let unknown = unknown_audio.clone();
    decode.connect("unknown-type", false, move |args| {
        if let Ok(caps) = args[2].get::<gst::Caps>() {
            if caps
                .structure(0)
                .is_some_and(|s| s.name().starts_with("audio/"))
            {
                unknown.store(true, Ordering::Release);
            }
        }
        None
    });
    let linked = Arc::new(Mutex::new(false));
    let count = audio_count.clone();
    let linked_pad = linked.clone();
    let target = stream.unwrap_or(0);
    let trace_id = trace.id();
    let id_selection = selected_id.is_some();
    let selected_id = selected_id.map(str::to_owned);
    let convert_weak = convert.downgrade();
    let pipeline_weak = pipeline.downgrade();
    decode.connect_pad_added(move |_, pad| {
        let caps = pad.current_caps().unwrap_or_else(|| pad.query_caps(None));
        let is_audio = caps.structure(0).is_some_and(|s| s.name() == "audio/x-raw");
        let ordinal = if is_audio {
            count.fetch_add(1, Ordering::AcqRel)
        } else {
            usize::MAX
        };
        let selected = is_audio
            && selected_id.as_ref().map_or(ordinal == target, |id| {
                pad.stream_id()
                    .is_some_and(|stream_id| stream_id.as_str() == id)
            });
        if trace_id.is_some() {
            diagnostics::pad(
                trace_id,
                pad.stream_id().map(|id| id.to_string()),
                selected,
                &caps,
            );
        }
        if selected {
            if let Some(convert) = convert_weak.upgrade() {
                if let Some(sink_pad) = convert.static_pad("sink") {
                    if pad.link(&sink_pad).is_ok() {
                        *linked_pad.lock().unwrap() = true;
                    }
                }
            }
        } else if let (Some(pipeline), Ok(discard)) = (
            pipeline_weak.upgrade(),
            gst::ElementFactory::make("fakesink")
                .property("sync", false)
                .property("async", false)
                .build(),
        ) {
            if pipeline.add(&discard).is_ok() {
                if let Some(sink_pad) = discard.static_pad("sink") {
                    let _ = pad.link(&sink_pad);
                    let _ = discard.sync_state_with_parent();
                }
            }
        }
    });
    let bus = pipeline.bus().context("missing GStreamer bus")?;
    trace.attach(&pipeline, &bus);
    let built = Instant::now();
    pipeline.set_state(gst::State::Paused).map_err(|e| {
        if blocked_pce.load(Ordering::Acquire) {
            anyhow!("AAC program-config layout is unqualified for the Windows decoder")
        } else {
            preroll_failure(&bus, e)
        }
    })?;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        ensure!(!cancel(), "audio read cancelled");
        if no_more_pads.load(Ordering::Acquire) {
            let count = audio_count.load(Ordering::Acquire);
            ensure!(
                !blocked_pce.load(Ordering::Acquire),
                "AAC program-config layout is unqualified for the Windows decoder"
            );
            ensure!(
                !unknown_audio.load(Ordering::Acquire),
                "audio codec unavailable in approved plugins"
            );
            if count == 0 {
                return Err(NoAudioStream.into());
            }
            if count > 1 && !id_selection {
                return Err(MultipleAudioStreams.into());
            }
        }
        if let Some(msg) = bus.pop_filtered(&[gst::MessageType::Error]) {
            if let gst::MessageView::Error(e) = msg.view() {
                ensure!(
                    !blocked_pce.load(Ordering::Acquire),
                    "AAC program-config layout is unqualified for the Windows decoder"
                );
                bail!("GStreamer audio preroll: {} ({:?})", e.error(), e.debug());
            }
        }
        let (result, state, _) = pipeline.state(gst::ClockTime::from_mseconds(50));
        result.map_err(|e| {
            if blocked_pce.load(Ordering::Acquire) {
                anyhow!("AAC program-config layout is unqualified for the Windows decoder")
            } else {
                preroll_failure(&bus, e)
            }
        })?;
        if state == gst::State::Paused {
            break;
        }
        ensure!(
            Instant::now() < deadline,
            "GStreamer audio preroll timed out"
        );
    }
    if !*linked.lock().unwrap() {
        if audio_count.load(Ordering::Acquire) == 0 {
            return Err(NoAudioStream.into());
        }
        bail!("audio stream ordinal {target} unavailable or could not be linked");
    }
    ensure!(
        no_more_pads.load(Ordering::Acquire),
        "audio stream discovery incomplete"
    );
    if audio_count.load(Ordering::Acquire) > 1 && !id_selection {
        return Err(MultipleAudioStreams.into());
    }
    ensure!(
        codec_delay.unwrap_or(0) == 0 || mf_aac.load(Ordering::Acquire),
        "Matroska AAC CodecDelay with this decoder is unqualified"
    );
    ensure!(
        !is_matroska || !mf_aac.load(Ordering::Acquire) || codec_delay.is_some(),
        "Matroska AAC requires an unambiguous single audio track"
    );
    // Media Foundation exposes the priming samples in the decoded stream.
    // Translate presentation time to the decoder's sample timeline using the
    // container's explicit CodecDelay, then translate the result back.
    let delay_ns = codec_delay.unwrap_or(0);
    // A seek can land after a timestamp gap. The block index supplies the
    // sample-grid origin of that run, even when preroll starts after the gap.
    let aac_timeline = if codec_delay.is_some() && mf_aac.load(Ordering::Acquire) {
        Some(aac_timeline::get(path, delay_ns, cancel)?)
    } else {
        None
    };
    let start_ns = ((start_ms * 1_000_000.0).round() as u64).saturating_add(delay_ns);
    let end_ns = end_ms.map(|e| ((e * 1_000_000.0).round() as u64).saturating_add(delay_ns));
    let prerolled = Instant::now();
    if start_ns > 0 && !scan_matroska_prefix {
        // Start before the requested Matroska window at a key unit. An
        // accurate seek can clip at a rounded millisecond PTS; retain the
        // preroll and validate cumulative sample timing instead.
        let (flags, seek_ns) = if is_matroska {
            (
                gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT | gst::SeekFlags::SNAP_BEFORE,
                start_ns.saturating_sub(1_000_000_000),
            )
        } else {
            (gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, start_ns)
        };
        pipeline.seek_simple(flags, gst::ClockTime::from_nseconds(seek_ns))?;
    }
    pipeline.set_state(gst::State::Playing)?;
    let playing = Instant::now();
    let mut samples = Vec::new();
    let mut format: Option<(u32, u16)> = None;
    let mut source_mask: Option<Option<u64>> = None;
    let mut first_ms = None;
    let mut expected_ns: Option<u64> = None;
    let mut matroska_origin: Option<(u64, u128)> = None;
    let mut matroska_frames = 0u64;
    let timestamp_trace = std::env::var_os("OCTAVIUS_GST_TIMESTAMP_TRACE").is_some();
    let mut traced_buffers = 0;
    let mut next_sample: Option<u128> = None;
    let mut last_progress = Instant::now();
    loop {
        ensure!(!cancel(), "audio read cancelled");
        if let Some(msg) = bus.pop_filtered(&[gst::MessageType::Error]) {
            if let gst::MessageView::Error(e) = msg.view() {
                bail!("GStreamer audio decode: {} ({:?})", e.error(), e.debug());
            }
        }
        let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_mseconds(50)) else {
            if sink.is_eos() {
                break;
            }
            ensure!(
                last_progress.elapsed() < Duration::from_secs(15),
                "GStreamer audio read timed out"
            );
            continue;
        };
        last_progress = Instant::now();
        let structure = sample
            .caps()
            .and_then(|c| c.structure(0))
            .context("missing audio caps")?;
        let rate = u32::try_from(structure.get::<i32>("rate")?)?;
        let channels = u16::try_from(structure.get::<i32>("channels")?)?;
        ensure!(rate > 0 && channels > 0, "invalid audio format");
        let channel_mask = structure
            .get::<gst::Bitmask>("channel-mask")
            .ok()
            .map(|m| m.0);
        ensure!(
            supported_channel_mask(channels, channel_mask),
            "unsupported audio channel layout: {channels} channels, mask {channel_mask:?}"
        );
        if let Some(previous) = source_mask {
            ensure!(
                previous == channel_mask,
                "audio channel layout changed during read"
            );
        } else {
            source_mask = Some(channel_mask);
        }
        if let Some(previous) = format {
            ensure!(
                previous == (rate, channels),
                "audio format changed during read"
            );
        } else {
            format = Some((rate, channels));
        }
        let buffer = sample.buffer().context("missing audio buffer")?;
        let pts = buffer.pts().context("missing audio timestamp")?;
        let segment = sample.segment().context("missing audio segment")?;
        let time = u64::try_from(segment.to_stream_time(pts).value())
            .context("invalid audio stream timestamp")?;
        let map = buffer.map_readable()?;
        let bytes = map.as_slice();
        let frame_bytes = usize::from(channels) * 4;
        ensure!(bytes.len() % frame_bytes == 0, "unaligned PCM buffer");
        let frames = bytes.len() / frame_bytes;
        // Reject gaps or overlaps larger than one sample rather than silently
        // shifting audio. Container discontinuities need separate qualification.
        let indexed_sample = if let Some(index) = &aac_timeline {
            ensure!(
                index.rate == rate,
                "AAC decoded sample rate differs from track"
            );
            Some(u128::from(index.sample_at(time, frames)?))
        } else {
            None
        };
        if is_matroska && indexed_sample.is_none() {
            // Matroska block timestamps can be quantized to milliseconds.
            // Anchor to the first buffer and validate against cumulative
            // samples so timestamp rounding cannot accumulate unnoticed.
            let (origin_ns, _) = *matroska_origin.get_or_insert_with(|| {
                let observed = (u128::from(time) * u128::from(rate) + 500_000_000) / 1_000_000_000;
                // Matroska timestamps are millisecond-quantized. For the
                // qualified MF AAC path, recover the nearest decoded-frame
                // boundary when it agrees within one timestamp tick.
                let snapped = if codec_delay.is_some()
                    && mf_aac.load(Ordering::Acquire)
                    && matches!(frames, 960 | 1024)
                {
                    let width = frames as u128;
                    let candidate = ((observed + width / 2) / width) * width;
                    if candidate.abs_diff(observed) <= u128::from(rate) / 1000 + 1 {
                        candidate
                    } else {
                        observed
                    }
                } else {
                    observed
                };
                (time, snapped)
            });
            let expected = matroska_sample_time_ns(origin_ns, matroska_frames, rate);
            ensure!(
                matroska_timestamp_matches(time, expected, rate),
                "discontinuous Matroska audio timestamps: expected {expected} ns, got {time} ns"
            );
        } else if !is_matroska {
            if let Some(expected) = expected_ns {
                ensure!(
                time.abs_diff(expected) <= 1_000_000_000 / u64::from(rate) + 1,
                "discontinuous audio timestamps: expected {expected} ns, got {time} ns at {rate} Hz"
            );
            }
        }
        expected_ns = Some(
            time.saturating_add((frames as u64).saturating_mul(1_000_000_000) / u64::from(rate)),
        );
        // GStreamer timestamps are rounded to nanoseconds. Convert the buffer
        // origin to the nearest source sample first so a 1 ns rounding error
        // cannot add or remove a sample at a seek boundary.
        let buffer_sample = if let Some(sample) = indexed_sample {
            sample
        } else if let Some((_, origin_sample)) = matroska_origin {
            origin_sample + u128::from(matroska_frames)
        } else {
            (u128::from(time) * u128::from(rate) + 500_000_000) / 1_000_000_000
        };
        if timestamp_trace && traced_buffers < 4 {
            eprintln!("gst-timestamp start_ms={start_ms} pts={} dts={:?} stream_ns={time} frames={frames} source_sample={buffer_sample} offset={} offset_end={}",
                pts.nseconds(), buffer.dts().map(|v| v.nseconds()), buffer.offset(), buffer.offset_end());
            traced_buffers += 1;
        }
        if is_matroska && indexed_sample.is_none() {
            matroska_frames = matroska_frames.saturating_add(frames as u64);
            if let Some((origin_ns, _)) = matroska_origin {
                expected_ns = Some(matroska_sample_time_ns(origin_ns, matroska_frames, rate));
            }
        }
        let source_sample_at = |ns: u64| -> u128 {
            let rate = u128::from(rate);
            if aac_timeline.is_some() {
                // CodecDelay is stored in nanoseconds and can be a fraction
                // of a nanosecond above an exact sample boundary. Round it
                // once to samples before applying the presentation boundary.
                let presentation = u128::from(ns.saturating_sub(delay_ns));
                let delay = (u128::from(delay_ns) * rate + 500_000_000) / 1_000_000_000;
                (presentation * rate + 999_999_999) / 1_000_000_000 + delay
            } else {
                (u128::from(ns) * rate + 999_999_999) / 1_000_000_000
            }
        };
        if let Some(index) = &aac_timeline {
            let requested_start = source_sample_at(start_ns);
            let requested_end = end_ns.map(source_sample_at);
            let cursor = next_sample.unwrap_or(requested_start).max(requested_start);
            if cursor < buffer_sample {
                if let Some((_, gap_end)) = index.gap_covering(u64::try_from(cursor)?) {
                    let until = buffer_sample
                        .min(u128::from(gap_end))
                        .min(requested_end.unwrap_or(u128::MAX));
                    if until > cursor {
                        let silence_frames = usize::try_from(until - cursor)?;
                        let silence_samples = silence_frames
                            .checked_mul(usize::from(channels))
                            .context("silence size overflow")?;
                        ensure!(
                            samples.len().saturating_add(silence_samples) <= 128 * 1024 * 1024,
                            "audio window exceeds 512 MiB"
                        );
                        samples
                            .try_reserve(silence_samples)
                            .context("allocate AAC gap silence")?;
                        first_ms.get_or_insert(
                            (cursor as f64 * 1000.0 / f64::from(rate)
                                - delay_ns as f64 / 1_000_000.0)
                                .max(0.0),
                        );
                        samples.resize(samples.len() + silence_samples, 0.0);
                        next_sample = Some(until);
                    }
                    if requested_end.is_some_and(|end| until >= end) {
                        break;
                    }
                }
            }
        }
        let frame_at = |ns: u64| -> usize {
            let target = source_sample_at(ns);
            target.saturating_sub(buffer_sample).min(frames as u128) as usize
        };
        let mut from = frame_at(start_ns);
        // Some decoders clip the first post-seek buffer one sample past the
        // next buffer's timestamp. Avoid returning that sample twice.
        if let Some(next) = next_sample {
            from = from.max(next.saturating_sub(buffer_sample).min(frames as u128) as usize);
        }
        let to = end_ns.map(frame_at).unwrap_or(frames);
        if to > from {
            let first_sample = buffer_sample + from as u128;
            if first_ms.is_none() {
                crate::audio_stage_trace::detail(|| {
                    serde_json::json!({
                        "kind": "gst_first_sample", "buffer_pts_ns": pts.nseconds(),
                        "stream_time_ns": time, "first_sample": first_sample as u64,
                        "sample_rate": rate, "requested_start_ms": start_ms,
                        "requested_end_ms": end_ms
                    })
                });
            }
            first_ms.get_or_insert(
                (first_sample as f64 * 1000.0 / f64::from(rate) - delay_ns as f64 / 1_000_000.0)
                    .max(0.0),
            );
            let part = &bytes[from * frame_bytes..to * frame_bytes];
            // Bound a single prepared source window to 512 MiB of PCM.
            ensure!(
                samples.len().saturating_add(part.len() / 4) <= 128 * 1024 * 1024,
                "audio window exceeds 512 MiB"
            );
            samples.try_reserve(part.len() / 4).map_err(|_| {
                let pressure = ner_protocol::resource_pressure::AllocationPressure {
                    tag: "gstreamer_audio_pcm",
                    requested_bytes: part.len(),
                };
                ner_protocol::resource_pressure::record_allocation_pressure(pressure);
                pressure
            })?;
            samples.extend(
                part.chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            );
            next_sample = Some(buffer_sample + to as u128);
        }
        if end_ns.is_some_and(|e| expected_ns.unwrap_or(0) >= e) {
            break;
        }
    }
    let (sample_rate, channels) = format.ok_or_else(|| anyhow!("no decoded audio samples"))?;
    let start_ms = first_ms.ok_or_else(|| anyhow!("requested audio range is empty"))?;
    let drained = Instant::now();
    let _ = pipeline.set_state(gst::State::Null);
    let stopped = Instant::now();
    if let Some(profile) = profile {
        let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
        *profile = ReaderStageTimes {
            discovery_ms: 0.0,
            init_ms: ms(began, initialized),
            build_ms: ms(initialized, built),
            preroll_ms: ms(built, prerolled),
            seek_request_ms: ms(prerolled, playing),
            drain_ms: ms(playing, drained),
            teardown_ms: ms(drained, stopped),
        };
    }
    Ok(LiveAudioPcm {
        sample_rate,
        channels,
        samples,
        start_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matroska_quantization_does_not_accumulate() {
        let expected = matroska_sample_time_ns(125_000_000, 160, 48_000);
        assert_eq!(expected, 128_333_333);
        assert!(matroska_timestamp_matches(128_000_000, expected, 48_000));
        assert!(!matroska_timestamp_matches(130_000_000, expected, 48_000));
        let later = matroska_sample_time_ns(125_000_000, 48_000, 48_000);
        assert!(!matroska_timestamp_matches(1_128_000_000, later, 48_000));
    }

    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn wav() -> Fixture {
        let path = std::env::temp_dir().join(format!(
            "octavius-live-reader-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let frames = 48_000u32;
        let data_len = frames * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&48_000u32.to_le_bytes());
        bytes.extend_from_slice(&96_000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for frame in 0..frames {
            bytes.extend_from_slice(&((frame as i32 % 2000 - 1000) as i16).to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        Fixture(path)
    }

    #[test]
    fn pcm_range_has_exact_samples_and_timestamps() {
        let file = wav();
        let pcm = read_live_audio(&file.0, 125.0, Some(375.0), None, &|| false).unwrap();
        assert_eq!((pcm.sample_rate, pcm.channels), (48_000, 1));
        assert!((pcm.start_ms - 125.0).abs() < 0.021);
        assert_eq!(pcm.samples.len(), 12_000);
        for (i, sample) in pcm.samples.iter().enumerate() {
            let expected = (((i + 6000) as i32 % 2000 - 1000) as f32) / 32768.0;
            assert!((sample - expected).abs() < 0.00004, "sample {i}");
        }
    }

    #[test]
    fn cancellation_and_invalid_ranges_fail_without_opening_media() {
        let file = wav();
        assert!(read_live_audio(&file.0, 0.0, Some(10.0), None, &|| true).is_err());
        assert!(read_live_audio(&file.0, 20.0, Some(10.0), None, &|| false).is_err());
        assert!(read_live_audio(&file.0, f64::NAN, None, None, &|| false).is_err());
    }

    #[test]
    fn unapproved_plugins_are_rejected() {
        assert!(!allowed_plugin("libav"));
        assert!(!allowed_plugin("avcodec"));
        assert!(allowed_plugin("wavparse"));
    }

    #[test]
    fn channel_masks_match_native_downmix_order() {
        assert!(supported_channel_mask(1, None));
        assert!(supported_channel_mask(2, Some(3)));
        for (count, mask) in [
            (3, 0x7),
            (4, 0x33),
            (4, 0xc03),
            (5, 0x37),
            (5, 0xc07),
            (6, 0x3f),
            (6, 0xc0f),
            (8, 0xc3f),
        ] {
            assert!(supported_channel_mask(count, Some(mask)));
        }
        assert!(!supported_channel_mask(3, Some(0xb))); // 2.1 is not FL/FR/FC.
        assert!(!supported_channel_mask(6, None));
        assert!(!supported_channel_mask(6, Some(0)));
        assert!(!supported_channel_mask(7, Some(0x7f)));
    }

    #[test]
    fn missing_parser_fails_without_fallback() {
        let file = wav();
        let deny_wav = |name: &str| allowed_plugin(name) && name != "wavparse";
        let err = read_live_audio_with_policy(
            &file.0,
            0.0,
            Some(100.0),
            None,
            &|| false,
            deny_wav,
            None,
            None,
        )
        .err()
        .expect("missing parser must fail");
        let message = format!("{err:#}");
        assert!(
            message.contains("GStreamer") || message.contains("approved"),
            "{message}"
        );
        assert!(err.downcast_ref::<NoAudioStream>().is_none());
    }

    #[test]
    fn repeated_concurrent_seeks_and_active_cancellation() {
        let file = wav();
        std::thread::scope(|scope| {
            let mut workers = Vec::new();
            for worker in 0..4 {
                let path = &file.0;
                workers.push(scope.spawn(move || {
                    for i in 0..8 {
                        let start = (worker * 8 + i) as f64 * 10.0;
                        let pcm = read_live_audio(path, start, Some(start + 25.0), None, &|| false)
                            .unwrap();
                        assert_eq!(pcm.samples.len(), 1200);
                        assert!((pcm.start_ms - start).abs() < 0.021);
                    }
                }));
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        let polls = AtomicUsize::new(0);
        let err = read_live_audio(&file.0, 0.0, None, None, &|| {
            polls.fetch_add(1, Ordering::Relaxed) >= 6
        })
        .err()
        .expect("active read should cancel");
        assert!(format!("{err:#}").contains("cancelled"));
    }

    #[test]
    #[ignore = "requires ffmpeg and approved multichannel decoders"]
    fn multichannel_and_multiple_stream_policy() {
        let base = wav();
        let ffmpeg = std::env::var_os("OCTAVIUS_TEST_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let surround = Fixture(base.0.with_extension("surround.wav"));
        let status = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i",
                "aevalsrc=0.1*sin(2*PI*200*t)|0.1*sin(2*PI*300*t)|0.1*sin(2*PI*400*t)|0.1*sin(2*PI*50*t)|0.1*sin(2*PI*500*t)|0.1*sin(2*PI*600*t):s=48000:d=2:c=5.1",
                "-c:a", "pcm_s16le"]).arg(&surround.0).status().unwrap();
        assert!(status.success());
        let pcm = read_live_audio(&surround.0, 125.0, Some(375.0), None, &|| false).unwrap();
        assert_eq!(
            (pcm.sample_rate, pcm.channels, pcm.samples.len()),
            (48_000, 6, 72_000)
        );
        let reference = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-ss", "0.125", "-i"])
            .arg(&surround.0)
            .args(["-t", "0.25", "-f", "f32le", "-acodec", "pcm_f32le", "-"])
            .output()
            .unwrap();
        assert!(reference.status.success());
        let reference: Vec<f32> = reference
            .stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        assert_eq!(pcm.samples.len(), reference.len());
        assert!(pcm
            .samples
            .iter()
            .zip(reference)
            .all(|(a, b)| (a - b).abs() < 0.00004));
        for (extension, codec) in [("mka", "flac"), ("m4a", "aac")] {
            let multi = Fixture(base.0.with_extension(extension));
            let status = std::process::Command::new(&ffmpeg)
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:sample_rate=48000:duration=1",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=880:sample_rate=48000:duration=1",
                    "-map",
                    "0:a",
                    "-map",
                    "1:a",
                    "-c:a",
                    codec,
                ])
                .arg(&multi.0)
                .status()
                .unwrap();
            assert!(status.success());
            for stream in [None, Some(0), Some(1)] {
                let ordinal = stream.unwrap_or(0);
                let pcm = read_live_audio(&multi.0, 125.0, Some(375.0), stream, &|| false)
                    .unwrap_or_else(|e| panic!("{codec} stream {stream:?}: {e:#}"));
                let reference = std::process::Command::new(&ffmpeg)
                    .args(["-v", "error", "-i"])
                    .arg(&multi.0)
                    .args(["-map", &format!("0:a:{ordinal}"), "-f", "f32le", "-"])
                    .output()
                    .unwrap();
                assert!(reference.status.success());
                let samples: Vec<f32> = reference
                    .stdout
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                assert_eq!(pcm.samples.len(), 12000);
                let rms = (pcm
                    .samples
                    .iter()
                    .zip(&samples[6000..18000])
                    .map(|(a, b)| (a - b).powi(2))
                    .sum::<f32>()
                    / 12000.0)
                    .sqrt();
                if rms >= 0.003 {
                    let best = (-512i32..=512)
                        .filter_map(|shift| {
                            let start = 6000i32 + shift;
                            let reference =
                                samples.get(start as usize..start as usize + pcm.samples.len())?;
                            let error = (pcm
                                .samples
                                .iter()
                                .zip(reference)
                                .map(|(a, b)| (a - b).powi(2))
                                .sum::<f32>()
                                / pcm.samples.len() as f32)
                                .sqrt();
                            Some((shift, error))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    panic!(
                        "{extension} stream {ordinal}: RMS {rms}, start {}, best shift {best:?}",
                        pcm.start_ms
                    );
                }
            }
            assert!(read_live_audio(&multi.0, 0.0, Some(100.0), Some(2), &|| false).is_err());
        }
    }

    #[test]
    #[ignore = "requires ffmpeg and approved GStreamer decoders"]
    fn compressed_stereo_and_video_containers() {
        let wav = wav();
        let ffmpeg = std::env::var_os("OCTAVIUS_TEST_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        for (extension, codec) in [("flac", "flac"), ("mp3", "libmp3lame")] {
            let file = Fixture(wav.0.with_extension(extension));
            let status = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-y", "-i"])
                .arg(&wav.0)
                .args(["-ac", "2", "-c:a", codec])
                .arg(&file.0)
                .status()
                .unwrap();
            assert!(status.success());
            let pcm = read_live_audio(&file.0, 125.0, Some(375.0), None, &|| false).unwrap();
            assert_eq!((pcm.sample_rate, pcm.channels), (48_000, 2));
            assert_eq!(pcm.samples.len(), 24_000, "{extension}");
            assert!((pcm.start_ms - 125.0).abs() < 0.021);
        }
        let video = Fixture(wav.0.with_extension("mp4"));
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=size=64x64:rate=10:duration=1",
                "-c:v",
                "mpeg4",
                "-an",
            ])
            .arg(&video.0)
            .status()
            .unwrap();
        assert!(status.success());
        let err = read_live_audio(&video.0, 0.0, Some(100.0), None, &|| false)
            .err()
            .unwrap();
        assert!(err.downcast_ref::<NoAudioStream>().is_some(), "{err:#}");
        let av = Fixture(wav.0.with_extension("mov"));
        let status = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-i"])
            .arg(&video.0)
            .arg("-i")
            .arg(&wav.0)
            .args(["-map", "0:v", "-map", "1:a", "-c", "copy"])
            .arg(&av.0)
            .status()
            .unwrap();
        assert!(status.success());
        let pcm = read_live_audio(&av.0, 125.0, Some(375.0), None, &|| false).unwrap();
        assert_eq!(pcm.samples.len(), 12_000);
    }

    // FFmpeg is used only to generate an independent reference fixture here.
    // The reader under test still rejects the libav GStreamer plugin.
    #[test]
    #[ignore = "requires ffmpeg and an approved raw AAC decoder"]
    fn adts_aac_matches_reference() {
        let wav = wav();
        let aac = Fixture(wav.0.with_extension("aac"));
        let ffmpeg = std::env::var_os("OCTAVIUS_TEST_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let status = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-i"])
            .arg(&wav.0)
            .args(["-ar", "32000", "-c:a", "aac", "-f", "adts"])
            .arg(&aac.0)
            .status()
            .unwrap();
        assert!(status.success());
        let reference = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&aac.0)
            .args(["-f", "f32le", "-acodec", "pcm_f32le", "-"])
            .output()
            .unwrap();
        assert!(reference.status.success());
        let samples: Vec<f32> = reference
            .stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let pcm = read_live_audio(&aac.0, 125.0, Some(375.0), None, &|| false).unwrap();
        assert_eq!(
            (pcm.sample_rate, pcm.channels, pcm.samples.len()),
            (32_000, 1, 8000)
        );
        let rms = (pcm
            .samples
            .iter()
            .zip(&samples[4000..12000])
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>()
            / 8000.0)
            .sqrt();
        assert!(rms < 0.003, "ADTS RMS difference {rms}");
    }

    #[test]
    #[ignore = "requires ffmpeg and an approved AAC decoder"]
    fn aac_seek_matches_priming_aware_reference() {
        let wav = wav();
        let aac = Fixture(wav.0.with_extension("m4a"));
        let ffmpeg = std::env::var_os("OCTAVIUS_TEST_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let status = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-i"])
            .arg(&wav.0)
            .args(["-c:a", "aac", "-b:a", "192k"])
            .arg(&aac.0)
            .status()
            .unwrap();
        assert!(status.success());
        let reference = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&aac.0)
            .args(["-f", "f32le", "-acodec", "pcm_f32le", "-"])
            .output()
            .unwrap();
        assert!(reference.status.success());
        let samples: Vec<f32> = reference
            .stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let pcm = read_live_audio(&aac.0, 125.0, Some(375.0), None, &|| false).unwrap();
        assert_eq!((pcm.sample_rate, pcm.channels), (48_000, 1));
        assert!((pcm.start_ms - 125.0).abs() < 0.021);
        assert_eq!(pcm.samples.len(), 12_000);
        let error = pcm
            .samples
            .iter()
            .zip(&samples[6000..18000])
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>()
            / 12_000.0;
        assert!(error.sqrt() < 0.003, "AAC RMS difference {}", error.sqrt());
    }
}
