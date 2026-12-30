//! Dynamic probe for system or bundled ONNX Runtime (DirectML / CPU).

use std::ffi::CStr;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use libloading::{Library, Symbol};

use crate::error::{MaskError, MaskResult};

#[repr(C)]
pub struct OrtApiBase {
    pub get_api: unsafe extern "C" fn(version: u32) -> *const std::ffi::c_void,
    pub get_version_string: unsafe extern "C" fn() -> *const c_char,
}

pub type OrtGetApiBaseFn = unsafe extern "C" fn() -> *const OrtApiBase;

/// Information about the available ONNX Runtime library on the system.
#[derive(Clone, Debug)]
pub struct OrtLibraryInfo {
    pub path: PathBuf,
    pub version: String,
    pub directml_supported: bool,
}

/// Locate and probe the ONNX Runtime dynamic library.
pub fn probe_onnxruntime() -> MaskResult<OrtLibraryInfo> {
    // Search candidates:
    // 1. Explicit environment variable ORT_LIB_PATH
    // 2. Local app / checkpoints directory
    // 3. System32 (Windows built-in ONNX Runtime with DirectML)
    let mut candidates: Vec<PathBuf> = vec![
        std::env::var("ORT_LIB_PATH").map(PathBuf::from).unwrap_or_default(),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("onnx-runtime").join("onnxruntime.dll"));
            candidates.push(dir.join("onnxruntime.dll"));
        }
    }
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from("checkpoints").join("onnxruntime.dll"));
    candidates.push(PathBuf::from("C:\\Windows\\System32\\onnxruntime.dll"));
    let candidates: Vec<PathBuf> = candidates.into_iter()
    .filter(|p| !p.as_os_str().is_empty() && p.exists())
    .collect();

    for path in &candidates {
        if let Ok(info) = probe_library_path(path) {
            return Ok(info);
        }
    }

    Err(MaskError::Io(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "No viable onnxruntime.dll found on system or checkpoints folder",
    )))
}

fn probe_library_path(path: &Path) -> Result<OrtLibraryInfo, Box<dyn std::error::Error>> {
    // DirectML is loaded lazily by ONNX Runtime. Keep the pinned sibling DLL
    // loaded for the process lifetime so Windows resolves the same dependency.
    static DIRECTML: OnceLock<Result<Library, String>> = OnceLock::new();
    if let Some(directml) = path.parent().map(|p| p.join("DirectML.dll")).filter(|p| p.is_file()) {
        let loaded = DIRECTML.get_or_init(|| unsafe { Library::new(&directml).map_err(|e| e.to_string()) });
        if let Err(error) = loaded {
            return Err(format!("Cannot load {}: {error}", directml.display()).into());
        }
    }
    unsafe {
        let lib = Library::new(path)?;
        let get_api_base: Symbol<OrtGetApiBaseFn> = lib.get(b"OrtGetApiBase")?;
        let base = get_api_base();
        if base.is_null() {
            return Err("OrtGetApiBase returned null".into());
        }

        let version_cstr = ((*base).get_version_string)();
        let version = if !version_cstr.is_null() {
            CStr::from_ptr(version_cstr).to_string_lossy().into_owned()
        } else {
            "unknown".to_string()
        };

        // Check if DirectML execution provider symbol or capability is present
        // On Windows System32, DirectML is integrated
        let directml_supported = lib.get::<*const ()>(b"OrtSessionOptionsAppendExecutionProvider_DML").is_ok();

        Ok(OrtLibraryInfo {
            path: path.to_path_buf(),
            version,
            directml_supported,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_onnxruntime_probe() {
        match probe_onnxruntime() {
            Ok(info) => {
                println!("Found ONNX Runtime at {:?}, version: {}, DirectML: {}", info.path, info.version, info.directml_supported);
                assert!(!info.version.is_empty());
            }
            Err(e) => {
                println!("System ONNX Runtime probe result: {:?}", e);
            }
        }
    }
}
