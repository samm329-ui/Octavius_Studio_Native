//! Test-only JSON-lines transport for exercising the production Store from TS.
//! This fixture deliberately omits Tauri events and device/render services.
use octavius_app::dispatch::Store;
use octavius_app::dispatch_fenced::{RevisionFence, StoreError};
use octavius_core::commands::EditorCommand;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use uuid::Uuid;

fn args_uuid(value: &Value) -> Result<Uuid, String> {
    value.as_str().ok_or_else(|| "missing scopeId".to_string())?
        .parse::<Uuid>().map_err(|e| e.to_string())
}

fn handle(store: &mut Store, request: Value) -> Result<Value, Value> {
    let invalid = |message: String| json!({"code": "invalidInput", "message": message});
    let parse = |value: Value| {
        serde_json::from_value::<EditorCommand>(value).map_err(|e| invalid(e.to_string()))
    };
    let store_error = |e: StoreError| {
        let code = match e {
            StoreError::StateDiverged { .. } => "stateDiverged",
            StoreError::IdReused => "idReused",
            StoreError::BatchInProgress => "batchInProgress",
            StoreError::BatchPoisoned => "batchPoisoned",
            _ => "invalidInput",
        };
        json!({"code": code, "message": e.to_string()})
    };
    match request["command"].as_str().unwrap_or_default() {
        "audio_catalog" => {
            use octavius_core::effects::{EffectControlType, EffectDefault};
            let definitions: Vec<Value> = octavius_core::audio::AUDIO_EFFECTS
                .iter().map(|effect| {
                    let controls: Vec<Value> = effect.controls.iter().map(|control| {
                        let default = match control.default {
                            EffectDefault::Num(n) => json!(n),
                            EffectDefault::Str(s) => json!(s),
                            EffectDefault::Bool(b) => json!(b),
                            EffectDefault::None => Value::Null,
                        };
                        let kind = match control.kind {
                            EffectControlType::Range => "range",
                            EffectControlType::Color => "color",
                            EffectControlType::Select => "select",
                            EffectControlType::Toggle => "toggle",
                            EffectControlType::Text => "text",
                        };
                        json!({"key": control.key, "type": kind, "default": default,
                            "min": control.min, "max": control.max, "unit": control.unit,
                            "animatable": control.animatable, "options": control.options})
                    }).collect();
                    json!({"id": effect.id, "kind": effect.kind, "status": effect.status,
                        "implementation": effect.implementation, "controls": controls})
                }).collect();
            Ok(json!(definitions))
        }
        "effect_catalog" => {
            use octavius_core::effects::{EffectControlType, EffectDefault};
            let definitions: Vec<Value> = octavius_core::effects_registry::VIDEO_EFFECTS
                .iter().map(|effect| {
                    let controls: Vec<Value> = effect.controls.iter().map(|control| {
                        let default = match control.default {
                            EffectDefault::Num(n) => json!(n),
                            EffectDefault::Str(s) => json!(s),
                            EffectDefault::Bool(b) => json!(b),
                            EffectDefault::None => Value::Null,
                        };
                        let kind = match control.kind {
                            EffectControlType::Range => "range",
                            EffectControlType::Color => "color",
                            EffectControlType::Select => "select",
                            EffectControlType::Toggle => "toggle",
                            EffectControlType::Text => "text",
                        };
                        json!({"key": control.key, "type": kind, "default": default,
                            "min": control.min, "max": control.max, "unit": control.unit,
                            "animatable": control.animatable, "options": control.options})
                    }).collect();
                    json!({"id": effect.id, "kind": effect.kind, "controls": controls})
                }).collect();
            Ok(json!(definitions))
        }
        "octavius_project_envelope" => Ok(json!(store.envelope())),
        "octavius_store_revision" => Ok(json!(store.revision())),
        "octavius_undo_redo_state" => Ok(json!({
            "can_undo": store.can_undo(), "can_redo": store.can_redo()
        })),
        "octavius_caption_file_parse" => {
            let content = request["args"]["content"].as_str()
                .ok_or_else(|| invalid("missing caption content".into()))?;
            let parsed = octavius_core::caption_file_parse::parse(content).map_err(invalid)?;
            Ok(json!(parsed))
        }
        "octavius_caption_file_plan" => {
            let request = serde_json::from_value(request["args"]["request"].clone())
                .map_err(|e| invalid(e.to_string()))?;
            let plan = octavius_core::caption_file_plan::plan(&store.project, request).map_err(invalid)?;
            Ok(json!({"fence": store.fence(), "plan": plan}))
        }
        "octavius_transaction_status" => {
            let id = request["args"]["transactionId"]
                .as_str()
                .ok_or_else(|| invalid("missing transactionId".into()))?
                .parse::<Uuid>()
                .map_err(|e| invalid(e.to_string()))?;
            Ok(json!(store.transaction_status(id)))
        }
        "octavius_dispatch_fenced" | "octavius_dispatch_batch_fenced" => {
            let args = &request["args"];
            let id = args["transactionId"]
                .as_str()
                .ok_or_else(|| invalid("missing transactionId".into()))?
                .parse::<Uuid>()
                .map_err(|e| invalid(e.to_string()))?;
            let expected: RevisionFence = serde_json::from_value(args["expectedFence"].clone())
                .map_err(|e| invalid(e.to_string()))?;
            let receipt = if request["command"] == "octavius_dispatch_batch_fenced" {
                let commands: Vec<EditorCommand> = serde_json::from_value(args["commands"].clone())
                    .map_err(|e| invalid(e.to_string()))?;
                if let Some(scope) = args["scopeId"].as_str() {
                    let scope = scope.parse::<Uuid>().map_err(|e| invalid(e.to_string()))?;
                    store.dispatch_scoped_batch(scope, id, expected, commands).map_err(store_error)?
                } else {
                    store.dispatch_batch_fenced(id, expected, commands).map_err(store_error)?
                }
            } else {
                store
                    .dispatch_fenced(id, expected, parse(args["command"].clone())?)
                    .map_err(store_error)?
            };
            let applied = matches!(
                receipt.outcome,
                octavius_app::dispatch_fenced::ReceiptOutcome::Committed
            );
            Ok(
                json!({"applied": applied, "fence": store.fence(), "receipt": receipt, "changed": []}),
            )
        }
        "octavius_edit_scope_begin" => Ok(json!(store.begin_edit_scope().map_err(store_error)?)),
        "octavius_edit_scope_finish" => {
            let id = args_uuid(&request["args"]["scopeId"]).map_err(invalid)?;
            Ok(json!(store.finish_edit_scope(id, request["args"]["commit"].as_bool().unwrap_or(false))
                .map_err(store_error)?))
        }
        "octavius_batch_begin" => {
            store.begin_batch();
            Ok(Value::Null)
        }
        "octavius_batch_end" => {
            let before = store.revision();
            let outer = store.batch_depth() == 1;
            store.end_batch();
            Ok(if outer && store.revision() != before { json!(store.fence()) } else { Value::Null })
        }
        "octavius_history_fenced" => {
            if store.in_batch() { return Err(invalid("batch still open".into())); }
            let expected: RevisionFence = serde_json::from_value(request["args"]["expectedFence"].clone())
                .map_err(|e| invalid(e.to_string()))?;
            let before = store.revision();
            let fence = if request["args"]["redo"].as_bool().unwrap_or(false) {
                store.redo_fenced(expected)
            } else {
                store.undo_fenced(expected)
            }.map_err(store_error)?;
            Ok(if store.revision() != before { json!(fence) } else { Value::Null })
        }
        "octavius_batch_cancel" => {
            store.cancel_batch(request["args"]["restore"].as_bool().unwrap_or(false));
            Ok(Value::Null)
        }
        "octavius_undo" => Ok(json!(store.undo())),
        "octavius_redo" => Ok(json!(store.redo())),
        "octavius_clipboard_copy" => {
            let ids: Vec<String> = serde_json::from_value(request["args"]["clipIds"].clone())
                .map_err(|e| invalid(e.to_string()))?;
            Ok(json!(store.copy_to_clipboard(&ids)))
        }
        "octavius_clipboard_paste" => Ok(json!(store.paste_from_clipboard(
            request["args"]["playheadMs"].as_f64()
        ))),
        "octavius_new_project" => {
            let name = request["args"]["name"].as_str().unwrap_or("Probe");
            store.replace_project(Store::new(name).project);
            Ok(json!(store.project))
        }
        "octavius_project_hydrate" => {
            let project: octavius_core::model::Project =
                serde_json::from_value(request["args"]["project"].clone())
                    .map_err(|e| invalid(e.to_string()))?;
            store.replace_project(project);
            Ok(json!({ "project": store.project, "repairs": [] }))
        }
        _ => Err(invalid("unsupported fixture command".into())),
    }
}

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    let mut store = Store::new("Integration probe");
    for line in stdin.lock().lines() {
        let line = line?;
        let result = serde_json::from_str::<Value>(&line)
            .map_err(|e| json!({"code": "invalidInput", "message": e.to_string()}))
            .and_then(|request| handle(&mut store, request));
        let response = match result {
            Ok(value) => json!({"ok": value}),
            Err(error) => json!({"error": error}),
        };
        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }
    Ok(())
}
