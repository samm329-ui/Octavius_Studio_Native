//! Typed, fail-closed GStreamer runtime discovery for the exclusive preview
//! decoder. No FFmpeg fallback exists anywhere in this module.
//!
//! Windows resolves the executable's static GStreamer DLL imports before
//! `main`, so PATH changes here can only affect plugins and the scanner child.
//! Packaged builds therefore co-locate the runtime DLLs with the executable;
//! see `packaging/scripts/build-release.ps1` and the gate evidence doc.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

const REQUIRED_FILES: &[&str] = &[
    "lib/gstreamer-1.0/gstcoreelements.dll",
    "lib/gstreamer-1.0/gstplayback.dll",
    "lib/gstreamer-1.0/gstapp.dll",
    "lib/gstreamer-1.0/gstvideoconvertscale.dll",
    "libexec/gstreamer-1.0/gst-plugin-scanner.exe",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GstDiscoveryError {
    NoRuntime,
    Incomplete {
        root: PathBuf,
        missing: Vec<&'static str>,
    },
}

impl fmt::Display for GstDiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRuntime => write!(
                f,
                "no complete GStreamer runtime found next to the executable; \
                 GStreamer is the only preview video decoder, so the editor cannot start"
            ),
            Self::Incomplete { root, missing } => write!(
                f,
                "GStreamer runtime at {} is incomplete (missing {}); \
                 no FFmpeg preview fallback is permitted",
                root.display(),
                missing.join(", ")
            ),
        }
    }
}

impl std::error::Error for GstDiscoveryError {}

#[derive(Debug)]
pub struct GstInitError {
    pub stage: &'static str,
    pub reason: String,
}

impl fmt::Display for GstInitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GStreamer {} failed: {}", self.stage, self.reason)
    }
}

impl std::error::Error for GstInitError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstRuntimePaths {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub plugins: PathBuf,
    pub scanner: PathBuf,
}

impl GstRuntimePaths {
    /// Validate a root against the plugin set the preview pipeline uses.
    pub fn from_root(root: PathBuf) -> Result<Self, GstDiscoveryError> {
        // Tauri installs DLLs beside the executable for Windows loader startup.
        // SDK and portable layouts also keep them in the runtime's bin folder.
        let bin = if root.join("bin/gstreamer-1.0-0.dll").is_file() {
            root.join("bin")
        } else if let Some(parent) = root.parent().filter(|p| p.join("gstreamer-1.0-0.dll").is_file()) {
            parent.to_path_buf()
        } else {
            root.join("bin")
        };
        let mut missing: Vec<&'static str> = REQUIRED_FILES
            .iter()
            .copied()
            .filter(|rel| !root.join(rel).is_file())
            .collect();
        if !bin.join("gstreamer-1.0-0.dll").is_file() {
            missing.push("bin/gstreamer-1.0-0.dll");
        }
        if !missing.is_empty() {
            return Err(GstDiscoveryError::Incomplete { root, missing });
        }
        Ok(Self {
            bin,
            plugins: root.join("lib").join("gstreamer-1.0"),
            scanner: root.join("libexec").join("gstreamer-1.0").join("gst-plugin-scanner.exe"),
            root,
        })
    }

    /// Candidate order: explicit override, packaged layout, legacy resources
    /// layout, then the build-time SDK in debug builds only.
    pub fn discover(exe_dir: &Path) -> Result<Self, GstDiscoveryError> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(override_root) = std::env::var("OCTAVIUS_GSTREAMER_RUNTIME") {
            if !override_root.trim().is_empty() {
                candidates.push(PathBuf::from(override_root));
            }
        }
        candidates.push(exe_dir.join("gstreamer-runtime"));
        candidates.push(exe_dir.join("resources").join("gstreamer-runtime"));
        #[cfg(debug_assertions)]
        if let Some(dev_root) = option_env!("GSTREAMER_ROOT_X86_64") {
            candidates.push(PathBuf::from(dev_root));
        }

        let mut best_incomplete = None;
        for root in candidates {
            if !root.is_dir() {
                continue;
            }
            match Self::from_root(root.clone()) {
                Ok(paths) => return Ok(paths),
                Err(error) => {
                    if best_incomplete.is_none() {
                        best_incomplete = Some(error);
                    }
                }
            }
        }
        Err(best_incomplete.unwrap_or(GstDiscoveryError::NoRuntime))
    }

    /// Apply plugin/scanner discovery env. PATH is prepended for child
    /// processes; static DLL imports must already be resolvable at launch.
    pub fn apply_env(&self) {
        let mut path = vec![self.bin.clone()];
        if let Some(current) = std::env::var_os("PATH") {
            path.push(PathBuf::from(current));
        }
        if let Ok(joined) = std::env::join_paths(path) {
            std::env::set_var("PATH", joined);
        }
        std::env::set_var("GST_PLUGIN_PATH", &self.plugins);
        std::env::set_var("GST_PLUGIN_PATH_1_0", &self.plugins);
        // Do not discover plugins from a globally installed SDK in packaged runs.
        // The selected runtime is the complete plugin search path.
        std::env::set_var("GST_PLUGIN_SYSTEM_PATH", "");
        std::env::set_var("GST_PLUGIN_SYSTEM_PATH_1_0", "");
        std::env::set_var("GST_PLUGIN_SCANNER_1_0", &self.scanner);
    }

    pub fn path_env(&self, current: Option<&std::ffi::OsStr>) -> Option<OsString> {
        let mut parts: Vec<OsString> = vec![self.bin.as_os_str().to_os_string()];
        if let Some(current) = current {
            parts.push(current.to_os_string());
        }
        std::env::join_paths(parts).ok()
    }
}

/// Configure discovery, verify all required plugin elements, and initialise.
/// Any failure is typed, diagnosed, and returned; nothing falls back.
pub fn configure_and_init(
    exe_dir: &Path,
    registry_path: Option<&Path>,
) -> Result<(), GstInitError> {
    let paths = GstRuntimePaths::discover(exe_dir).map_err(|error| fail("discovery", error.to_string()))?;
    paths.apply_env();

    // Without an explicit registry file GStreamer has to rescan every plugin
    // DLL in the SDK on this machine, which measured 7.7-11.2 s cold. A file
    // under the app-data directory survives restarts and makes later launches
    // reuse the cache. An operator-provided GST_REGISTRY always wins.
    if let Some(path) = registry_path {
        if std::env::var_os("GST_REGISTRY").is_none() {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        fail("registry-dir", format!("{}: {error}", parent.display()))
                    })?;
                }
            }
            std::env::set_var("GST_REGISTRY", path);
        }
    }
    tracing::info!(
        target: "octavius_shell",
        root = %paths.root.display(),
        registry = ?std::env::var_os("GST_REGISTRY"),
        "GStreamer preview runtime selected"
    );
    ner_decoder::gstreamer_plugins_ready().map_err(|error| fail("plugin-discovery", format!("{error:#}")))?;
    Ok(())
}

fn fail(stage: &'static str, reason: String) -> GstInitError {
    crate::preview_diag::diag().record_gstreamer_failure(stage, "startup", "<runtime>", reason.clone());
    tracing::error!(target: "octavius_shell", stage, %reason, "GStreamer preview decoder unavailable");
    GstInitError { stage, reason }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_rejects_a_runtime_with_missing_plugins() {
        let root = std::env::temp_dir().join(format!("gst-discovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/gstreamer-1.0-0.dll"), b"stub").unwrap();
        let error = GstRuntimePaths::from_root(root.clone()).unwrap_err();
        assert!(matches!(error, GstDiscoveryError::Incomplete { .. }));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn discovery_accepts_a_complete_runtime() {
        let root = std::env::temp_dir().join(format!("gst-complete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for rel in REQUIRED_FILES {
            let file = root.join(rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"stub").unwrap();
        }
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/gstreamer-1.0-0.dll"), b"stub").unwrap();
        let paths = GstRuntimePaths::from_root(root.clone()).unwrap();
        assert_eq!(paths.plugins, root.join("lib").join("gstreamer-1.0"));
        assert!(
            paths
                .path_env(Some(std::ffi::OsStr::new("C:/existing")))
                .unwrap()
                .to_string_lossy()
                .contains("C:/existing")
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn discovery_accepts_packaged_dlls_beside_executable() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("gstreamer-runtime");
        for rel in REQUIRED_FILES {
            let file = root.join(rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"stub").unwrap();
        }
        std::fs::write(temp.path().join("gstreamer-1.0-0.dll"), b"stub").unwrap();
        assert_eq!(GstRuntimePaths::from_root(root).unwrap().bin, temp.path());
    }
}
