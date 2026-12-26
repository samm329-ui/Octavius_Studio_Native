//! Test-only JSON-lines transport for exercising the production Store from TS.
//! This fixture deliberately omits Tauri events and device/render services.
use octavius_app::dispatch::Store;
use octavius_app::dispatch_fenced::{RevisionFence, StoreError};
use octavius_core::commands::EditorCommand;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use uuid::Uuid;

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
        "octavius_project_envelope" => Ok(json!(store.envelope())),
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
                store
                    .dispatch_batch_fenced(id, expected, commands)
                    .map_err(store_error)?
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
        "octavius_batch_begin" => {
            store.begin_batch();
            Ok(Value::Null)
        }
        "octavius_batch_end" => {
            store.end_batch();
            Ok(Value::Null)
        }
        "octavius_batch_cancel" => {
            store.cancel_batch(request["args"]["restore"].as_bool().unwrap_or(false));
            Ok(Value::Null)
        }
        "octavius_undo" => Ok(json!(store.undo())),
        "octavius_redo" => Ok(json!(store.redo())),
        "octavius_new_project" => {
            let name = request["args"]["name"].as_str().unwrap_or("Probe");
            store.replace_project(Store::new(name).project);
            Ok(json!(store.project))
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
