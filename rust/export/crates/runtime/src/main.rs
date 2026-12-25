#![allow(dead_code)]

// The legacy `job` module is shared with the library; both targets resolve
// `crate::pipeline` because each root re-exports the canonical pipeline.
pub use ner_runtime::pipeline;

mod bake_job;
mod config;
mod export_diag;
mod http_server;
mod job;
mod lifecycle;
mod package_job;
mod provider_map;
mod registration;
mod server;
mod session;
mod state;

use anyhow::Result;
use clap::Parser;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

use state::RuntimeState;
use ner_protocol::messages::RuntimeStatus;

#[derive(Parser, Debug)]
#[command(name = "native-export-runtime")]
#[command(about = "Native Export Runtime for browser-based video editors")]
struct Cli {
    /// Run as background daemon
    #[arg(long)]
    daemon: bool,

    /// Port to listen on
    #[arg(long, default_value_t = 9876)]
    port: u16,

    /// Idle timeout in seconds before auto-shutdown
    #[arg(long, default_value_t = 86400)]
    idle_timeout: u64,

    /// Stop a running instance
    #[arg(long)]
    stop: bool,

    /// Enable export diagnostic mode (sets EXPORT_DIAG=1)
    #[arg(long)]
    diag: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    // Format the compile-time unix timestamp as a human-readable UTC string
    // without pulling an extra chrono formatter into the binary path.
    fn format_build_ts(ts: &str) -> String {
        ts.parse::<u64>()
            .ok()
            .and_then(|secs| {
                // Days since epoch → civil date (Howard Hinnant's algorithm).
                let days = (secs / 86400) as i64;
                let rem = secs % 86400;
                let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
                let z = days + 719_468;
                let era = z.div_euclid(146_097);
                let doe = z.rem_euclid(146_097);
                let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
                let y = yoe + era * 400;
                let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                let mp = (5 * doy + 2) / 153;
                let d = doy - (153 * mp + 2) / 5 + 1;
                let mo = if mp < 10 { mp + 3 } else { mp - 9 };
                let y = if mo <= 2 { y + 1 } else { y };
                Some(format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02} UTC"))
            })
            .unwrap_or_else(|| ts.to_string())
    }

    let cli = Cli::parse();

    if cli.diag {
        std::env::set_var("EXPORT_DIAG", "1");
        tracing::info!("Diagnostic mode enabled via --diag flag");
    }

    // Initialize the forensic subsystem from environment. No-op when disabled.
    ner_forensic::init(ner_forensic::ForensicConfig::from_env());
    if ner_forensic::forensic().is_some() {
        tracing::info!(
            "Forensic mode enabled (level={})",
            ner_forensic::forensic().map(|f| f.level()).unwrap_or(0)
        );
    }

    if cli.stop {
        return registration::stop_running_instance();
    }

    tracing::info!("Native Export Runtime starting on port {}", cli.port);
    tracing::info!(
        "[BUILD] runtime v{} build={} compiled={}",
        env!("CARGO_PKG_VERSION"),
        env!("NER_BUILD_GIT"),
        format_build_ts(env!("NER_BUILD_TS")),
    );

    // Warn loudly when an old instance already holds the port: the editor
    // connects to whatever answers on 9876, so a stale binary silently serves
    // every export until this is resolved.
    if let Some(existing) = registration::read_service_json() {
        if existing.pid != std::process::id() && !existing.pid.to_string().is_empty() {
            let alive = std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {}", existing.pid), "/NH"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains(&existing.pid.to_string()))
                .unwrap_or(false);
            if alive {
                tracing::warn!(
                    "[BUILD] Another runtime instance (PID {}) is already registered: exe={} build={}. \
                     If it holds port {}, the NEW binary will fail to bind and the editor will keep \
                     using the OLD one. Run `native-export-runtime --stop` first.",
                    existing.pid, existing.exe_path, existing.build_id, cli.port,
                );
            }
        }
    }

    // Write registration file
    registration::write_service_json(cli.port)?;

    // Determine export directory (where muxed files are written)
    let export_dir = std::env::temp_dir().join("native-export");

    // Clean up stale exports from previous (possibly crashed) runs
    if export_dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&export_dir) {
            tracing::warn!("Failed to clean stale export dir: {}", e);
        }
    }
    std::fs::create_dir_all(&export_dir)?;

    // Load allowed_origins from configuration
    let allowed_origins = config::load_allowed_origins();

    // Start HTTP file server on port+1 (serves exported files to browser)
    let http_port = cli.port + 1;
    job::set_http_port(http_port);
    let export_dir_clone = export_dir.clone();
    let allowed_origins_clone = allowed_origins.clone();
    tokio::spawn(async move {
        if let Err(e) =
            http_server::start_http_server(http_port, export_dir_clone, allowed_origins_clone).await
        {
            tracing::error!("HTTP file server error: {}", e);
        }
    });
    tracing::info!("HTTP file server started on port {}", http_port);

    // Create shared runtime state
    let instance_id = uuid::Uuid::new_v4().to_string();
    let runtime_state = RuntimeState::new(instance_id);
    // Probe the GPU honestly at startup and transition WarmingUp -> Ready.
    // Before this, the runtime advertised WarmingUp with zero capabilities
    // forever and every client gate on HelloOk could never pass.
    let has_gpu = match ner_gpu::GpuDevice::new().await {
        Ok(Some(device)) => {
            tracing::info!("[GPU] adapter: {} (backend={:?})", device.adapter_info.name, device.adapter_info.backend);
            true
        }
        Ok(None) => {
            tracing::warn!("[GPU] no adapter available — CPU render path will be advertised");
            false
        }
        Err(e) => {
            tracing::warn!("[GPU] probe failed ({e}) — CPU render path will be advertised");
            false
        }
    };
    let mut state = runtime_state;
    state.set_has_gpu(has_gpu);
    state.set_status(RuntimeStatus::Ready);
    let runtime = Arc::new(parking_lot::RwLock::new(state));

    // Start the WebSocket server
    let result = server::run(cli.port, cli.idle_timeout, runtime, allowed_origins).await;

    // Clean up registration on exit
    registration::remove_service_json();

    result
}

#[cfg(test)]
mod cli_tests {
    use super::Cli;
    use clap::Parser;

    #[test]
    fn cli_accepts_port_but_rejects_legacy_token_flag() {
        assert!(Cli::try_parse_from(["native-export-runtime", "--port", "9876"]).is_ok());
        let err = Cli::try_parse_from(["native-export-runtime", "--port", "9876", "--token", "secret"])
            .expect_err("--token is not a runtime CLI flag");
        assert_eq!(err.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
