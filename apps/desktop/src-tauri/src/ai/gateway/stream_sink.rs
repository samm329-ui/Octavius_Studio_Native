use futures_util::StreamExt;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;
use crate::ai::providers::{capabilities_for, ResolvedEndpoint};
use crate::ai::security::redact_secrets;
use crate::ai::streaming::{split_sse_frames, sse_payload_to_events, GatewayEvent};
use crate::ai::trace::{ai_debug_log, ai_trace};
use super::types::{ai_debug_enabled, LlmRequest, PreStreamOutcome};
use super::http::{chat_body, http_client, post_pre_stream};
use super::stream_stats::{record_stream_completion, StreamEndContext, StreamStats};

/// emit identical diagnostics. This is a pure move of the former inline
/// `run` block — no transport logic was changed.
pub(crate) async fn stream_into_sink(
    request: &LlmRequest,
    endpoint: &ResolvedEndpoint,
    secret: &Zeroizing<String>,
    cancel: &Arc<AtomicBool>,
    stream_id: &str,
    sink: &mut (dyn FnMut(GatewayEvent) + Send),
) -> Result<StreamStats, String> {
    let mut emit = |event: GatewayEvent| {
        if let GatewayEvent::Error { message, .. } = &event {
            ai_trace("stream-error", message.clone());
        }
        sink(event);
    };
    // `emit` wraps the caller sink; keep the borrow usable below.
    let send = &mut emit;

    let run = async {
        let client = http_client()?;
        let body = chat_body(&request, true);
        ai_debug_log(
            "request",
            &format!(
                "url={} model={} msgs={} tools={} stream={}",
                endpoint.chat_url,
                request.model,
                request.messages.len(),
                request
                    .tools
                    .as_ref()
                    .and_then(|t| t.get("__count__"))
                    .and_then(|c| c.as_u64())
                    .unwrap_or(if request.tools.is_some() { 1 } else { 0 }),
                true
            ),
        );
        if ai_debug_enabled() {
            // Full body (redacted) so we can diff our request against a client
            // that works.
            ai_debug_log("request-body", &body.to_string());
        }
        let tool_count = request
            .tools
            .as_ref()
            .and_then(|t| t.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        // GATE 7: per-request telemetry. Byte sizes expose oversized
        // provider requests (e.g. full tool surfaces) at a glance.
        let msgs_bytes = serde_json::to_string(&request.messages)
            .map(|body| body.len())
            .unwrap_or(0);
        let tools_bytes = request
            .tools
            .as_ref()
            .and_then(|tools| serde_json::to_string(tools).ok())
            .map(|body| body.len())
            .unwrap_or(0);
        let caps = capabilities_for(&request.provider_id);
        ai_trace(
            "stream-start",
            format!(
                "run={} req={} gen={} provider={} model={} msgs={} tools={} msgs_bytes={} tools_bytes={} req_bytes={} stream_usage={} stream_id={}",
                request.run_id.as_deref().unwrap_or("-"),
                request.request_id.as_deref().unwrap_or("-"),
                request
                    .generation
                    .map(|g| g.to_string())
                    .unwrap_or_else(|| "-".to_owned()),
                request.provider_id,
                request.model,
                request.messages.len(),
                tool_count,
                msgs_bytes,
                tools_bytes,
                msgs_bytes.saturating_add(tools_bytes),
                caps.stream_usage,
                stream_id
            ),
        );
        // P0-D: pre-flight (send + bounded first-byte wait + status) with
        // status-aware retry. The helper has no sink access, so retries are
        // structurally confined to pre-content failures — by the time any
        // event below is emitted, no re-issue can happen.
        let first_byte_at = Instant::now();
        let response = match post_pre_stream(
            &client,
            endpoint,
            &body,
            request.headers.as_ref(),
            secret,
            cancel,
            &first_byte_at,
        )
        .await
        {
            PreStreamOutcome::Ready(response) => {
                ai_trace(
                    "pre-stream-ready",
                    format!(
                        "run={} status={} wait_ms={}",
                        request.run_id.as_deref().unwrap_or("-"),
                        response.status().as_u16(),
                        first_byte_at.elapsed().as_millis()
                    ),
                );
                response
            }
            PreStreamOutcome::TerminalEvent(fault) => {
                ai_trace(
                    "pre-stream-terminal",
                    format!(
                        "run={} code={} status={:?} wait_ms={} msg={}",
                        request.run_id.as_deref().unwrap_or("-"),
                        fault.code,
                        fault.status,
                        first_byte_at.elapsed().as_millis(),
                        fault.message
                    ),
                );
                send(fault.event());
                return Ok(StreamStats {
                    event_total: 0,
                    saw_first: false,
                    terminal_sent: false,
                    unmapped_frames: 0,
                });
            }
            PreStreamOutcome::Reject(error) => {
                ai_trace(
                    "pre-stream-reject",
                    format!(
                        "run={} wait_ms={} err={error}",
                        request.run_id.as_deref().unwrap_or("-"),
                        first_byte_at.elapsed().as_millis()
                    ),
                );
                return Err(error);
            }
        };
        ai_debug_log("response-ok", &format!("status={}", response.status().as_u16()));
        let mut stream = response.bytes_stream();
        let mut buffer = String::new();
        let mut last_bytes = Instant::now();
        let mut last_token = Instant::now();
        let mut event_total: u64 = 0;
        let mut saw_first = false;
        // Frames the parser produced NOTHING from. Always counted (not only
        // in debug): a run that ends with events>0 but unmapped>0 and no
        // content is a parse-shape gap, not a provider stall — and that
        // distinction decides whether the fix is here or in AI settings.
        let mut unmapped_frames: u64 = 0;
        // Token + per-kind event accounting. `stream-end` previously reported
        // only a total, which cannot distinguish "answered in 40 tokens" from
        // "reasoned for 12k tokens and emitted no answer" — the exact
        // distinction the empty-response guard needs to explain itself.
        let mut usage_input: u64 = 0;
        let mut usage_output: u64 = 0;
        let mut n_text: u64 = 0;
        let mut n_reasoning: u64 = 0;
        let mut n_tool: u64 = 0;
        let mut n_usage: u64 = 0;
        // Set when a terminal event is emitted so the OUTER loop stops too.
        // Previously only the inner `for` broke, so after a finish_reason frame
        // the loop went straight back to `stream.next().await` and could block
        // on a socket the provider never closed.
        let mut terminal_sent = false;
        'stream: loop {
            if cancel.load(Ordering::Relaxed) {
                send(crate::ai::streaming::error_event(
                    "AI_CANCELLED",
                    "ACTION_CANCELLED".into(),
                ));
                break;
            }
            // Idle watchdog: a hung provider must not pin the task forever.
            // Two clocks — raw bytes (TCP alive) and tokens (real progress):
            // keep-alive comments must not defeat the timeout.
            if last_bytes.elapsed() > Duration::from_secs(120)
                || last_token.elapsed() > Duration::from_secs(120)
            {
                ai_trace(
                    "stream-idle-timeout",
                    format!(
                        "run={} since_bytes_ms={} since_token_ms={} events={event_total} \
                         text={n_text} reasoning={n_reasoning} tool_calls={n_tool} \
                         tok_in={usage_input} tok_out={usage_output}",
                        request.run_id.as_deref().unwrap_or("-"),
                        last_bytes.elapsed().as_millis(),
                        last_token.elapsed().as_millis(),
                    ),
                );
                send(crate::ai::streaming::error_event(
                    "AI_TIMEOUT",
                    "ACTION_TIMEOUT".into(),
                ));
                break;
            }
            // The watchdog above can only be evaluated BETWEEN chunks, so the
            // wait itself is bounded. Without this, a slow-but-open connection
            // blocked here forever and the 120s timeout never ran.
            let next = match tokio::time::timeout(Duration::from_secs(15), stream.next()).await {
                Ok(next) => next,
                Err(_) => {
                    // A 15s gap with no chunk at all. Distinct from the 120s
                    // idle watchdog above: this is the socket going silent
                    // mid-request, which is what a rate-limited/queued free
                    // tier looks like from this side.
                    ai_trace(
                        "stream-chunk-timeout",
                        format!(
                            "run={} waited_ms={} events={event_total} text={n_text} \
                             reasoning={n_reasoning} tool_calls={n_tool} \
                             tok_in={usage_input} tok_out={usage_output}",
                            request.run_id.as_deref().unwrap_or("-"),
                            15_000,
                        ),
                    );
                    send(crate::ai::streaming::error_event(
                        "AI_TIMEOUT",
                        "ACTION_TIMEOUT".into(),
                    ));
                    break;
                }
            };
            match next {
                Some(Ok(bytes)) => {
                    last_bytes = Instant::now();
                    if ai_debug_enabled() {
                        ai_debug_log("sse-chunk", &String::from_utf8_lossy(&bytes));
                    }
                    for frame in split_sse_frames(&mut buffer, &bytes) {
                        let events = sse_payload_to_events(&frame);
                        if !events.is_empty() {
                            last_token = Instant::now();
                        } else if !frame.trim().is_empty() {
                            unmapped_frames += 1;
                        }
                        if ai_debug_enabled() && events.is_empty() && !frame.trim().is_empty() {
                            // A frame we parsed but produced NOTHING from is
                            // exactly the silent-stall case.
                            ai_debug_log("sse-unmapped", &frame);
                        }
                        for event in events {
                            // A provider can frame a terminal event and then keep
                            // sending (an explicit finish_reason frame followed by
                            // a usage tail). The first terminal wins; everything
                            // after it is dropped so a single stream can never
                            // report two outcomes.
                            if terminal_sent {
                                break;
                            }
                            let terminal = matches!(event, GatewayEvent::Error { .. })
                                || matches!(event, GatewayEvent::Done { .. });
                            if !saw_first {
                                saw_first = true;
                                ai_trace(
                                    "stream-first-event",
                                    format!(
                                        "kind={} t_ms={}",
                                        match &event {
                                            GatewayEvent::TextDelta { .. } => "text",
                                            GatewayEvent::Reasoning { .. } => "reasoning",
                                            GatewayEvent::ToolCallDelta { .. } => "tool_call",
                                            GatewayEvent::Usage { .. } => "usage",
                                            GatewayEvent::Error { .. } => "error",
                                            GatewayEvent::Done { .. } => "done",
                                        },
                                        first_byte_at.elapsed().as_millis()
                                    ),
                                );
                            }
                            event_total += 1;
                            let kind = match &event {
                                GatewayEvent::TextDelta { .. } => {
                                    n_text += 1;
                                    "text"
                                }
                                GatewayEvent::Reasoning { .. } => {
                                    n_reasoning += 1;
                                    "reasoning"
                                }
                                GatewayEvent::ToolCallDelta { .. } => {
                                    n_tool += 1;
                                    "tool_call"
                                }
                                GatewayEvent::Usage { input_tokens, output_tokens } => {
                                    n_usage += 1;
                                    usage_input = *input_tokens as u64;
                                    usage_output = *output_tokens as u64;
                                    "usage"
                                }
                                GatewayEvent::Error { .. } => "error",
                                GatewayEvent::Done { .. } => "done",
                            };
                            send(event);
                            if cancel.load(Ordering::Relaxed) {
                                break 'stream;
                            }
                            if terminal {
                                terminal_sent = true;
                                ai_trace(
                                    "stream-terminal",
                                    format!(
                                        // run/req/gen included: without them two
                                        // concurrent streams (a run plus a probe,
                                        // or the vision drain) emit byte-identical
                                        // lines and an interleaved log cannot be read.
                                        "run={} req={} gen={} kind={kind} event_no={event_total}",
                                        request.run_id.as_deref().unwrap_or("-"),
                                        request.request_id.as_deref().unwrap_or("-"),
                                        request.generation.map(|g| g.to_string()).unwrap_or_else(|| "-".into()),
                                    ),
                                );
                                break;
                            }
                        }
                    }
                    // Stop reading once the provider has finished: the socket may
                    // stay open indefinitely and blocking on it would hold the
                    // command (and the JS stream) open for no reason.
                    if terminal_sent {
                        break;
                    }
                }
                Some(Err(error)) => {
                    send(crate::ai::streaming::error_event(
                        "AI_PROVIDER",
                        redact_secrets(&error.to_string()),
                    ));
                    break;
                }
                None => {
                    // Clean close with no explicit finish (bare `[DONE]`,
                    // usage-only tail): terminate the JS stream explicitly so
                    // it never hangs open waiting for a `finish` part.
                    event_total += 1;
                    send(GatewayEvent::Done {
                        finish_reason: "stop".into(),
                    });
                    ai_trace(
                        "stream-terminal",
                        format!("kind=done(event_count) event_no={event_total}"),
                    );
                    break;
                }
            }
        }
        let stats = record_stream_completion(StreamEndContext {
            request,
            event_total,
            terminal_sent,
            saw_first,
            unmapped_frames,
            n_text,
            n_reasoning,
            n_tool,
            n_usage,
            usage_input,
            usage_output,
            first_byte_at,
            cancelled: cancel.load(Ordering::Relaxed),
        });
        Ok(stats)
    };

    run.await
}
