pub const PROTOCOL_VERSION: &str = "1.0";
pub const DEFAULT_PORT: u16 = 9876;
pub const DEFAULT_IDLE_TIMEOUT: u64 = 300; // 5 minutes

/// Load allowed origins from runtime.toml configuration
pub fn load_allowed_origins() -> Vec<String> {
    // Default to localhost origins for v1 (LocalTrusted mode)
    let mut origins = vec![
        "http://localhost:3000".to_string(),
        "http://127.0.0.1:3000".to_string(),
        "http://localhost:5173".to_string(),
        "http://127.0.0.1:5173".to_string(),
    ];

    // Try to load from runtime.toml if it exists
    if let Ok(config) = std::fs::read_to_string("runtime.toml") {
        if let Ok(parsed) = toml::from_str::<RuntimeConfig>(&config) {
            if !parsed.allowed_origins.is_empty() {
                origins = parsed.allowed_origins;
            }
        }
    }

    origins
}

/// Shared secret required for the WebSocket handshake.
///
/// Source order: `NER_RUNTIME_TOKEN` environment variable, then `runtime.toml`.
/// `None` means the legacy LocalTrusted mode; the server logs a warning when
/// that mode is active because any local process may then submit export jobs.
pub fn load_auth_token() -> Option<String> {
    if let Ok(token) = std::env::var("NER_RUNTIME_TOKEN") {
        if !token.trim().is_empty() {
            return Some(token);
        }
    }
    if let Ok(config) = std::fs::read_to_string("runtime.toml") {
        if let Ok(parsed) = toml::from_str::<RuntimeConfig>(&config) {
            if let Some(token) = parsed.auth_token {
                if !token.trim().is_empty() {
                    return Some(token);
                }
            }
        }
    }
    None
}

/// Fail-closed token policy. LocalTrusted (no token) is a development-only
/// compatibility mode; release builds must have a token or refuse to serve.
pub fn enforce_token_policy(
    token: Option<String>,
    is_release: bool,
) -> Result<Option<String>, String> {
    let token = token.filter(|t| !t.trim().is_empty());
    if token.is_none() && is_release {
        return Err(
            "NER_RUNTIME_TOKEN (or runtime.toml auth_token) is required in release builds; \
             LocalTrusted mode is development-only"
                .to_string(),
        );
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_build_without_a_token_fails_closed() {
        let err = enforce_token_policy(None, true).expect_err("release must fail closed");
        assert!(err.contains("required in release builds"), "{err}");
    }

    #[test]
    fn release_build_with_a_token_is_accepted() {
        assert_eq!(
            enforce_token_policy(Some("secret".into()), true).expect("token"),
            Some("secret".to_string())
        );
    }

    #[test]
    fn development_build_keeps_local_trusted_mode() {
        assert_eq!(enforce_token_policy(None, false).expect("dev"), None);
        assert_eq!(
            enforce_token_policy(Some("  ".into()), false).expect("blank token"),
            None
        );
    }

    #[test]
    fn env_token_satisfies_release_policy() {
        let _guard = crate::session::ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        std::env::set_var("NER_RUNTIME_TOKEN", "bootstrap-env-secret-token");
        let loaded = load_auth_token();
        assert_eq!(loaded.as_deref(), Some("bootstrap-env-secret-token"));
        assert_eq!(
            enforce_token_policy(loaded, true).expect("release accepts env token"),
            Some("bootstrap-env-secret-token".to_string())
        );
    }
}

#[derive(serde::Deserialize)]
struct RuntimeConfig {
    #[serde(default)]
    allowed_origins: Vec<String>,
    #[serde(default)]
    auth_token: Option<String>,
}
