pub mod decoder_policy;
pub use decoder_policy::{
    apply as apply_decoder_safety, arm_if_eligible as arm_decoder_marker_if_eligible,
    clear_marker as clear_decoder_marker, marker_path as decoder_marker_path,
    resolve_for_session as resolve_decoder_safety, HwDecodeDecision,
};
pub mod formats;
pub mod gstreamer_provider;
pub mod gstreamer_audio;
#[cfg(windows)]
pub mod gstreamer_worker;
pub use gstreamer_provider::{
    gstreamer_init, gstreamer_last_diagnostics, gstreamer_plugins_ready, GStreamerVideoProvider,
};
pub mod prefetch;
pub use formats::{
    class_for_extension, class_for_path, class_for_path_or_content, mime_for_extension,
    opens_frame_provider, DetectionSource, MediaClass,
};
pub use prefetch::{PrefetchBuffer, PrefetchProvider};
pub mod streaming;
pub use streaming::{
    set_stream_diagnosis, streaming_diagnosis_enabled, StreamOpRecord, StreamingVideoProvider,
    CAPACITY_EXHAUSTED,
};

pub mod asset_store;
pub mod audio_provider;
pub mod audio_stage_trace;
pub mod ffmpeg;
pub mod frame;
pub mod image_provider;
pub mod media_identity;
pub mod still_decode;
pub mod still_timeline;
pub mod types;
pub mod video_provider;

#[cfg(test)]
mod tests;

pub use asset_store::*;
pub use audio_provider::*;
pub use ffmpeg::*;
pub use frame::{
    video_frame_for_renderer, video_frame_into_canonical_with_color, video_frame_to_canonical, video_frame_to_canonical_with_color, DECODER_TRANSPORT_ALPHA,
    DECODER_TRANSPORT_COLOR,
};
pub use image_provider::*;
pub use still_decode::*;
pub use still_timeline::*;
pub use types::*;
pub use video_provider::*;

/// Canonical-frame types re-exported so shell-side still acquisition can
/// name them without a direct `ner-color` dependency (WP1.2). Same types
/// the trait signatures use — no conversion boundary is introduced.
pub use ner_color::frame::{AlphaMode, CanonicalFrame, FrameDescriptor, PixelFormat};
pub use ner_color::source::DecodedColorMetadata;
pub use ner_color::ColorInfo;
