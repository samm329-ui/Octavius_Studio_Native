//! octavius-core — TS-EXACT conversion of `engine/engine-core.ts`.
//!
//! TS source: `video-editor/src/features/editor/engine/engine-core.ts`
//! (2710 lines). Model = `model`; wire commands = `commands`; reducer =
//! `reducer`; selectors = `selectors`; history = `history`; frame/time
//! utils = `time`. Reducer/time/snap/trim helpers from sibling engine files
//! land in N3/N4; this crate owns state mutation + query only.

pub mod audio;
pub mod caption_plan;
pub mod caption_file_plan;
pub mod caption_file_export;
pub mod caption_file_parse;
pub mod caption_templates;
pub mod command_registry;
pub mod commands;
pub mod curves;
pub mod effects;
pub mod effects_registry;
pub mod fixtures;
pub mod fonts;
pub mod fonts_registry;
pub mod history;
pub mod keyframes;
pub mod lumetri;
pub mod mask_assets;
pub mod masks;
pub mod masks_matte;
pub mod model;
pub mod reducer;
pub mod ripple_delete;
pub mod scopes;
pub mod selectors;
pub mod settings_validation;
pub mod silence_types;
pub mod temporal;
pub mod text;
pub mod time;
pub mod time_context;
pub mod time_convert;
pub mod timebase;
pub mod wire_time;
pub mod source_edit;
pub mod timeline_ops;
pub mod transitions;
pub mod transitions_registry;

pub use history::History;
pub use model::{create_empty_project, Clip, Project, Sequence, Track};
pub use reducer::{is_undoable, reduce};
pub use timebase::{SequenceTimebase, TimebaseError};
