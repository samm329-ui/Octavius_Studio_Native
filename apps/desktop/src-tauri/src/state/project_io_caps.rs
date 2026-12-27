//! P0-7: short-lived, single-use capabilities for dialog-acquired project I/O.
//!
//! The renderer must never hand Rust an arbitrary filesystem path for a project
//! save/load. Instead Rust opens the native dialog, keeps the selected path,
//! and returns an opaque token. The token carries no path, is bound to one
//! operation, expires, and is consumed on first use.

use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Tokens live five minutes. This bounds the window in which a stolen token
/// could be used without forcing the user to re-confirm a stale dialog choice.
pub const PROJECT_IO_CAP_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectIoOperation {
    Save,
    /// NAV-01: dialog save that must NOT become the working path. The
    /// project identity (id, assets) is preserved; only the retained
    /// current-project binding differs from `Save`.
    SaveCopy,
    Load,
}

impl ProjectIoOperation {
    /// Fail closed on an unknown operation string — never silently default.
    pub fn from_command(value: &str) -> Result<Self, String> {
        match value {
            "save" => Ok(Self::Save),
            "saveCopy" => Ok(Self::SaveCopy),
            "open" | "load" => Ok(Self::Load),
            other => Err(format!("unknown project I/O operation: {other}")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::SaveCopy => "saveCopy",
            Self::Load => "load",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProjectIoCapability {
    pub path: PathBuf,
    pub operation: ProjectIoOperation,
    pub expires_at: Instant,
}

impl ProjectIoCapability {
    pub fn is_expired(&self) -> bool {
        Instant::now() >= self.expires_at
    }
}

/// What the renderer receives from the dialog. `display` is a UI label only;
/// the path itself stays in Rust.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectIoBeginResponse {
    pub token: String,
    pub display: String,
}

/// The registry hosted by `AppState`. Plain data + a `Mutex` in `AppState`, so
/// it is unit-testable without a Tauri app and requires no new dependency:
/// `uuid::Uuid::new_v4()` is CSPRNG-backed and already a direct dependency.
#[derive(Default)]
pub struct ProjectIoCapabilities {
    entries: HashMap<String, ProjectIoCapability>,
    #[cfg(test)]
    ttl_override: Option<Duration>,
}

impl ProjectIoCapabilities {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a dialog-selected path and return its opaque token.
    pub fn issue(&mut self, path: PathBuf, operation: ProjectIoOperation) -> ProjectIoBeginResponse {
        self.sweep();
        let token = uuid::Uuid::new_v4().to_string();
        let display = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let ttl = self.ttl();
        self.entries.insert(
            token.clone(),
            ProjectIoCapability {
                path,
                operation,
                expires_at: Instant::now() + ttl,
            },
        );
        ProjectIoBeginResponse { token, display }
    }

    /// Single-use consumption. The entry is REMOVED before any validation or
    /// I/O, so an expired or wrong-operation token is invalidated too and the
    /// caller must open the dialog again.
    pub fn consume(&mut self, token: &str, operation: ProjectIoOperation) -> Result<PathBuf, String> {
        // Do NOT sweep before removal: an expired token must be reported as
        // expired (and still be invalidated), not mislabelled as unknown.
        let cap = self
            .entries
            .remove(token)
            .ok_or_else(|| "invalid or already-used project I/O token".to_string())?;
        if cap.is_expired() {
            return Err("project I/O token expired".to_string());
        }
        if cap.operation != operation {
            return Err(format!(
                "project I/O token issued for {}, presented for {}",
                cap.operation.as_str(),
                operation.as_str()
            ));
        }
        Ok(cap.path)
    }

    /// Invalidate dialogs belonging to the previous project lifecycle.
    pub(crate) fn invalidate_all(&mut self) {
        self.entries.clear();
    }

    /// Diagnostics/test introspection only — never used to authorize anything.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn ttl(&self) -> Duration {
        #[cfg(test)]
        {
            self.ttl_override.unwrap_or(PROJECT_IO_CAP_TTL)
        }
        #[cfg(not(test))]
        {
            PROJECT_IO_CAP_TTL
        }
    }

    fn sweep(&mut self) {
        let now = Instant::now();
        self.entries.retain(|_, cap| cap.expires_at > now);
    }

    #[cfg(test)]
    pub fn set_ttl_for_test(&mut self, ttl: Duration) {
        self.ttl_override = Some(ttl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps_with_short_ttl() -> ProjectIoCapabilities {
        let mut caps = ProjectIoCapabilities::new();
        caps.set_ttl_for_test(Duration::from_millis(20));
        caps
    }

    #[test]
    fn token_is_opaque_and_unique() {
        let mut caps = ProjectIoCapabilities::new();
        let secret = PathBuf::from("C:\\users\\someone\\secret-project.octavius");
        let a = caps.issue(secret.clone(), ProjectIoOperation::Save);
        let b = caps.issue(secret, ProjectIoOperation::Load);
        assert_ne!(a.token, b.token);
        assert!(!a.token.contains("secret"), "token must not embed the path");
        assert_eq!(a.display, "secret-project.octavius");
    }

    #[test]
    fn token_is_single_use_and_subsequent_use_fails() {
        let mut caps = ProjectIoCapabilities::new();
        let path = PathBuf::from("D:\\projects\\one.octavius");
        let token = caps.issue(path.clone(), ProjectIoOperation::Save).token;
        assert_eq!(caps.consume(&token, ProjectIoOperation::Save), Ok(path));
        assert!(caps.consume(&token, ProjectIoOperation::Save).is_err());
        assert!(caps.is_empty());
    }

    #[test]
    fn wrong_operation_is_rejected_and_token_consumed() {
        let mut caps = ProjectIoCapabilities::new();
        let token = caps
            .issue(PathBuf::from("one.octavius"), ProjectIoOperation::Save)
            .token;
        let err = caps.consume(&token, ProjectIoOperation::Load).unwrap_err();
        assert!(err.contains("presented for load"), "{err}");
        // Even a wrong-operation attempt consumes the token.
        assert!(caps.consume(&token, ProjectIoOperation::Save).is_err());
    }

    #[test]
    fn expired_token_is_rejected() {
        let mut caps = caps_with_short_ttl();
        let token = caps
            .issue(PathBuf::from("one.octavius"), ProjectIoOperation::Load)
            .token;
        std::thread::sleep(Duration::from_millis(40));
        let err = caps.consume(&token, ProjectIoOperation::Load).unwrap_err();
        assert!(err.contains("expired"), "{err}");
    }

    #[test]
    fn unknown_and_path_shaped_tokens_are_rejected() {
        let mut caps = ProjectIoCapabilities::new();
        for bad in ["", "C:\\Windows\\System32\\evil.octavius", "not-a-uuid"] {
            assert!(caps.consume(bad, ProjectIoOperation::Save).is_err());
        }
    }
}
