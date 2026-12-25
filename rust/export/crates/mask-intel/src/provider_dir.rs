//! Filesystem-backed [`MatteFrameProvider`] for staged matte sequences.
//!
//! This is the export/playback half of the browser → native delivery bridge:
//! the browser stages frames under
//! `<root>/<set_id>/v<version>/frames/<pts_micros>.matte`, and the renderer asks
//! for a set + source timestamp. The provider only translates that request into
//! a file read; it does not re-derive timing (the caller owns the clock).
//!
//! Resolution order:
//! 1. exact microsecond file (the normal path — staging declares every key),
//! 2. nearest stored timestamp within [`ROUNDING_TOLERANCE_US`] only, covering
//!    float rounding differences between the browser's and Rust's clock math,
//! 3. `Ok(None)`, which the existing `MissingMattePolicy` turns into an error
//!    or an explicit constant. A genuinely missing frame is NEVER substituted
//!    from an adjacent frame: adjacent keys are milliseconds apart, far outside
//!    the rounding tolerance, so `missingMatte: "fail"` still fails the frame.
//!
//! Version selection is fixed when the provider is built (`set_id → version`),
//! so a project that references v2 can never read leftover v1 frames.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::cache::{cache_key, MatteCache};
use crate::error::{MaskError, MaskResult};
use crate::matte::{MatteFormat, MatteFrame};
use crate::provider::MatteFrameProvider;
use crate::store::{decode_frame, validate_id, MaskManifest};
use crate::time::MediaTime;

/// Default decoded-frame budget. Analysis-resolution r8 frames are small;
/// 64 MiB holds a few thousand of them without competing with render buffers.
pub const DEFAULT_CACHE_BYTES: usize = crate::cache::MATTE_CACHE_BYTE_BUDGET;

/// Tolerance for clock-math rounding only, in microseconds.
///
/// Both sides round `source_ms * 1000` to an integer, so at most a one-unit
/// difference is possible; 2 µs absorbs that without ever reaching a
/// neighbouring frame (a 240 fps producer still spaces frames ~4167 µs apart).
/// This is deliberately NOT the half-frame fallback used by the in-memory
/// preview provider: export must fail on a missing staged key, not render a
/// different frame as if staging had succeeded.
pub const ROUNDING_TOLERANCE_US: i64 = 2;

/// Deterministic [`MatteCache`] revision key for a staged matte set layout.
pub fn directory_cache_key(
    set_id: &str,
    version: u32,
    format: MatteFormat,
    width: u32,
    height: u32,
) -> String {
    let fmt_tag = match format {
        MatteFormat::R8Unorm => "r8",
        MatteFormat::R16Float => "r16f",
    };
    cache_key(set_id, u64::from(version), "dir", fmt_tag, width, height)
}

struct SetLayout {
    dir: PathBuf,
    manifest: MaskManifest,
    timestamps: Vec<i64>,
    cache_key: String,
}

/// Serves staged matte sets from disk through the single authoritative
/// [`MatteCache`]. Cheap to construct and `Send + Sync`.
pub struct DirectoryMatteProvider {
    root: PathBuf,
    versions: HashMap<String, u32>,
    layouts: Mutex<HashMap<String, Arc<SetLayout>>>,
    cache: Arc<Mutex<MatteCache>>,
}

impl DirectoryMatteProvider {
    /// `root` is the matte assets directory (one child per set id).
    pub fn new(root: impl Into<PathBuf>, versions: HashMap<String, u32>) -> Self {
        Self {
            root: root.into(),
            versions,
            layouts: Mutex::new(HashMap::new()),
            cache: Arc::new(Mutex::new(MatteCache::with_budget(DEFAULT_CACHE_BYTES))),
        }
    }

    pub fn with_cache_budget(mut self, budget: usize) -> Self {
        self.cache = Arc::new(Mutex::new(MatteCache::with_budget(budget)));
        self
    }

    /// Attach a shared application [`MatteCache`] so preview rendering,
    /// pressure reclamation, and `invalidate_*` commands operate on one
    /// authoritative cache instance.
    pub fn with_shared_cache(mut self, cache: Arc<Mutex<MatteCache>>) -> Self {
        self.cache = cache;
        self
    }

    /// Access the underlying [`MatteCache`] backing this provider.
    pub fn cache(&self) -> Arc<Mutex<MatteCache>> {
        Arc::clone(&self.cache)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn versions(&self) -> &HashMap<String, u32> {
        &self.versions
    }

    fn layout(&self, set_id: &str) -> MaskResult<Arc<SetLayout>> {
        if let Some(hit) = self
            .layouts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(set_id)
        {
            return Ok(Arc::clone(hit));
        }
        let version = *self
            .versions
            .get(set_id)
            .ok_or_else(|| MaskError::UnknownMatteSet(set_id.to_string()))?;
        validate_id(set_id)?;
        let dir = self.root.join(set_id).join(format!("v{version}"));
        let manifest_path = dir.join("manifest.json");
        let manifest: MaskManifest = match fs::read(&manifest_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(MaskError::InvalidMatte(format!(
                    "matte set '{set_id}' v{version} is not staged at {}",
                    manifest_path.display()
                )))
            }
            Err(e) => return Err(MaskError::Io(e)),
        };
        if manifest.mask_id != set_id || manifest.version != version {
            return Err(MaskError::InvalidMatte(format!(
                "matte set '{set_id}': staged manifest names '{}' v{}",
                manifest.mask_id, manifest.version
            )));
        }
        let timestamps = list_timestamps(&dir.join("frames"))?;
        if timestamps.is_empty() {
            return Err(MaskError::InvalidMatte(format!(
                "matte set '{set_id}' v{version} has no frames"
            )));
        }
        if manifest.frame_count != 0 && manifest.frame_count as usize != timestamps.len() {
            return Err(MaskError::InvalidMatte(format!(
                "matte set '{set_id}' v{version}: manifest promises {} frames, disk has {}",
                manifest.frame_count,
                timestamps.len()
            )));
        }
        let key = directory_cache_key(
            set_id,
            version,
            manifest.format,
            manifest.analysis_width,
            manifest.analysis_height,
        );
        let layout = Arc::new(SetLayout {
            dir,
            manifest,
            timestamps,
            cache_key: key,
        });
        self.layouts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(set_id.to_string(), Arc::clone(&layout));
        Ok(layout)
    }

    fn read_frame(&self, set_id: &str, layout: &SetLayout, pts: i64) -> MaskResult<Option<Arc<MatteFrame>>> {
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(set_id, pts, &layout.cache_key)
        {
            return Ok(Some(hit));
        }
        let path = layout.dir.join("frames").join(format!("{pts}.matte"));
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(MaskError::Io(e)),
        };
        let frame = decode_frame(&bytes)?;
        if frame.width != layout.manifest.analysis_width
            || frame.height != layout.manifest.analysis_height
            || frame.format != layout.manifest.format
        {
            return Err(MaskError::InvalidMatte(format!(
                "matte set '{set_id}' at {pts}us: frame {}x{} {:?} disagrees with manifest {}x{} {:?}",
                frame.width,
                frame.height,
                frame.format,
                layout.manifest.analysis_width,
                layout.manifest.analysis_height,
                layout.manifest.format
            )));
        }
        let arc = Arc::new(frame);
        // Never hold `self.cache` across `put`: OAMR hard-ceiling admission runs
        // reclaimers inline, including the shell's `"matte_cache"` reclaimer which
        // locks this same mutex. `put_shared` performs admission outside the lock
        // and rechecks unique-Arc/replacement accounting before committing.
        let _ = MatteCache::put_shared(&self.cache, set_id, layout.cache_key.clone(), Arc::clone(&arc));
        Ok(Some(arc))
    }
}

impl MatteFrameProvider for DirectoryMatteProvider {
    /// Fail fast when any referenced set is absent, has no published manifest,
    /// or its manifest disagrees with the version the project selected.
    /// The export worker calls this before rendering so the job reports a
    /// staging error instead of producing an unmasked video.
    fn validate(&self) -> MaskResult<()> {
        let mut sets: Vec<&String> = self.versions.keys().collect();
        sets.sort();
        for set_id in sets {
            self.layout(set_id)?;
        }
        Ok(())
    }

    fn get_matte(&self, set_id: &str, pts: MediaTime) -> MaskResult<Option<Arc<MatteFrame>>> {
        let layout = self.layout(set_id)?;
        let target = pts.micros();
        let key = match layout.timestamps.binary_search(&target) {
            Ok(_) => target,
            Err(_) => match nearest_timestamp(&layout.timestamps, target, ROUNDING_TOLERANCE_US) {
                Some(key) => key,
                None => return Ok(None),
            },
        };
        self.read_frame(set_id, &layout, key)
    }
}

fn nearest_timestamp(timestamps: &[i64], target: i64, tolerance: i64) -> Option<i64> {
    let idx = timestamps.partition_point(|&t| t < target);
    let before = idx.checked_sub(1).map(|i| timestamps[i]);
    let after = timestamps.get(idx).copied();
    let best = match (before, after) {
        (Some(a), Some(b)) => {
            if (target - a).abs() <= (b - target).abs() {
                a
            } else {
                b
            }
        }
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    ((best - target).abs() <= tolerance).then_some(best)
}

fn list_timestamps(frames_dir: &Path) -> MaskResult<Vec<i64>> {
    let entries = match fs::read_dir(frames_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(MaskError::Io(e)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if let Some(stem) = name.strip_suffix(".matte") {
            if let Ok(pts) = stem.parse::<i64>() {
                out.push(pts);
            }
        }
    }
    out.sort_unstable();
    Ok(out)
}
