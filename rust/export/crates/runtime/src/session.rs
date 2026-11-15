use crate::job::JobManager;
use crate::lifecycle::LifecycleManager;
use crate::state::SharedRuntimeState;
use ner_protocol::messages::*;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};

pub struct Session {
    active_job: Arc<std::sync::Mutex<Option<String>>>,
    session_id: String,
    runtime: SharedRuntimeState,
    job_manager: JobManager,
}

impl Session {
    /// Claim the single in-flight slot or produce a rejection message.
    /// Shared by exports AND connector jobs (the original gap: connector
    /// jobs bypassed the single-flight policy entirely).
    fn claim_or_reject(&mut self, job_id: &str, lane: &str) -> Result<(), ServerMessage> {
        let mut active = self.active_job.lock().unwrap();
        if let Some(holder) = active.as_deref() {
            return Err(ServerMessage::ExportLog(ExportLog {
                job_id: job_id.to_string(),
                timestamp: crate::export_diag::chrono_now(),
                frame: None,
                stage: lane.to_string(),
                level: LogLevel::Warning,
                message: format!(
                    "Rejected: '{holder}' is already running (single-flight); {lane} jobs must wait"
                ),
            }));
        }
        active.replace(job_id.to_string());
        Ok(())
    }

    pub fn new(runtime: SharedRuntimeState) -> Self {
        Self {
            active_job: Arc::new(std::sync::Mutex::new(None)),
            session_id: uuid::Uuid::new_v4().to_string(),
            runtime,
            job_manager: JobManager::new(),
        }
    }

    pub fn handle_message(
        &mut self,
        msg: ClientMessage,
        progress_tx: broadcast::Sender<ExportProgress>,
        completion_tx: broadcast::Sender<String>,
        log_tx: broadcast::Sender<ExportLog>,
        cmd_tx: mpsc::Sender<String>,
        lifecycle: Arc<LifecycleManager>,
    ) -> Option<ServerMessage> {
        match msg {
            ClientMessage::Hello => {
                // LocalTrusted mode: accept all connections, ignore token
                let state = self.runtime.read();
                let status = state.status();
                let capabilities = state.capabilities();
                let instance_id = state.instance_id().to_string();

                Some(ServerMessage::HelloOk(HelloOk {
                    session_id: self.session_id.clone(),
                    instance_id,
                    runtime_version: env!("CARGO_PKG_VERSION").to_string(),
                    protocol_version: PROTOCOL_VERSION.to_string(),
                    capabilities: capabilities
                        .iter()
                        .map(|c| c.as_str().to_string())
                        .collect(),
                    supported_schemas: vec![SCHEMA_VERSION],
                    status,
                    build_id: env!("NER_BUILD_GIT").to_string(),
                    build_timestamp: env!("NER_BUILD_TS").parse().unwrap_or(0),
                }))
            }
            ClientMessage::ExportSubmit(submit) => {
                {
                    let active = self.active_job.lock().unwrap();
                    if active.is_some() {
                        return Some(ServerMessage::ExportRejected(ExportRejected {
                            job_id: submit.job_id,
                            reason: "BUSY".into(),
                            message: "An export is already in progress".into(),
                            recoverable: true,
                        }));
                    }
                }

                self.active_job
                    .lock()
                    .unwrap()
                    .replace(submit.job_id.clone());
                info!("Export job submitted: {}", submit.job_id);

                let job_id = submit.job_id.clone();

                // Listen for completion → clear active_job
                let active_job = self.active_job.clone();
                let completion_rx = completion_tx.subscribe();
                tokio::spawn(async move {
                    let mut rx = completion_rx;
                    while let Ok(completed_id) = rx.recv().await {
                        if completed_id == job_id {
                            let mut active = active_job.lock().unwrap();
                            if active.as_deref() == Some(&completed_id) {
                                *active = None;
                                info!("Export job completed: {}", completed_id);
                            }
                            break;
                        }
                    }
                });

                // Listen for log messages → forward to WebSocket
                let cmd_tx_log = cmd_tx.clone();
                let mut log_rx = log_tx.subscribe();
                tokio::spawn(async move {
                    while let Ok(log) = log_rx.recv().await {
                        if let Ok(json) = serde_json::to_string(&ServerMessage::ExportLog(log)) {
                            if cmd_tx_log.send(json).await.is_err() {
                                break;
                            }
                        }
                    }
                });

                // Spawn export pipeline
                self.job_manager.submit(
                    *submit,
                    progress_tx,
                    completion_tx.clone(),
                    log_tx,
                    cmd_tx,
                    lifecycle,
                );

                None
            }
            ClientMessage::ExportCancel { job_id } => {
                self.job_manager.cancel(&job_id);
                None
            }
            // ── Connector — M2 (stable public API for future plugins) ─
            ClientMessage::ConnectorPackageSubmit(submit) => {
                let job_id = submit.job_id.clone();
                if let Err(reject) = self.claim_or_reject(&job_id, "connector") {
                    if let ServerMessage::ExportLog(log) = &reject {
                        warn!("Connector package job rejected (single-flight): {} — {}", job_id, log.message);
                    }
                    return Some(reject);
                }
                info!("Connector package job submitted: {}", job_id);
                let accepted = ServerMessage::ConnectorPackageAccepted(ConnectorPackageAccepted {
                    job_id: job_id.clone(),
                    status: "accepted".into(),
                });
                let submit_box = submit;
                let cmd_tx_pkg = cmd_tx.clone();
                let lifecycle_pkg = lifecycle.clone();
                let active_job_release = self.active_job.clone();
                let job_id_release = job_id.clone();
                tokio::spawn(async move {
                    crate::package_job::run_package_job(*submit_box, cmd_tx_pkg, lifecycle_pkg)
                        .await;
                    let mut active = active_job_release.lock().unwrap();
                    if active.as_deref() == Some(job_id_release.as_str()) {
                        *active = None;
                    }
                });
                return Some(accepted);
            }
            ClientMessage::ConnectorBakeSubmit(submit) => {
                let job_id = submit.job_id.clone();
                let bake_id = submit.bake_settings.bake_id.clone();
                if let Err(reject) = self.claim_or_reject(&job_id, "connector") {
                    if let ServerMessage::ExportLog(log) = &reject {
                        warn!("Connector bake job rejected (single-flight): {} — {}", job_id, log.message);
                    }
                    return Some(reject);
                }
                info!(
                    "Connector bake job submitted: {} bake_id={}",
                    job_id, bake_id
                );
                let accepted = ServerMessage::ConnectorBakeAccepted(ConnectorBakeAccepted {
                    job_id: job_id.clone(),
                    status: "accepted".into(),
                });
                let submit_box = submit;
                let cmd_tx_bake = cmd_tx.clone();
                let lifecycle_bake = lifecycle.clone();
                let active_job_release = self.active_job.clone();
                let job_id_release = job_id.clone();
                tokio::spawn(async move {
                    crate::bake_job::run_bake_job(*submit_box, cmd_tx_bake, lifecycle_bake).await;
                    let mut active = active_job_release.lock().unwrap();
                    if active.as_deref() == Some(job_id_release.as_str()) {
                        *active = None;
                    }
                });
                return Some(accepted);
            }
        }
    }
}

use tracing::{info, warn};
