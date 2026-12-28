//! Domain module: scopes.rs
//!
//! Real-time video scopes computation over native preview frames.
//! Computes Waveform, RGB Parade, Histogram, and Vectorscope directly
//! in Rust using Rec.709 color science without IPC image transfer churn.

use crate::state::AppState;
use octavius_core::scopes::{compute_scopes, ScopeData};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::Manager;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeScopeData {
    pub sequence: u64,
    pub revision: u64,
    pub waveform: Vec<u16>,
    pub rgb_parade: [Vec<u16>; 3],
    pub histogram: [Vec<u32>; 4],
    pub vectorscope_u: Vec<f32>,
    pub vectorscope_v: Vec<f32>,
    pub vectorscope_length: usize,
}

type ScopeIdentity = (u64, u64, u64, u64);
static LAST_COMPUTED_SCOPE: Mutex<Option<(ScopeIdentity, NativeScopeData)>> = Mutex::new(None);

#[tauri::command]
pub(crate) async fn octavius_compute_scopes<R: tauri::Runtime>(app: tauri::AppHandle<R>, expected_sequence: Option<u64>) -> Result<NativeScopeData, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _analysis = state.preview_analysis_gate.try_lock()
            .ok_or_else(|| "PREVIEW_ANALYSIS_BUSY".to_string())?;
        compute_current_scopes(&state, expected_sequence)
    })
        .await.map_err(|error| error.to_string())?
}

fn compute_current_scopes(state: &AppState, expected_sequence: Option<u64>) -> Result<NativeScopeData, String> {
    let tapped_opt = {
        let _presentation = state.native_presentation_gate.lock();
        state.preview_tap.snapshot()
    };
    let mut cache = LAST_COMPUTED_SCOPE.lock().unwrap_or_else(|e| e.into_inner());

    let tapped = match tapped_opt {
        Some(t) => t,
        None => return Err("NO_DELIVERED_FRAME: preview has not delivered a frame yet".to_string()),
    };
    if expected_sequence.is_some_and(|expected| tapped.sequence != expected) {
        return Err("STALE_PREVIEW_FRAME: requested sequence is no longer current.".into());
    }
    if tapped.context_id != state.native_program_context_id
        || !state.render_output_is_current(tapped.generation, tapped.revision)
    {
        return Err("STALE_PREVIEW_FRAME: no current program frame.".into());
    }
    let identity = (tapped.context_id, tapped.generation, tapped.revision, tapped.sequence);

    // Cache hit on sequence
    if let Some((cached_identity, ref data)) = *cache {
        if cached_identity == identity {
            return Ok(data.clone());
        }
    }

    let pixels = tapped.pixels(state.shared_gpu_device.get())?;
    state.preview_tap.sync_accounting();
    let computed: ScopeData = compute_scopes(pixels, tapped.width, tapped.height);
    if tapped.context_id != state.native_program_context_id
        || !state.render_output_is_current(tapped.generation, tapped.revision)
    {
        return Err("STALE_PREVIEW_FRAME: program changed during scope analysis.".into());
    }
    if expected_sequence.is_some_and(|expected| !state.preview_tap.snapshot().is_some_and(|f| f.sequence == expected)) {
        return Err("STALE_PREVIEW_FRAME: requested sequence changed during scope analysis.".into());
    }

    let res = NativeScopeData {
        sequence: tapped.sequence,
        revision: tapped.revision,
        waveform: computed.waveform,
        rgb_parade: computed.rgb_parade,
        histogram: computed.histogram,
        vectorscope_u: computed.vectorscope_u,
        vectorscope_v: computed.vectorscope_v,
        vectorscope_length: computed.vectorscope_length,
    };

    *cache = Some((identity, res.clone()));
    Ok(res)
}
