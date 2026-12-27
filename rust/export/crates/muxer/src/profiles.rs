//! The codec x container x pixel-format rulebook for export.
//!
//! # Why this module exists
//!
//! Export used to hardcode `libx264 -pix_fmt yuv420p -c:a aac -f mp4` in four
//! places. `ExportSettings` already carried a `codec` and a `container` field,
//! and nothing read them: the two enums had three and two variants and the
//! muxer ignored both. So the wire contract promised a choice the writer did not
//! honour.
//!
//! This module is where that choice becomes real. It answers three questions,
//! and answers them *before* any process is spawned:
//!
//! 1. **Is this pairing legal?** ProRes does not fit MP4. VP9 does not fit MOV.
//!    DNx does not fit WebM. WebM does not take AAC.
//! 2. **What pixel format does it imply?** ProRes 4444 is `yuva444p10le` with an
//!    alpha channel; H.264 in a delivery container is `yuv420p` with none.
//!    Choosing the wrong one either loses alpha or fails to encode.
//! 3. **What exact ffmpeg arguments does it take?** One table, read by all mux
//!    paths, so they cannot drift apart again.
//!
//! # The rule
//!
//! An illegal pairing is a **user error reported in a sentence**, never a raw
//! ffmpeg stderr dump. `MuxProfile::validate` exists for that.
//!
//! # Colour depth note
//!
//! `Quality` maps to constant-quality factors for the lossy encoders and is
//! ignored by the intra-frame ones. ProRes and DNx are intra-frame codecs:
//! "quality" is expressed by *profile*, not by bitrate, and every profile here
//! is a fixed ffmpeg `-profile:v`. That is why `Quality` has no effect on them
//! and why they are not interchangeable with a CRF number.

use crate::rate_control::{quality_scale, EncodeOptions, RateControlError};
use ner_protocol::messages::{AudioCodec, ColorRange, Container, Quality, VideoCodec};
use std::fmt;

/// One fully-resolved, legal export target.
///
/// Build it with `MuxProfile::new` (which validates) rather than by
/// constructing the fields, so an illegal combination cannot exist.
#[derive(Debug, Clone, PartialEq)]
pub struct MuxProfile {
    pub container: Container,
    pub video: VideoCodec,
    pub audio: AudioCodec,
    pub quality: Quality,
    pub color_range: ColorRange,
    /// Advanced options from the canonical config. Default is the historical
    /// behaviour, so every pre-existing constructor stays byte-compatible.
    pub options: EncodeOptions,
}

/// Why a pairing was refused, in a form fit to show a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncompatibleFormat {
    pub container: Container,
    pub video: VideoCodec,
    pub reason: String,
}

impl fmt::Display for IncompatibleFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} cannot contain {}: {}",
            self.container.label(),
            self.video.label(),
            self.reason
        )
    }
}

impl std::error::Error for IncompatibleFormat {}

/// Bit depth for PCM audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBitDepth {
    S16,
    S24,
    S32,
}

/// What a codec implies about the picture: pixel format, alpha, and whether it
/// is intra-frame (where "quality" is a profile rather than a rate factor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoTraits {
    /// ffmpeg `-pix_fmt` value.
    pub pixel_format: &'static str,
    /// Whether the format carries an alpha channel.
    pub alpha: bool,
    /// Intra-frame / lossless-ish: `Quality` does not apply.
    pub intra_frame: bool,
    /// Whether the encoder preserves the alpha the renderer produced.
    pub keeps_alpha: bool,
}

/// The container's own rules: its ffmpeg `-f` name, file extension, and whether
/// it can hold audio at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerTraits {
    /// ffmpeg `-f` value, or `None` for a container this build cannot write.
    pub ffmpeg_format: Option<&'static str>,
    /// Default file extension, or the directory suffix for a sequence.
    pub extension: &'static str,
    /// Whether this container can carry an audio track.
    pub carries_audio: bool,
    /// Whether the container is a directory of pictures.
    pub sequence: bool,
}

// --- Codec to traits ---

/// Pixel format, alpha and intra-frame-ness for every supported video codec.
///
/// The alpha entries are the ones that matter most and are easiest to get wrong:
/// the renderer emits straight (un-premultiplied) alpha, and only
/// `yuva444p10le` and `rgba` survive the round trip intact. Encoding an
/// alpha-carrying timeline to `yuv420p` silently throws the alpha away, which
/// looks like a broken rotoscope or a black matte rather than a codec error.
pub fn video_traits(codec: VideoCodec) -> Option<VideoTraits> {
    use VideoTraits as T;
    Some(match codec {
        // Distribution
        VideoCodec::H264 => T {
            pixel_format: "yuv420p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::H265 => T {
            pixel_format: "yuv420p10le",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Av1 => T {
            pixel_format: "yuv420p10le",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Vp9 => T {
            pixel_format: "yuv420p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Vp8 => T {
            pixel_format: "yuv420p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },

        // ProRes: intra-frame, profile-addressed
        VideoCodec::Prores422 => T {
            pixel_format: "yuv422p10le",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::Prores422Lt => T {
            pixel_format: "yuv422p10le",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::Prores422Hq => T {
            pixel_format: "yuv422p10le",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::Prores4444 => T {
            pixel_format: "yuva444p10le",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },
        VideoCodec::Prores4444Xq => T {
            pixel_format: "yuva444p10le",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },
        VideoCodec::ProresRaw => T {
            pixel_format: "rgba",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },

        // DNx: intra-frame, mezzanine-grade
        VideoCodec::DnxHd => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::DnxHr => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::DnxHrLb => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },

        // Broadcast / legacy
        VideoCodec::Mpeg2 => T {
            pixel_format: "yuv420p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Mpeg4 => T {
            pixel_format: "yuv420p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Jpeg2000 => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Cineform => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::Huffyuv => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::Utvideo => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: true,
            keeps_alpha: false,
        },
        VideoCodec::Uncompressed => T {
            pixel_format: "yuv422p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },

        // Image sequences
        VideoCodec::Png => T {
            pixel_format: "rgba",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },
        VideoCodec::Exr => T {
            pixel_format: "rgba",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },
        VideoCodec::Dpx => T {
            pixel_format: "rgba",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },
        VideoCodec::Jpeg => T {
            pixel_format: "yuvj420p",
            alpha: false,
            intra_frame: false,
            keeps_alpha: false,
        },
        VideoCodec::Targa => T {
            pixel_format: "rgba",
            alpha: true,
            intra_frame: true,
            keeps_alpha: true,
        },

        VideoCodec::Unknown => return None,
    })
}

/// Containers a codec may legally be written into.
///
/// This is the rulebook. It exists because these pairings are not stylistic
/// preferences; they are what the formats actually permit:
///
/// - **ProRes is MOV-only.** Apple defined it inside QuickTime; writing
///   `prores_ks` into MP4 or MKV produces a file that decodes on our machine
///   and in nothing else.
/// - **DNx is MOV or MXF.** It is a broadcast mezzanine format and lives in
///   exactly those two.
/// - **VP9/VP8 are WebM or Matroska.** WebM is a Matroska profile restricted to
///   those codecs plus Vorbis/Opus, so H.264 in WebM is not a container that
///   "prefers" the codec; it is a file no conforming player will open.
/// - **AV1** is legal in MP4, Matroska and WebM.
/// - **Image sequences are their own output kind** and pair only with the
///   matching still codec, because a "PNG sequence" that contains H.264 is not a
///   thing.
const CODEC_CONTAINERS: &[(VideoCodec, &[Container])] = &[
    (
        VideoCodec::H264,
        &[
            Container::Mp4,
            Container::Mov,
            Container::Mkv,
            Container::Mxf,
            Container::MpegTs,
            Container::Avi,
            Container::Mpeg2,
            Container::Flv,
            Container::Ogg,
        ],
    ),
    (
        VideoCodec::H265,
        &[
            Container::Mp4,
            Container::Mov,
            Container::Mkv,
            Container::Mxf,
            Container::MpegTs,
        ],
    ),
    (
        VideoCodec::Av1,
        &[Container::Mp4, Container::Mkv, Container::Webm],
    ),
    (
        VideoCodec::Vp9,
        &[Container::Webm, Container::Mkv, Container::Mp4],
    ),
    (VideoCodec::Vp8, &[Container::Webm, Container::Mkv]),
    (VideoCodec::Prores422, &[Container::Mov]),
    (VideoCodec::Prores422Lt, &[Container::Mov]),
    (VideoCodec::Prores422Hq, &[Container::Mov]),
    (VideoCodec::Prores4444, &[Container::Mov]),
    (VideoCodec::Prores4444Xq, &[Container::Mov]),
    (VideoCodec::ProresRaw, &[Container::Mov]),
    (VideoCodec::DnxHd, &[Container::Mov, Container::Mxf]),
    (VideoCodec::DnxHr, &[Container::Mov, Container::Mxf]),
    (VideoCodec::DnxHrLb, &[Container::Mov, Container::Mxf]),
    (
        VideoCodec::Mpeg2,
        &[
            Container::Mpeg2,
            Container::MpegTs,
            Container::Mkv,
            Container::Mov,
        ],
    ),
    // MPEG-4 Part 2 is a DivX-era codec. ffmpeg will happily mux it into an MP4,
    // but a file named `.mp4` that is actually MPEG-4 Part 2 confuses every player
    // and every NLE, so MP4 is deliberately NOT in this list. It belongs in AVI,
    // which is where a Part 2 stream is expected.
    (
        VideoCodec::Mpeg4,
        &[Container::Avi, Container::Mov, Container::Mkv],
    ),
    (
        VideoCodec::Jpeg2000,
        &[Container::Mxf, Container::Mov, Container::Mkv],
    ),
    (
        VideoCodec::Cineform,
        &[Container::Mov, Container::Mxf, Container::Avi],
    ),
    (VideoCodec::Huffyuv, &[Container::Avi, Container::Mov]),
    (
        VideoCodec::Utvideo,
        &[Container::Mov, Container::Mkv, Container::Avi],
    ),
    (
        VideoCodec::Uncompressed,
        &[Container::Avi, Container::Mov, Container::Mkv],
    ),
    (VideoCodec::Png, &[Container::PngSequence]),
    (VideoCodec::Exr, &[Container::ExrSequence]),
    (VideoCodec::Dpx, &[Container::DpxSequence]),
    (VideoCodec::Jpeg, &[Container::JpegSequence]),
    (VideoCodec::Targa, &[Container::TargaSequence]),
];

/// The containers a codec may be written into, or `None` for an unknown codec.
pub fn containers_for(codec: VideoCodec) -> Option<&'static [Container]> {
    CODEC_CONTAINERS
        .iter()
        .find(|(c, _)| *c == codec)
        .map(|(_, list)| *list)
}

// --- Container to traits ---

/// `-f` name, file extension and audio capability for every container.
pub fn container_traits(container: Container) -> ContainerTraits {
    use ContainerTraits as T;
    match container {
        Container::Mp4 => T {
            ffmpeg_format: Some("mp4"),
            extension: "mp4",
            carries_audio: true,
            sequence: false,
        },
        Container::Mov => T {
            ffmpeg_format: Some("mov"),
            extension: "mov",
            carries_audio: true,
            sequence: false,
        },
        Container::Mxf => T {
            ffmpeg_format: Some("mxf"),
            extension: "mxf",
            carries_audio: true,
            sequence: false,
        },
        Container::Mkv => T {
            ffmpeg_format: Some("matroska"),
            extension: "mkv",
            carries_audio: true,
            sequence: false,
        },
        Container::Avi => T {
            ffmpeg_format: Some("avi"),
            extension: "avi",
            carries_audio: true,
            sequence: false,
        },
        Container::Webm => T {
            ffmpeg_format: Some("webm"),
            extension: "webm",
            carries_audio: true,
            sequence: false,
        },
        Container::Flv => T {
            ffmpeg_format: Some("flv"),
            extension: "flv",
            carries_audio: true,
            sequence: false,
        },
        Container::MpegTs => T {
            ffmpeg_format: Some("mpegts"),
            extension: "ts",
            carries_audio: true,
            sequence: false,
        },
        Container::Ogg => T {
            ffmpeg_format: Some("ogg"),
            extension: "ogv",
            carries_audio: true,
            sequence: false,
        },
        Container::Mpeg2 => T {
            ffmpeg_format: Some("mpeg"),
            extension: "mpg",
            carries_audio: true,
            sequence: false,
        },

        Container::PngSequence => T {
            ffmpeg_format: Some("image2"),
            extension: "png",
            carries_audio: false,
            sequence: true,
        },
        Container::ExrSequence => T {
            ffmpeg_format: Some("image2"),
            extension: "exr",
            carries_audio: false,
            sequence: true,
        },
        Container::DpxSequence => T {
            ffmpeg_format: Some("image2"),
            extension: "dpx",
            carries_audio: false,
            sequence: true,
        },
        Container::JpegSequence => T {
            ffmpeg_format: Some("image2"),
            extension: "jpg",
            carries_audio: false,
            sequence: true,
        },
        Container::TargaSequence => T {
            ffmpeg_format: Some("image2"),
            extension: "tga",
            carries_audio: false,
            sequence: true,
        },

        Container::Unknown => T {
            ffmpeg_format: None,
            extension: "bin",
            carries_audio: false,
            sequence: false,
        },
    }
}

// --- Encoders ---

/// Every encoder that can produce a given codec, best first.
///
/// The first entry is what `MuxProfile::video_encoder` returns. The rest exist
/// so the muxer can fall back when the local ffmpeg lacks the preferred one --
/// the difference between "AV1 is supported" and "AV1 is supported if you happen
/// to have libsvtav1".
pub fn preferred_encoders(codec: VideoCodec) -> &'static [&'static str] {
    match codec {
        VideoCodec::H264 => &["libx264", "h264_nvenc", "h264_qsv", "h264_amf"],
        VideoCodec::H265 => &["libx265", "hevc_nvenc", "hevc_qsv", "hevc_amf"],
        // libsvtav1 is roughly twenty times faster than libaom; libaom is in
        // essentially every build; the hardware encoders need the hardware.
        VideoCodec::Av1 => &["libsvtav1", "libaom-av1", "av1_nvenc", "av1_qsv", "av1_amf"],
        VideoCodec::Vp9 => &["libvpx-vp9", "vp9_qsv", "vp9_vaapi"],
        VideoCodec::Vp8 => &["libvpx", "vp8_vaapi"],
        VideoCodec::Prores422
        | VideoCodec::Prores422Lt
        | VideoCodec::Prores422Hq
        | VideoCodec::Prores4444
        | VideoCodec::Prores4444Xq
        | VideoCodec::ProresRaw => &["prores_ks", "prores_aw"],
        // DNxHR is a profile of the dnxhd encoder, not an encoder of its own.
        VideoCodec::DnxHd | VideoCodec::DnxHr | VideoCodec::DnxHrLb => &["dnxhd"],
        VideoCodec::Mpeg2 => &["mpeg2video"],
        VideoCodec::Mpeg4 => &["mpeg4"],
        VideoCodec::Jpeg2000 => &["mjpeg2000", "jpeg2000"],
        VideoCodec::Cineform => &["cfhd"],
        VideoCodec::Huffyuv => &["huffyuv"],
        VideoCodec::Utvideo => &["utvideo"],
        VideoCodec::Uncompressed => &["rawvideo"],
        VideoCodec::Png => &["png"],
        VideoCodec::Exr => &["exr"],
        VideoCodec::Dpx => &["dpx"],
        VideoCodec::Jpeg => &["mjpeg"],
        VideoCodec::Targa => &["targa"],
        VideoCodec::Unknown => &[],
    }
}

/// Encoder names the local ffmpeg actually has, probed once per process.
///
/// Without this the muxer either hardcodes an encoder name that may be absent,
/// turning a working format into an "Unknown encoder" failure, or retries a
/// failed export several times trying alternatives. An empty set means "the
/// probe failed", which callers must treat as "use the preferred name" rather
/// than as "nothing is available".
pub fn available_encoders() -> &'static std::collections::HashSet<String> {
    use std::sync::OnceLock;
    static CACHE: OnceLock<std::collections::HashSet<String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let Ok(ffmpeg) = ner_decoder::find_ffmpeg() else {
            return Default::default();
        };
        let Ok(output) = std::process::Command::new(ffmpeg)
            .arg("-hide_banner")
            .arg("-encoders")
            .output()
        else {
            return Default::default();
        };
        // ffmpeg prints one line per encoder, e.g.
        //   ` V....D libsvtav1           libsvtav1 AV1 encoder (codec av1)`
        // so the second whitespace-separated token is the name.
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let flags = parts.next()?;
                // Only video encoder rows: the flag field starts with 'V'.
                flags.starts_with('V').then(|| parts.next())?
            })
            .map(|name| name.to_string())
            .collect()
    })
}

/// Pick the encoder for a codec that this ffmpeg build actually has.
///
/// Walks [`preferred_encoders`] in order and returns the first entry the local
/// build has. This keeps the default export identical on every machine: the
/// first entry of the preference list is the encoder whose option semantics
/// (`-crf`, `-preset`) the argument builder assumes, so a hardware encoder
/// must never be silently substituted -- h264_nvenc rejects `-preset ultrafast`
/// outright, which turned every default H.264 export on an NVIDIA machine into
/// a failed export. An empty probe means "use the preferred name" rather than
/// as "nothing is available".
pub fn resolve_encoder(codec: VideoCodec) -> Option<&'static str> {
    let available = available_encoders();
    let candidates = preferred_encoders(codec);
    if available.is_empty() {
        return candidates.first().copied();
    }
    candidates
        .iter()
        .find(|name| available.iter().any(|a| a == *name))
        .copied()
}

// --- Audio ---

/// The single audio-encoder table. Both `MuxProfile::audio_encoder` and the
/// capability snapshot read it, so the menu can never name an encoder the
/// writer does not use.
pub fn audio_encoder_for(codec: AudioCodec) -> Option<&'static str> {
    Some(match codec {
        AudioCodec::None | AudioCodec::Unknown => return None,
        AudioCodec::Aac => "aac",
        AudioCodec::Mp3 => "libmp3lame",
        AudioCodec::Pcm => "pcm_s16le",
        AudioCodec::Flac => "flac",
        AudioCodec::Opus => "libopus",
        AudioCodec::Vorbis => "libvorbis",
        AudioCodec::Ac3 => "ac3",
        AudioCodec::Eac3 => "eac3",
        AudioCodec::Alac => "alac",
    })
}

/// The audio codecs a container accepts.
///
/// The restrictions are the container's own, not ffmpeg's: WebM is defined to
/// carry only Vorbis and Opus, so an AAC track in a WebM produces a file that
/// will not play in a browser.
///
/// `AudioCodec::None` is in EVERY list. Silence fits anywhere, and a rulebook
/// that refuses "no audio" in MOV makes a video-only export impossible, which
/// is the one export everyone wants when there is no sound to carry.
pub fn audio_allowed_in(container: Container) -> &'static [AudioCodec] {
    use AudioCodec as A;
    match container {
        Container::Webm => &[A::Opus, A::Vorbis, A::None],
        Container::Mp4 | Container::Mpeg2 | Container::MpegTs => {
            &[A::Aac, A::Mp3, A::Pcm, A::Ac3, A::Eac3, A::Alac, A::None]
        }
        Container::Mov => &[A::Pcm, A::Aac, A::Alac, A::Flac, A::Mp3, A::Ac3, A::None],
        // Pro and broadcast containers want uncompressed or lightly
        // compressed audio so nothing is lost between systems.
        //
        // MXF takes PCM ONLY. This was AAC here until a real encode refused
        // it: ffmpeg's MXF muxer routes the audio through a `pcm_rechunk`
        // bitstream filter that accepts PCM sample formats and nothing else.
        // XF-AVC and XDCAM are PCM/A-law/mu-law formats; AAC is not one of them.
        Container::Mxf => &[A::Pcm, A::None],
        Container::Mkv | Container::Ogg => &[
            A::Opus,
            A::Vorbis,
            A::Aac,
            A::Mp3,
            A::Flac,
            A::Pcm,
            A::Ac3,
            A::None,
        ],
        Container::Avi => &[A::Mp3, A::Aac, A::Pcm, A::Ac3, A::None],
        Container::Flv => &[A::Aac, A::Mp3, A::None],
        // A picture sequence has no audio track to carry, so `None` is the only
        // legal answer -- which is exactly the point of listing it alone.
        _ => &[A::None],
    }
}

/// The audio codec to use when the caller did not express a preference.
///
/// `AudioCodec::default()` is AAC for backwards compatibility with clients
/// predating the field, and AAC is not legal in WebM, so WebM resolves to Opus
/// here rather than failing.
pub fn default_audio_for(container: Container) -> AudioCodec {
    let allowed = audio_allowed_in(container);
    if allowed.contains(&AudioCodec::Aac) {
        AudioCodec::Aac
    } else if allowed.contains(&AudioCodec::Opus) {
        AudioCodec::Opus
    } else {
        *allowed.first().unwrap_or(&AudioCodec::None)
    }
}

// --- Labels ---

/// Human-facing presentation for the three wire enums.
///
/// A trait rather than inherent `impl` blocks: these types live in
/// `ner-protocol`, and the orphan rule forbids inherent methods on a type
/// another crate defines. Behaviour still belongs beside the rulebook, and a
/// trait keeps call sites reading `codec.label()` instead of
/// `video_label(codec)`.
pub trait FormatLabels: Sized + Copy {
    /// The name a user sees in a menu.
    fn label(self) -> &'static str;
    /// Every variant, for building a menu without a second list to maintain.
    fn all() -> &'static [Self];
    /// Whether this preserves the alpha channel the renderer produced.
    ///
    /// False by default, so a new codec is conservative until someone states
    /// otherwise. Getting this wrong is how an alpha timeline silently loses its
    /// alpha and the user sees a broken matte instead of an error.
    fn keeps_alpha(self) -> bool {
        false
    }
    /// Whether this carries an alpha channel at all.
    fn has_alpha(self) -> bool {
        false
    }
}

impl FormatLabels for VideoCodec {
    fn label(self) -> &'static str {
        match self {
            VideoCodec::H264 => "H.264 / AVC",
            VideoCodec::H265 => "H.265 / HEVC",
            VideoCodec::Av1 => "AV1",
            VideoCodec::Vp9 => "VP9",
            VideoCodec::Vp8 => "VP8",
            VideoCodec::Prores422 => "Apple ProRes 422",
            VideoCodec::Prores422Lt => "Apple ProRes 422 LT",
            VideoCodec::Prores422Hq => "Apple ProRes 422 HQ",
            VideoCodec::Prores4444 => "Apple ProRes 4444 (with alpha)",
            VideoCodec::Prores4444Xq => "Apple ProRes 4444 XQ (with alpha)",
            VideoCodec::ProresRaw => "Apple ProRes RAW (with alpha)",
            VideoCodec::DnxHd => "Avid DNxHD",
            VideoCodec::DnxHr => "Avid DNxHR",
            VideoCodec::DnxHrLb => "Avid DNxHR LB",
            VideoCodec::Mpeg2 => "MPEG-2",
            VideoCodec::Mpeg4 => "MPEG-4 Part 2",
            VideoCodec::Jpeg2000 => "JPEG 2000",
            VideoCodec::Cineform => "GoPro CineForm",
            VideoCodec::Huffyuv => "HuffYUV",
            VideoCodec::Utvideo => "UT Video",
            VideoCodec::Uncompressed => "Uncompressed",
            VideoCodec::Png => "PNG",
            VideoCodec::Exr => "OpenEXR",
            VideoCodec::Dpx => "DPX",
            VideoCodec::Jpeg => "JPEG",
            VideoCodec::Targa => "Targa",
            VideoCodec::Unknown => "unknown codec",
        }
    }

    fn keeps_alpha(self) -> bool {
        video_traits(self).map(|t| t.keeps_alpha).unwrap_or(false)
    }

    fn has_alpha(self) -> bool {
        video_traits(self).map(|t| t.alpha).unwrap_or(false)
    }

    fn all() -> &'static [Self] {
        &[
            VideoCodec::H264,
            VideoCodec::H265,
            VideoCodec::Av1,
            VideoCodec::Vp9,
            VideoCodec::Vp8,
            VideoCodec::Prores422,
            VideoCodec::Prores422Lt,
            VideoCodec::Prores422Hq,
            VideoCodec::Prores4444,
            VideoCodec::Prores4444Xq,
            VideoCodec::ProresRaw,
            VideoCodec::DnxHd,
            VideoCodec::DnxHr,
            VideoCodec::DnxHrLb,
            VideoCodec::Mpeg2,
            VideoCodec::Mpeg4,
            VideoCodec::Jpeg2000,
            VideoCodec::Cineform,
            VideoCodec::Huffyuv,
            VideoCodec::Utvideo,
            VideoCodec::Uncompressed,
            VideoCodec::Png,
            VideoCodec::Exr,
            VideoCodec::Dpx,
            VideoCodec::Jpeg,
            VideoCodec::Targa,
            VideoCodec::Unknown,
        ]
    }
}

impl FormatLabels for Container {
    fn label(self) -> &'static str {
        match self {
            Container::Mp4 => "MP4",
            Container::Mov => "QuickTime MOV",
            Container::Mxf => "MXF",
            Container::Mkv => "Matroska MKV",
            Container::Avi => "AVI",
            Container::Webm => "WebM",
            Container::Flv => "FLV",
            Container::MpegTs => "MPEG-TS",
            Container::Ogg => "Ogg",
            Container::Mpeg2 => "MPEG Program Stream",
            Container::PngSequence => "PNG sequence",
            Container::ExrSequence => "OpenEXR sequence",
            Container::DpxSequence => "DPX sequence",
            Container::JpegSequence => "JPEG sequence",
            Container::TargaSequence => "Targa sequence",
            Container::Unknown => "unknown container",
        }
    }

    fn all() -> &'static [Self] {
        &[
            Container::Mp4,
            Container::Mov,
            Container::Mxf,
            Container::Mkv,
            Container::Avi,
            Container::Webm,
            Container::Flv,
            Container::MpegTs,
            Container::Ogg,
            Container::Mpeg2,
            Container::PngSequence,
            Container::ExrSequence,
            Container::DpxSequence,
            Container::JpegSequence,
            Container::TargaSequence,
            Container::Unknown,
        ]
    }
}

impl FormatLabels for AudioCodec {
    fn label(self) -> &'static str {
        match self {
            AudioCodec::None => "No audio",
            AudioCodec::Aac => "AAC",
            AudioCodec::Mp3 => "MP3",
            AudioCodec::Pcm => "PCM (uncompressed)",
            AudioCodec::Flac => "FLAC",
            AudioCodec::Opus => "Opus",
            AudioCodec::Vorbis => "Vorbis",
            AudioCodec::Ac3 => "Dolby AC-3",
            AudioCodec::Eac3 => "Dolby E-AC-3",
            AudioCodec::Alac => "Apple Lossless (ALAC)",
            AudioCodec::Unknown => "unknown audio codec",
        }
    }

    fn all() -> &'static [Self] {
        &[
            AudioCodec::Aac,
            AudioCodec::Mp3,
            AudioCodec::Pcm,
            AudioCodec::Flac,
            AudioCodec::Opus,
            AudioCodec::Vorbis,
            AudioCodec::Ac3,
            AudioCodec::Eac3,
            AudioCodec::Alac,
            AudioCodec::None,
        ]
    }
}

// --- Profile ---

// --- Catalogue dump ---

/// The whole rulebook as JSON.
///
/// The rulebook exists in two places: here, where it is authoritative, and in
/// `apps/editor-ui/.../export-formats.ts`, where it drives a menu. Two copies of
/// a table drift, and the drift is invisible until a user picks a combination
/// that one side allows and the other refuses.
///
/// This function is the tie-breaker. It emits the tables as data, and a test in
/// each language compares its own copy against the same artefact — so a format
/// added on one side without the other fails CI in both languages rather than
/// producing a menu entry that fails at export time.
pub fn catalogue_json() -> String {
    let mut out = String::from("{\n");
    out.push_str("  \"containers\": {\n");
    let containers: Vec<Container> = Container::all().to_vec();
    for (i, c) in containers
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != Container::Unknown)
    {
        out.push_str(&format!(
            "    {:?}: {{ \"label\": {:?}, \"extension\": {:?}, \"audio\": [",
            wire_container(*c),
            c.label(),
            container_traits(*c).extension
        ));
        for (j, a) in audio_allowed_in(*c).iter().enumerate() {
            if j > 0 {
                out.push_str(", ");
            }
            out.push_str(&format!("{:?}", wire_audio(*a)));
        }
        out.push_str("] }");
        if i + 1 < containers.len() - 1 {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  },\n  \"codecs\": {\n");
    let codecs: Vec<VideoCodec> = VideoCodec::all().to_vec();
    let named_codecs = codecs.iter().filter(|c| **c != VideoCodec::Unknown).count();
    let mut written = 0usize;
    for c in codecs.iter().filter(|c| **c != VideoCodec::Unknown) {
        written += 1;
        out.push_str(&format!(
            "    {:?}: {{ \"label\": {:?}, \"keeps_alpha\": {}, \"standard_geometry\": {}, \"containers\": [",
            wire_video(*c),
            c.label(),
            c.keeps_alpha(),
            matches!(
                c,
                VideoCodec::DnxHd | VideoCodec::DnxHr | VideoCodec::DnxHrLb
            ),
        ));
        for (j, container) in containers_for(*c).unwrap_or(&[]).iter().enumerate() {
            if j > 0 {
                out.push_str(", ");
            }
            out.push_str(&format!("{:?}", wire_container(*container)));
        }
        out.push_str("] }");
        if written < named_codecs {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  }\n}\n");
    out
}

/// The serde wire name for a container, which is what the UI sends.
pub fn wire_container(c: Container) -> &'static str {
    match c {
        Container::Mp4 => "mp4",
        Container::Mov => "mov",
        Container::Mxf => "mxf",
        Container::Mkv => "mkv",
        Container::Avi => "avi",
        Container::Webm => "webm",
        Container::Flv => "flv",
        Container::MpegTs => "mpegts",
        Container::Ogg => "ogg",
        Container::Mpeg2 => "mpeg2",
        Container::PngSequence => "pngsequence",
        Container::ExrSequence => "exrsequence",
        Container::DpxSequence => "dpxsequence",
        Container::JpegSequence => "jpegsequence",
        Container::TargaSequence => "targasequence",
        Container::Unknown => "unknown",
    }
}

/// The serde wire name for a video codec.
pub fn wire_video(c: VideoCodec) -> &'static str {
    match c {
        VideoCodec::H264 => "h264",
        VideoCodec::H265 => "h265",
        VideoCodec::Av1 => "av1",
        VideoCodec::Vp9 => "vp9",
        VideoCodec::Vp8 => "vp8",
        VideoCodec::Prores422 => "prores422",
        VideoCodec::Prores422Lt => "prores422_lt",
        VideoCodec::Prores422Hq => "prores422_hq",
        VideoCodec::Prores4444 => "prores4444",
        VideoCodec::Prores4444Xq => "prores4444_xq",
        VideoCodec::ProresRaw => "prores_raw",
        VideoCodec::DnxHd => "dnxhd",
        VideoCodec::DnxHr => "dnxhr",
        VideoCodec::DnxHrLb => "dnxhr_lb",
        VideoCodec::Mpeg2 => "mpeg2",
        VideoCodec::Mpeg4 => "mpeg4",
        VideoCodec::Jpeg2000 => "jpeg2000",
        VideoCodec::Cineform => "cineform",
        VideoCodec::Huffyuv => "huffyuv",
        VideoCodec::Utvideo => "utvideo",
        VideoCodec::Uncompressed => "uncompressed",
        VideoCodec::Png => "png",
        VideoCodec::Exr => "exr",
        VideoCodec::Dpx => "dpx",
        VideoCodec::Jpeg => "jpeg",
        VideoCodec::Targa => "targa",
        VideoCodec::Unknown => "unknown",
    }
}

/// The serde wire name for an audio codec.
pub fn wire_audio(a: AudioCodec) -> &'static str {
    match a {
        AudioCodec::None => "none",
        AudioCodec::Aac => "aac",
        AudioCodec::Mp3 => "mp3",
        AudioCodec::Pcm => "pcm",
        AudioCodec::Flac => "flac",
        AudioCodec::Opus => "opus",
        AudioCodec::Vorbis => "vorbis",
        AudioCodec::Ac3 => "ac3",
        AudioCodec::Eac3 => "eac3",
        AudioCodec::Alac => "alac",
        AudioCodec::Unknown => "unknown",
    }
}

impl MuxProfile {
    /// Build a validated profile, resolving the audio codec against the
    /// container.
    ///
    /// Returns a sentence naming the container, the codec, and why they do not
    /// go together.
    pub fn new(
        container: Container,
        video: VideoCodec,
        audio: AudioCodec,
        quality: Quality,
        color_range: ColorRange,
    ) -> Result<Self, IncompatibleFormat> {
        let profile = Self {
            container,
            video,
            // An unspecified audio codec means "whatever this container wants",
            // which is what keeps every pre-existing client working.
            audio: if audio == AudioCodec::Unknown {
                default_audio_for(container)
            } else {
                audio
            },
            quality,
            color_range,
            options: EncodeOptions::default(),
        };
        profile.validate()?;
        Ok(profile)
    }

    /// Build from an `ExportSettings`, applying the same audio resolution.
    pub fn from_settings(
        settings: &ner_protocol::messages::ExportSettings,
    ) -> Result<Self, IncompatibleFormat> {
        Self::new(
            settings.container,
            settings.codec,
            settings.audio,
            settings.quality,
            settings.color_range,
        )
    }

    /// Attach the advanced options from the canonical config and validate
    /// them against the resolved encoder. An unsupported rate-control mode is
    /// refused here, before any ffmpeg process starts.
    pub fn with_options(
        mut self,
        mut options: EncodeOptions,
    ) -> Result<Self, RateControlError> {
        if matches!(self.video, VideoCodec::H264 | VideoCodec::H265) {
            options.profile = options.profile.map(|profile| profile.to_ascii_lowercase());
        }
        self.options = options;
        self.validate_options()?;
        Ok(self)
    }

    /// Check that every requested option can be honoured by this codec.
    pub fn validate_options(&self) -> Result<(), RateControlError> {
        let encoder = self.video_encoder().unwrap_or_default();
        self.options.validate_codec_options(self.video)?;
        self.options.rate_args(self.video, encoder).map(|_| ())
    }

    /// Return the same profile with a different colour range.
    ///
    /// Colour range never affects whether a pairing is legal, so this cannot
    /// fail and does not re-validate.
    pub fn with_color_range(&self, range: ColorRange) -> MuxProfile {
        MuxProfile {
            color_range: range,
            ..self.clone()
        }
    }

    /// Reject an illegal pairing, in words a user can act on.
    pub fn validate(&self) -> Result<(), IncompatibleFormat> {
        let reject = |reason: String| {
            Err(IncompatibleFormat {
                container: self.container,
                video: self.video,
                reason,
            })
        };

        let Some(allowed) = containers_for(self.video) else {
            return reject("this build does not know that codec.".into());
        };
        if !allowed.contains(&self.container) {
            let options: Vec<&str> = allowed.iter().map(|c| c.label()).collect();
            return reject(format!(
                "{} is only valid inside {}. Pick one of those, or choose a different codec.",
                self.video.label(),
                options.join(", ")
            ));
        }

        // A picture sequence is one picture per frame, so an audio track has
        // nowhere to go. Silently dropping the audio would lose a mix the user
        // spent time on.
        if self.container.is_sequence() && self.audio != AudioCodec::None {
            return reject(
                "a picture sequence carries no audio track. Export without audio, or export a container instead."
                    .into(),
            );
        }

        let allowed_audio = audio_allowed_in(self.container);
        if !allowed_audio.contains(&self.audio) {
            let options: Vec<&str> = allowed_audio.iter().map(|a| a.label()).collect();
            return reject(format!(
                "{} does not accept {}. It takes {}.",
                self.container.label(),
                self.audio.label(),
                options.join(", ")
            ));
        }

        Ok(())
    }

    pub fn video_traits(&self) -> Option<VideoTraits> {
        video_traits(self.video)
    }

    pub fn container_traits(&self) -> ContainerTraits {
        container_traits(self.container)
    }

    /// Whether the output is a directory of pictures.
    pub fn is_sequence(&self) -> bool {
        self.container.is_sequence()
    }

    /// ffmpeg `-f` value.
    pub fn ffmpeg_format(&self) -> Option<&'static str> {
        self.container_traits().ffmpeg_format
    }

    /// Default file extension.
    pub fn extension(&self) -> &'static str {
        self.container_traits().extension
    }

    /// Whether an audio track will be written.
    pub fn has_audio(&self) -> bool {
        self.audio != AudioCodec::None && !self.container.is_sequence()
    }

    /// A one-line human summary, for the export log and the UI.
    pub fn describe(&self) -> String {
        let mut s = format!("{} in {}", self.video.label(), self.container.label());
        if self.has_audio() {
            s.push_str(&format!(", {}", self.audio.label()));
        } else {
            s.push_str(", no audio");
        }
        s
    }

    // ---- ffmpeg argument construction ----
    //
    // One place builds these, so the mux paths cannot drift apart again.

    /// The `-c:v` encoder name, preferring one this ffmpeg build actually has.
    pub fn video_encoder(&self) -> Option<&'static str> {
        resolve_encoder(self.video)
    }

    /// Every encoder name that can produce this codec, best first.
    pub fn preferred_encoders(&self) -> &'static [&'static str] {
        preferred_encoders(self.video)
    }

    /// ffmpeg `-profile:v` for codecs addressed by profile rather than rate.
    ///
    /// `None` for codecs with no profiles, which is most of them; passing
    /// `-profile:v` to libx264 without a valid name is an error, so this must
    /// stay `None` rather than a guess.
    pub fn video_profile(&self) -> Option<&'static str> {
        Some(match self.video {
            VideoCodec::Prores422 => "0", // Proxy
            VideoCodec::Prores422Lt => "1",
            VideoCodec::Prores422Hq => "2",
            VideoCodec::Prores4444 => "4",
            VideoCodec::Prores4444Xq => "5",
            VideoCodec::ProresRaw => "4",
            // The HD profile is chosen by frame size, not named.
            VideoCodec::DnxHd => return None,
            VideoCodec::DnxHrLb => "dnxhr_lb",
            // There is no bare `dnxhr` profile in ffmpeg -- the valid names are
            // dnxhr_lb / dnxhr_sq / dnxhr_hq / dnxhr_hqx / dnxhr_444, and passing
            // "dnxhr" fails with "Undefined constant or missing '(' in 'dnxhr'".
            // "DNxHR" in a menu means the standard HQ profile.
            VideoCodec::DnxHr => "dnxhr_hq",
            _ => return None,
        })
    }

    /// Constant-quality factor for the rate-based encoders.
    ///
    /// `None` for intra-frame codecs, where quality is expressed by profile and
    /// a CRF number would be meaningless. `Quality` therefore has no effect on
    /// ProRes and DNx, and that is correct rather than a gap.
    pub fn quality_factor(&self) -> Option<&'static str> {
        let Some(traits) = self.video_traits() else {
            return None;
        };
        if traits.intra_frame {
            return None;
        }
        Some(match self.quality {
            Quality::Low => "30",
            Quality::Medium => "24",
            Quality::High => "18",
            Quality::Ultra => "14",
        })
    }

    /// x264/x265 speed preset. Only those two encoders take one.
    ///
    /// `ultrafast` because that is what the interactive export path has always
    /// used, and quality is carried by the CRF factor rather than by the preset.
    /// Changing it would make every export slower and change the output bytes
    /// for no requested benefit; that belongs in its own decision, not in a
    /// format-matrix refactor.
    pub fn speed_preset(&self) -> Option<&'static str> {
        match self.video {
            VideoCodec::H264 => Some("ultrafast"),
            VideoCodec::H265 => Some("ultrafast"),
            _ => None,
        }
    }

    /// Extra encoder-specific arguments.
    ///
    /// These are the arguments whose VALIDITY depends on which encoder was
    /// actually resolved, which is why they are computed here rather than being
    /// a fixed list: `-preset 8` means "very fast" to libsvtav1 and "almost
    /// unusable" to libaom-av1, and `-deadline/-cpu-used` mean nothing to a
    /// hardware encoder that is not present.
    pub fn video_extra_args(&self) -> Vec<String> {
        let mut out = Vec::new();
        let encoder = self.video_encoder().unwrap_or_default();

        // 16-bit alpha needs telling explicitly; ProRes otherwise guesses 8.
        if matches!(
            self.video,
            VideoCodec::Prores4444 | VideoCodec::Prores4444Xq
        ) {
            out.push("-alpha_bits".into());
            out.push("16".into());
        }
        // A picture sequence needs a start number so a NLE reading the folder
        // sees a contiguous, zero-padded run.
        if self.is_sequence() {
            out.push("-start_number".into());
            out.push("0".into());
        }
        // Speed knobs are encoder-specific, and passing one the encoder does not
        // understand makes ffmpeg fail on an otherwise fine export.
        if self.video == VideoCodec::Av1 {
            if encoder == "libsvtav1" {
                out.push("-preset".into());
                out.push("6".into());
            } else if encoder == "libaom-av1" {
                // libaom's scale is 0 (slowest) to 8 (fastest), and its default
                // of 4 makes a long timeline feel like it has hung.
                out.push("-cpu-used".into());
                out.push("8".into());
            }
        }
        if self.video == VideoCodec::Vp9 && encoder == "libvpx-vp9" {
            out.push("-deadline".into());
            out.push("good".into());
            out.push("-cpu-used".into());
            out.push("2".into());
        }
        out
    }

    /// Full video argument list: encoder, profile, pixel format, quality, colour.
    pub fn video_args(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let Some(encoder) = self.video_encoder() else {
            return args;
        };
        args.push("-c:v".into());
        args.push(encoder.into());

        if let Some(profile) = self.video_profile() {
            args.push("-profile:v".into());
            args.push(profile.into());
        }

        if let Some(traits) = self.video_traits() {
            args.push("-pix_fmt".into());
            args.push(traits.pixel_format.into());
        }

        // EO08 5b / BQ-06: area-averaged chroma decimation in the auto-inserted
        // RGB->YUV scaler. The default (bicubic) scaler aliases chroma when
        // decimating to 4:2:0 at 1:1 luma size (measured 39.468 -> 45.088 dB on
        // the preview/export parity fixture at identical CRF/preset/format).
        // Scaler kernel only: no colour tags, range, or quality change here.
        args.push("-sws_flags".into());
        args.push("area".into());

        // The canonical config may override the legacy CRF with its own
        // 0..100 quality value, or replace it entirely with CBR/VBR.
        if let Some(q) = self.options.crf(self.video, self.quality_factor().as_deref()) {
            args.push(if quality_scale(self.video).is_some_and(|s| s.parameter == "q:v") {
                "-q:v".into()
            } else {
                "-crf".into()
            });
            args.push(q);
        }
        if let Some(preset) = self
            .options
            .preset
            .as_deref()
            .or_else(|| self.speed_preset())
        {
            args.push("-preset".into());
            args.push(preset.into());
        }
        if let Ok(rate) = self.options.rate_args(self.video, &encoder) {
            args.extend(rate);
        }
        args.extend(self.options.gop_args());
        if let Some(traits) = self.video_traits() {
            args.extend(self.options.codec_args(traits.pixel_format));
        }
        if !self.is_sequence() {
            args.extend(self.options.color_args());
            if matches!(self.container, Container::Mp4 | Container::Mov) {
                args.extend(self.options.faststart_args());
            }
        }

        // Colour-range metadata is meaningless for a raw picture sequence and
        // ffmpeg rejects it there, so it is only emitted for real containers.
        if !self.is_sequence() {
            args.push("-color_range".into());
            args.push(match self.color_range {
                ColorRange::Full => "pc".into(),
                ColorRange::Limited => "tv".into(),
            });
        }

        args.extend(self.video_extra_args());
        args
    }

    /// ffmpeg `-c:a` for the chosen audio codec.
    pub fn audio_encoder(&self) -> Option<&'static str> {
        if self.audio == AudioCodec::Pcm {
            return Some(match self.options.audio_pcm_bit_depth.unwrap_or(16) {
                24 => "pcm_s24le",
                32 => "pcm_s32le",
                _ => "pcm_s16le",
            });
        }
        audio_encoder_for(self.audio)
    }

    /// The audio bit depth this profile implies.
    pub fn audio_bit_depth(&self) -> AudioBitDepth {
        match self.audio {
            AudioCodec::Pcm => match self.options.audio_pcm_bit_depth.unwrap_or(16) {
                24 => AudioBitDepth::S24,
                32 => AudioBitDepth::S32,
                _ => AudioBitDepth::S16,
            },
            AudioCodec::Flac => AudioBitDepth::S24,
            _ => AudioBitDepth::S16,
        }
    }

    /// Bitrate for the compressed audio codecs.
    pub fn audio_bitrate(&self) -> Option<&'static str> {
        Some(match self.audio {
            AudioCodec::Aac => "192k",
            AudioCodec::Mp3 => "192k",
            AudioCodec::Opus => "128k",
            AudioCodec::Vorbis => "192k",
            AudioCodec::Ac3 => "384k",
            AudioCodec::Eac3 => "384k",
            // PCM, FLAC and ALAC are not addressed by bitrate.
            _ => return None,
        })
    }

    /// Full audio argument list.
    pub fn audio_args(&self) -> Vec<String> {
        let Some(encoder) = self.audio_encoder() else {
            return vec!["-an".into()];
        };
        let mut args = vec!["-c:a".into(), encoder.into()];
        if let Some(rate) = self.audio_bitrate() {
            args.push("-b:a".into());
            args.push(rate.into());
        }
        self.options.audio_args(&args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_pcm_depth_reaches_encoder_arguments() {
        let mut config = ner_protocol::export_config::ExportConfiguration::from_settings(
            &ner_protocol::messages::ExportSettings::default(), 64, 64,
        );
        config.container = Container::Mov;
        config.audio.enabled = true;
        config.audio.codec = AudioCodec::Pcm;
        for (depth, encoder, expected) in [
            (16, "pcm_s16le", AudioBitDepth::S16),
            (24, "pcm_s24le", AudioBitDepth::S24),
            (32, "pcm_s32le", AudioBitDepth::S32),
        ] {
            config.audio.bit_depth = Some(depth);
            let muxer = crate::Mp4Muxer::new(64, 64, 30).try_with_config(&config).unwrap();
            assert_eq!(muxer.profile().audio_bit_depth(), expected);
            assert_eq!(&muxer.profile().audio_args()[..2], &["-c:a", encoder]);
        }
        config.audio.bit_depth = Some(20);
        assert!(crate::Mp4Muxer::new(64, 64, 30).try_with_config(&config).is_err());
    }

    #[test]
    fn hevc_rejects_h264_profile_and_level_before_encoding() {
        let mut config = ner_protocol::export_config::ExportConfiguration::from_settings(
            &ner_protocol::messages::ExportSettings::default(), 64, 64,
        );
        config.video.codec = VideoCodec::H265;
        config.video.profile = Some("High".into());
        config.video.level = Some("4.2".into());
        assert!(crate::Mp4Muxer::new(64, 64, 30).try_with_config(&config).is_err());
        config.video.profile = Some("main10".into());
        assert!(crate::Mp4Muxer::new(64, 64, 30).try_with_config(&config).is_err());
        config.video.level = Some("4.1".into());
        let muxer = crate::Mp4Muxer::new(64, 64, 30).try_with_config(&config).unwrap();
        let args = muxer.profile().video_args();
        assert!(args.windows(2).any(|a| a == ["-profile:v", "main10"]));
        assert!(args.windows(2).any(|a| a == ["-level", "4.1"]));
    }

    fn ok(c: Container, v: VideoCodec) -> MuxProfile {
        MuxProfile::new(c, v, AudioCodec::Unknown, Quality::High, ColorRange::Full)
            .unwrap_or_else(|e| panic!("expected {c:?}/{v:?} to be legal: {e}"))
    }

    #[test]
    fn h264_in_mp4_stays_exactly_what_it_was() {
        // The default. If this changes, every existing export changes.
        let p = ok(Container::Mp4, VideoCodec::H264);
        assert_eq!(p.video_encoder(), Some("libx264"));
        assert_eq!(p.ffmpeg_format(), Some("mp4"));
        assert_eq!(p.extension(), "mp4");
        assert_eq!(p.audio, AudioCodec::Aac);
        assert_eq!(p.audio_encoder(), Some("aac"));
        assert_eq!(p.audio_bitrate(), Some("192k"));
        assert_eq!(p.quality_factor(), Some("18"));
        assert_eq!(p.speed_preset(), Some("ultrafast"));
        assert_eq!(p.video_traits().unwrap().pixel_format, "yuv420p");
        assert_eq!(p.audio_args(), vec!["-c:a", "aac", "-b:a", "192k"]);
    }

    #[test]
    fn the_default_profile_reproduces_the_interactive_export_args() {
        // The streaming path used to hardcode exactly these, and it is the path
        // every interactive export takes. Reproducing them is what makes this a
        // refactor rather than a behaviour change. The one deliberate difference
        // is `-sws_flags area` (EO08 5b / BQ-06 chroma-decimation correction).
        let p = ok(Container::Mp4, VideoCodec::H264);
        assert_eq!(
            p.video_args(),
            vec![
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-sws_flags",
                "area",
                "-crf",
                "18",
                "-preset",
                "ultrafast",
                "-color_range",
                "pc",
            ]
        );
        assert_eq!(p.ffmpeg_format(), Some("mp4"));
    }

    #[test]
    fn video_args_request_area_chroma_downsampling() {
        // BQ-06: the shared args must select area-averaged chroma decimation for
        // the auto-inserted RGB->YUV scaler on the delivery-codec paths.
        for (container, codec) in [
            (Container::Mp4, VideoCodec::H264),
            (Container::Mp4, VideoCodec::H265),
        ] {
            let args = ok(container, codec).video_args();
            assert!(
                args.windows(2).any(|w| w == ["-sws_flags", "area"]),
                "{container:?}/{codec:?} must request -sws_flags area: {args:?}"
            );
        }
    }

    #[test]
    fn prores_4444_in_mov_keeps_alpha() {
        let p = ok(Container::Mov, VideoCodec::Prores4444);
        assert_eq!(p.video_encoder(), Some("prores_ks"));
        assert_eq!(p.video_profile(), Some("4"));
        assert_eq!(p.video_traits().unwrap().pixel_format, "yuva444p10le");
        assert!(p.video_traits().unwrap().alpha);
        assert!(p
            .video_args()
            .windows(2)
            .any(|w| w == ["-alpha_bits", "16"]));
        // Intra-frame: no CRF, because quality is expressed by the profile.
        assert_eq!(p.quality_factor(), None);
    }

    #[test]
    fn dnxhr_is_a_profile_of_the_dnxhd_encoder() {
        // There is no `dnxhr` encoder in ffmpeg. Asking for one fails with
        // "Unknown encoder", so the encoder and the profile must be separate.
        let p = ok(Container::Mov, VideoCodec::DnxHr);
        assert_eq!(p.video_encoder(), Some("dnxhd"));
        assert_eq!(p.video_profile(), Some("dnxhr_hq"));
        assert!(p
            .video_args()
            .windows(2)
            .any(|w| w == ["-profile:v", "dnxhr_hq"]));

        let lb = ok(Container::Mxf, VideoCodec::DnxHrLb);
        assert_eq!(lb.video_encoder(), Some("dnxhd"));
        assert_eq!(lb.video_profile(), Some("dnxhr_lb"));
    }

    #[test]
    fn the_rulebook_rejects_illegal_pairings_with_a_sentence() {
        let cases: &[(Container, VideoCodec, &str)] = &[
            (Container::Mp4, VideoCodec::Prores422, "only valid inside"),
            (Container::Webm, VideoCodec::H264, "only valid inside"),
            (Container::Mp4, VideoCodec::DnxHr, "only valid inside"),
            (Container::Flv, VideoCodec::Prores4444, "only valid inside"),
        ];
        for (container, video, expected) in cases {
            let err = MuxProfile::new(
                *container,
                *video,
                AudioCodec::Unknown,
                Quality::High,
                ColorRange::Full,
            )
            .expect_err(&format!("{container:?}/{video:?} must be refused"));
            let message = err.to_string();
            assert!(
                message.contains(expected),
                "unhelpful message for {container:?}/{video:?}: {message}"
            );
            // The message must name both sides, or the user cannot act on it.
            assert!(message.contains(container.label()));
            assert!(message.contains(video.label()));
        }
    }

    #[test]
    fn webm_refuses_aac_and_resolves_to_opus_by_default() {
        let p = ok(Container::Webm, VideoCodec::Vp9);
        assert_eq!(p.audio, AudioCodec::Opus, "WebM must not default to AAC");
        assert_eq!(p.audio_encoder(), Some("libopus"));

        let err = MuxProfile::new(
            Container::Webm,
            VideoCodec::Vp9,
            AudioCodec::Aac,
            Quality::High,
            ColorRange::Full,
        )
        .expect_err("AAC in WebM is not a legal pairing");
        assert!(err.to_string().contains("does not accept"));
    }

    #[test]
    fn no_audio_is_legal_in_every_container() {
        // The bug this catches: a rulebook that refuses "no audio" in MOV makes
        // a video-only export impossible, which is the export everyone wants
        // when there is no sound to carry.
        for container in Container::all() {
            if *container == Container::Unknown {
                continue;
            }
            assert!(
                audio_allowed_in(*container).contains(&AudioCodec::None),
                "{container:?} must allow no audio"
            );
        }
        // Including in a real container, not just a sequence.
        let p = MuxProfile::new(
            Container::Mov,
            VideoCodec::Prores4444,
            AudioCodec::None,
            Quality::High,
            ColorRange::Full,
        )
        .expect("ProRes 4444 with no audio is the connector bake and must be legal");
        assert!(!p.has_audio());
        assert_eq!(p.audio_args(), vec!["-an"]);
    }

    #[test]
    fn a_picture_sequence_refuses_audio_loudly() {
        // Silently dropping a mix the user spent time on is worse than a refusal.
        let err = MuxProfile::new(
            Container::PngSequence,
            VideoCodec::Png,
            AudioCodec::Aac,
            Quality::High,
            ColorRange::Full,
        )
        .expect_err("a picture sequence carries no audio");
        assert!(err.to_string().contains("no audio"));

        let silent = ok(Container::PngSequence, VideoCodec::Png);
        assert!(silent.is_sequence());
        assert!(!silent.has_audio());
        assert_eq!(silent.ffmpeg_format(), Some("image2"));
        assert_eq!(silent.audio_args(), vec!["-an"]);
        // Colour range is meaningless for a sequence and ffmpeg rejects it.
        assert!(!silent
            .video_args()
            .windows(2)
            .any(|w| w == ["-color_range", "pc"]));
        assert!(silent
            .video_args()
            .windows(2)
            .any(|w| w == ["-start_number", "0"]));
    }

    #[test]
    fn alpha_is_only_reported_for_codecs_that_keep_it() {
        // The trap: encoding an alpha timeline to a codec with no alpha plane
        // loses the alpha silently and looks like a broken matte.
        for keeps in [
            VideoCodec::Prores4444,
            VideoCodec::Prores4444Xq,
            VideoCodec::ProresRaw,
            VideoCodec::Exr,
            VideoCodec::Dpx,
            VideoCodec::Targa,
            VideoCodec::Png,
        ] {
            assert!(keeps.keeps_alpha(), "{keeps:?} must claim alpha");
        }
        for lossy in [
            VideoCodec::H264,
            VideoCodec::H265,
            VideoCodec::Av1,
            VideoCodec::Vp9,
            VideoCodec::Mpeg2,
            VideoCodec::DnxHr,
            VideoCodec::Prores422,
            VideoCodec::Jpeg,
        ] {
            assert!(!lossy.keeps_alpha(), "{lossy:?} must not claim alpha");
        }
    }

    #[test]
    fn every_video_codec_is_fully_specified_or_deliberately_unknown() {
        // No codec may be listed in the UI without being fully specified, or a
        // user picks it and gets an encoder error instead of a picture.
        //
        // `Unknown` is the one deliberate exception: it is the "a client sent
        // something we do not know" variant, and the correct answer for it is a
        // refusal.
        for codec in VideoCodec::all() {
            if *codec == VideoCodec::Unknown {
                assert!(
                    video_traits(*codec).is_none(),
                    "Unknown must have no pixel format, or it would be guessable"
                );
                assert!(
                    containers_for(*codec).is_none(),
                    "Unknown must have no legal container, or it would be guessable"
                );
                assert!(
                    preferred_encoders(*codec).is_empty(),
                    "Unknown must have no encoder, or it would be guessable"
                );
                continue;
            }
            assert!(
                video_traits(*codec).is_some(),
                "{codec:?} has no pixel format defined"
            );
            assert!(
                containers_for(*codec).is_some_and(|c| !c.is_empty()),
                "{codec:?} has no legal container"
            );
            assert!(
                !preferred_encoders(*codec).is_empty(),
                "{codec:?} has no encoder"
            );
            assert!(
                !codec.label().contains("unknown"),
                "{codec:?} needs a real label"
            );
        }
    }

    #[test]
    fn every_container_is_fully_specified_or_deliberately_unknown() {
        for container in Container::all() {
            let traits = container_traits(*container);
            assert!(!traits.extension.is_empty());
            assert!(!container.label().is_empty());
            if *container == Container::Unknown {
                assert!(
                    traits.ffmpeg_format.is_none(),
                    "Unknown must have no ffmpeg format, or it would be guessable"
                );
                continue;
            }
            assert!(
                !container.label().contains("unknown"),
                "{container:?} needs a real label"
            );
            if !container.is_sequence() {
                assert!(
                    traits.ffmpeg_format.is_some(),
                    "{container:?} needs an ffmpeg -f name"
                );
                assert!(traits.carries_audio);
            } else {
                assert_eq!(traits.ffmpeg_format, Some("image2"));
                assert!(!traits.carries_audio);
            }
        }
    }

    #[test]
    fn every_legal_codec_container_pairing_actually_builds() {
        // The matrix and the argument builder must agree. A pair the table allows
        // but the builder cannot express is a pair that fails at export time.
        let mut checked = 0usize;
        for container in Container::all() {
            for codec in VideoCodec::all() {
                let Some(allowed) = containers_for(*codec) else {
                    continue;
                };
                if !allowed.contains(container) {
                    continue;
                }
                let p = ok(*container, *codec);
                assert!(
                    p.video_encoder().is_some(),
                    "{container:?}/{codec:?} is allowed but has no encoder"
                );
                let v = p.video_args();
                assert!(
                    v.iter().any(|a| a == "-c:v"),
                    "{container:?}/{codec:?} has no -c:v"
                );
                assert!(
                    v.iter().any(|a| a == "-pix_fmt"),
                    "{container:?}/{codec:?} has no -pix_fmt"
                );
                assert!(p.ffmpeg_format().is_some());
                assert!(!p.describe().is_empty());
                checked += 1;
            }
        }
        assert!(
            checked >= 40,
            "expected the rulebook to describe at least 40 pairings, described {checked}"
        );
    }

    #[test]
    fn the_old_enum_variants_are_still_representable() {
        // Backwards compatibility: a client that sends the original three codecs
        // and two containers must still resolve, unchanged.
        for (c, v) in [
            (Container::Mp4, VideoCodec::H264),
            (Container::Mp4, VideoCodec::H265),
            (Container::Mp4, VideoCodec::Vp9),
            (Container::Webm, VideoCodec::Vp9),
        ] {
            assert!(ok(c, v).has_audio());
        }
    }

    #[test]
    fn quality_scales_only_for_rate_based_codecs() {
        let mut seen = std::collections::HashSet::new();
        for q in [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra] {
            let p = MuxProfile::new(
                Container::Mp4,
                VideoCodec::H264,
                AudioCodec::Unknown,
                q,
                ColorRange::Full,
            )
            .unwrap();
            let f = p.quality_factor().unwrap();
            // A larger quality must mean a smaller factor.
            assert!(!seen.contains(f), "two qualities shared factor {f}");
            seen.insert(f);
        }
        let intra = ok(Container::Mov, VideoCodec::Prores4444);
        assert_eq!(intra.quality_factor(), None, "ProRes has no CRF");
    }

    #[test]
    fn an_unknown_codec_is_refused_rather_than_guessed() {
        let err = MuxProfile::new(
            Container::Mp4,
            VideoCodec::Unknown,
            AudioCodec::Unknown,
            Quality::High,
            ColorRange::Full,
        )
        .expect_err("an unknown codec must not silently become H.264");
        assert!(err.to_string().contains("does not know"));
    }

    #[test]
    fn encoder_resolution_honours_what_is_installed() {
        // Whatever this ffmpeg has, the resolved encoder must be one of the
        // names the rulebook offers -- never something invented, and never a
        // name the build does not have when the probe worked.
        let available = available_encoders();
        for codec in VideoCodec::all() {
            let Some(resolved) = resolve_encoder(*codec) else {
                assert_eq!(*codec, VideoCodec::Unknown);
                continue;
            };
            assert!(
                preferred_encoders(*codec).contains(&resolved),
                "{codec:?} resolved to {resolved}, which is not in its preference list"
            );
            if !available.is_empty() {
                assert!(
                    available.iter().any(|a| a == resolved),
                    "{codec:?} resolved to {resolved}, which this ffmpeg does not have"
                );
            }
        }
    }

    #[test]
    fn av1_speed_knobs_match_the_encoder_that_was_resolved() {
        // `-preset 8` means "very fast" to libsvtav1 and "almost unusable" to
        // libaom-av1, and neither accepts the other's knob. Getting this wrong
        // turns a working AV1 export into a ffmpeg error.
        let p = ok(Container::Mp4, VideoCodec::Av1);
        let encoder = p.video_encoder().unwrap();
        let args = p.video_args();
        let has_svt_preset = args.windows(2).any(|w| w == ["-preset", "6"]);
        let has_aom_cpu = args.windows(2).any(|w| w == ["-cpu-used", "8"]);
        if encoder == "libsvtav1" {
            assert!(has_svt_preset, "libsvtav1 needs -preset 6");
            assert!(
                !has_aom_cpu,
                "libaom's -cpu-used must not be sent to libsvtav1"
            );
        } else if encoder == "libaom-av1" {
            assert!(has_aom_cpu, "libaom-av1 needs -cpu-used 8");
            assert!(
                !has_svt_preset,
                "libsvtav1's -preset must not be sent to libaom"
            );
        }
    }
}
