use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::ipc::Channel;
use crate::ai::credentials::AiGatewayState;
use crate::ai::providers::resolve_endpoint;
use crate::ai::streaming::GatewayEvent;
use super::types::LlmRequest;
use super::http::validate_request;
use super::stream_sink::stream_into_sink;


pub async fn octavius_ai_stream(
    gateway: &AiGatewayState,
    request: LlmRequest,
    on_event: Channel<GatewayEvent>,
) -> Result<String, String> {
    validate_request(&request)?;
    let endpoint = resolve_endpoint(&request.provider_id, request.base_url.as_deref())?;
    let secret = gateway.vault.lock().secret_for(&request.provider_id)?;
    let stream_id = request
        .stream_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    // Consume a parked pre-registration cancel: a Stop that arrived while the
    // invoke was still queued must take effect instead of being lost.
    {
        let mut streams = gateway.streams.lock();
        if streams.contains_key(&stream_id) {
            return Err("AI_STREAM_ALREADY_RUNNING".into());
        }
        if gateway.pending_cancels.lock().remove(&stream_id).is_some() {
            cancel.store(true, Ordering::Relaxed);
        }
        streams.insert(stream_id.clone(), cancel.clone());
    }

    let mut receiver_lost = false;
    let mut send = |event: GatewayEvent| {
        if !receiver_lost && on_event.send(event).is_err() {
            receiver_lost = true;
            cancel.store(true, Ordering::Relaxed);
        }
    };
    // `send` is a closure over `on_event`; keep the borrow usable below.
    let send = &mut send;

    let outcome = stream_into_sink(&request, &endpoint, &secret, &cancel, &stream_id, send).await;
    gateway.streams.lock().remove(&stream_id);
    if receiver_lost {
        return Err("AI_STREAM_TRANSPORT_DISCONNECTED".to_string());
    }
    outcome?;
    Ok(stream_id)
}
