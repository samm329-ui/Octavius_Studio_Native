//! Authoritative native project and timeline command execution.
//! Command payload fields retain their wire casing at the boundary.

#![allow(non_snake_case)]

pub mod automation;
pub mod captions;
pub mod clips;
pub mod effects;
pub mod helpers;
pub mod keyframes;
pub mod locks;
pub mod reduce;
pub mod semantic_text;
pub mod text;
pub mod text_edit;
pub mod tracks;
pub mod transition_retarget;
pub mod transitions;
pub mod trim;

pub use clips::*;
pub use helpers::*;
pub(crate) use keyframes::*;
pub(crate) use transition_retarget::{apply_transition_actions, plan_transition_actions, EndpointMap, TransitionRetargetError, TransitionRole};
pub use reduce::*;
pub use text::*;
pub(crate) use tracks::*;
pub use transitions::*;
pub(crate) use trim::*;

#[cfg(test)]
mod tests;
