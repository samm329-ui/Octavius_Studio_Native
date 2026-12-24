//! The matte provider the NATIVE preview renders with (preview ↔ export parity).
//!
//! Export builds a fresh provider per job from the project's matte references
//! (`commands::mattes::provider_for_project`). Preview must resolve the SAME
//! staged frames through the SAME trait — otherwise a rotoscope mask looks
//! different on the monitor than in the exported file, which is the divergence
//! the locked preview decision forbids. So the shell holds one provider here
//! and every preview render context (live worker, paused stills, baked
//! segments) installs it before rendering.
//!
//! The `signature` is the project's matte reference set (`project id` plus
//! sorted `set@version` pairs). It is what decides whether the renderers need
//! re-seating and their frame caches invalidating: an unchanged signature means
//! the pixels a matte mask resolves to cannot have changed.

use std::sync::Arc;

use ner_mask_intel::MatteFrameProvider;

use crate::state::core::AppState;

/// Provider plus the reference signature it was built for.
#[derive(Default)]
pub struct PreviewMatteSlot {
    pub(crate) provider: Option<Arc<dyn MatteFrameProvider>>,
    pub(crate) signature: String,
}

impl AppState {
    /// The provider preview renders must install into a render context. `None`
    /// means the project references no matte sequences.
    pub fn preview_matte_provider(&self) -> Option<Arc<dyn MatteFrameProvider>> {
        self.preview_matte.lock().provider.clone()
    }

    /// True when `signature` is what the renderers already resolve against.
    pub fn preview_matte_is_current(&self, signature: &str) -> bool {
        self.preview_matte.lock().signature == signature
    }

    /// Install a freshly built provider. Returns `false` when the slot already
    /// holds this signature, so callers skip the render-cache invalidation
    /// (and the re-render it forces) for a no-op sync.
    pub fn set_preview_matte(
        &self,
        signature: String,
        provider: Option<Arc<dyn MatteFrameProvider>>,
    ) -> bool {
        let mut slot = self.preview_matte.lock();
        if slot.signature == signature {
            return false;
        }
        slot.signature = signature;
        slot.provider = provider;
        true
    }

    /// Unconditionally replace the installed provider and signature (used by
    /// forced refreshes where staged files or layout changed under an unchanged
    /// `set_id@version` signature).
    pub fn replace_preview_matte(
        &self,
        signature: String,
        provider: Option<Arc<dyn MatteFrameProvider>>,
    ) {
        let mut slot = self.preview_matte.lock();
        slot.signature = signature;
        slot.provider = provider;
    }

    /// Drop the provider and its signature (project replacement before a
    /// re-sync): a matte mask in the new project can then never resolve against
    /// the previous project's staged set.
    pub fn clear_preview_matte(&self) {
        let mut slot = self.preview_matte.lock();
        slot.provider = None;
        slot.signature.clear();
    }
}
