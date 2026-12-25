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
    /// `None` preserves the legacy LocalTrusted mode; `Some` requires a
    /// matching token in the Hello handshake before any job is accepted.
    expected_token: Option<String>,
    authenticated: bool,
}

/// Length-independent comparison of the supplied token against the expected
/// one. Lengths are not secret; the byte comparison does not short-circuit.
fn token_matches(provided: Option<&str>, expected: &str) -> bool {
    let provided = provided.unwrap_or("");
    let mut diff = provided.len() ^ expected.len();
    for (a, b) in provided.bytes().zip(expected.bytes()) {
        diff |= (a ^ b) as usize;
    }
    diff == 0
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

    pub fn new(runtime: SharedRuntimeState, expected_token: Option<String>) -> Self {
        let authenticated = expected_token.is_none();
        Self {
            active_job: Arc::new(std::sync::Mutex::new(None)),
            session_id: uuid::Uuid::new_v4().to_string(),
            runtime,
            job_manager: JobManager::new(),
            expected_token,
            authenticated,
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
        // No job-bearing message may be processed until the handshake has
        // succeeded when a token is configured.
        if !matches!(&msg, ClientMessage::Hello { .. }) && !self.authenticated {
            return Some(ServerMessage::HelloFailed(HelloFailed {
                reason: "AUTH_REQUIRED".to_string(),
                message: "A valid hello handshake is required before submitting work".to_string(),
                required_update: false,
            }));
        }

        match msg {
            ClientMessage::Hello { token } => {
                if let Some(ref expected) = self.expected_token {
                    if !token_matches(token.as_deref(), expected) {
                        return Some(ServerMessage::HelloFailed(HelloFailed {
                            reason: "UNAUTHORIZED".to_string(),
                            message: "Invalid or missing runtime token".to_string(),
                            required_update: false,
                        }));
                    }
                }
                self.authenticated = true;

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

#[cfg(test)]
pub(crate) static ENV_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::RuntimeState;

    fn session(expected: Option<&str>) -> Session {
        let runtime: SharedRuntimeState = Arc::new(parking_lot::RwLock::new(RuntimeState::new(
            "auth-test".to_string(),
        )));
        Session::new(runtime, expected.map(str::to_string))
    }

    fn call(session: &mut Session, msg: ClientMessage) -> Option<ServerMessage> {
        let (progress_tx, _) = broadcast::channel(4);
        let (completion_tx, _) = broadcast::channel(4);
        let (log_tx, _) = broadcast::channel(4);
        let (cmd_tx, _) = mpsc::channel(4);
        let lifecycle = Arc::new(LifecycleManager::new(60));
        session.handle_message(msg, progress_tx, completion_tx, log_tx, cmd_tx, lifecycle)
    }

    #[test]
    fn legacy_hello_without_a_token_field_still_deserializes() {
        let msg: ClientMessage = serde_json::from_str(r#"{"type":"hello"}"#).expect("legacy Hello");
        assert!(matches!(msg, ClientMessage::Hello { token: None }));
    }

    #[test]
    fn token_comparison_is_exact_and_does_not_short_circuit() {
        assert!(token_matches(Some("secret"), "secret"));
        assert!(!token_matches(Some("secrex"), "secret"));
        assert!(!token_matches(None, "secret"));
        assert!(!token_matches(Some("secret-extra"), "secret"));
    }

    #[test]
    fn wrong_token_is_rejected_and_no_job_can_be_submitted() {
        let mut s = session(Some("secret"));
        match call(&mut s, ClientMessage::Hello { token: Some("wrong".into()) }) {
            Some(ServerMessage::HelloFailed(f)) => assert_eq!(f.reason, "UNAUTHORIZED"),
            other => panic!("expected UNAUTHORIZED, got {other:?}"),
        }
        match call(&mut s, ClientMessage::ExportCancel { job_id: "job-1".into() }) {
            Some(ServerMessage::HelloFailed(f)) => assert_eq!(f.reason, "AUTH_REQUIRED"),
            other => panic!("expected AUTH_REQUIRED, got {other:?}"),
        }
    }

    #[test]
    fn missing_token_is_rejected_when_a_token_is_configured() {
        let mut s = session(Some("secret"));
        match call(&mut s, ClientMessage::Hello { token: None }) {
            Some(ServerMessage::HelloFailed(f)) => assert_eq!(f.reason, "UNAUTHORIZED"),
            other => panic!("expected UNAUTHORIZED, got {other:?}"),
        }
    }

    #[test]
    fn correct_token_authenticates_the_session() {
        let mut s = session(Some("secret"));
        match call(&mut s, ClientMessage::Hello { token: Some("secret".into()) }) {
            Some(ServerMessage::HelloOk(_)) => {}
            other => panic!("expected HelloOk, got {other:?}"),
        }
        assert!(
            call(&mut s, ClientMessage::ExportCancel { job_id: "job-2".into() }).is_none(),
            "authenticated cancel must be processed normally"
        );
    }

    #[test]
    fn authentication_is_bound_to_one_connection() {
        let mut trusted = session(None);
        let mut secured = session(Some("secret"));

        // The unauthenticated connection cannot submit work.
        assert!(matches!(
            call(&mut secured, ClientMessage::ExportCancel { job_id: "j".into() }),
            Some(ServerMessage::HelloFailed(f)) if f.reason == "AUTH_REQUIRED"
        ));

        // Authenticating one connection does not authenticate the other.
        assert!(matches!(
            call(&mut secured, ClientMessage::Hello { token: Some("secret".into()) }),
            Some(ServerMessage::HelloOk(_))
        ));
        assert!(matches!(
            call(&mut trusted, ClientMessage::Hello { token: None }),
            Some(ServerMessage::HelloOk(_))
        ));
        assert!(call(&mut secured, ClientMessage::ExportCancel { job_id: "j".into() }).is_none());
    }

    #[test]
    fn env_token_from_launcher_config_authenticates_hello_and_rejects_wrong_token() {
        let _guard = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        struct RestoreEnv(Option<String>);
        impl Drop for RestoreEnv {
            fn drop(&mut self) {
                match self.0.take() {
                    Some(v) => std::env::set_var("NER_RUNTIME_TOKEN", v),
                    None => std::env::remove_var("NER_RUNTIME_TOKEN"),
                }
            }
        }
        let _restore = RestoreEnv(std::env::var("NER_RUNTIME_TOKEN").ok());
        let env_token = "launcher-generated-64-hex-char-token-value-0123456789abcdef";
        std::env::set_var("NER_RUNTIME_TOKEN", env_token);

        // Same path used by server.rs: load_auth_token -> enforce_token_policy -> Session::new.
        let policy_token = crate::config::enforce_token_policy(
            crate::config::load_auth_token(),
            true,
        )
        .expect("release token policy accepts env token");
        let mut s = session(None);
        s = Session::new(s.runtime.clone(), policy_token);

        assert!(matches!(
            call(&mut s, ClientMessage::Hello { token: Some("wrong-token".into()) }),
            Some(ServerMessage::HelloFailed(f)) if f.reason == "UNAUTHORIZED"
        ));
        assert!(matches!(
            call(&mut s, ClientMessage::Hello { token: Some(env_token.to_string()) }),
            Some(ServerMessage::HelloOk(_))
        ));
    }

    #[test]
    fn local_trusted_mode_preserves_legacy_behavior() {
        let mut s = session(None);
        assert!(matches!(
            call(&mut s, ClientMessage::Hello { token: None }),
            Some(ServerMessage::HelloOk(_))
        ));
        assert!(call(&mut s, ClientMessage::ExportCancel { job_id: "job-3".into() }).is_none());
    }
}
