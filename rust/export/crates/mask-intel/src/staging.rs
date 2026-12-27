//! Native staging of browser-produced matte frames.
//!
//! The browser owns the source frames (IndexedDB). Export needs them on disk
//! before the renderer starts, under a layout the [`DirectoryMatteProvider`]
//! can serve. This module is the writer half of that contract:
//!
//! ```text
//! <assets>/mattes/<set_id>/v<version>/manifest.json
//! <assets>/mattes/<set_id>/v<version>/frames/<pts_micros>.matte
//! ```
//!
//! Delivery rules enforced here:
//! - **Immutable frames, growing sets.** A frame already published under a
//!   version is never rewritten or deleted; correcting its pixels means
//!   publishing a new `v<version>`. The set of timestamps a version covers MAY
//!   grow, because preview and export ask for different windows of the same
//!   matte (see [`MatteSetStager::finish`]).
//! - **Atomic visibility.** Frames are written to temp names and renamed; the
//!   manifest is the completion marker and is written last. A crash leaves an
//!   unmanifested directory that no provider treats as a matte set.
//! - **Complete transfers only.** Every expected timestamp must arrive,
//!   exactly once, with the contractual byte length.
//!
//! Nothing here touches the browser's source data: staging reads the frames
//! the caller already read from IndexedDB and writes only derived copies.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{MaskError, MaskResult};
use crate::matte::{MatteFormat, MatteFrame};
use crate::store::{encode_frame, validate_id, MaskManifest};
use crate::time::MediaTime;

/// Backend id recorded in staged manifests.
pub const STAGING_BACKEND_ID: &str = "rotoscope-browser";

/// What one set transfer declares up-front. `expected_pts_us` is the exact
/// list of native lookup keys the exporter will request; the transfer is
/// incomplete until every one has arrived.
#[derive(Clone, Debug)]
pub struct MatteSetSpec {
    pub set_id: String,
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub format: MatteFormat,
    pub fps: f64,
    /// Frames in the source set (the staged subset may be smaller).
    pub total_frames: u32,
    pub expected_pts_us: Vec<i64>,
}

impl MatteSetSpec {
    fn validate(&self) -> MaskResult<()> {
        validate_id(&self.set_id)?;
        if self.width == 0 || self.height == 0 {
            return Err(MaskError::InvalidMatte("zero-sized matte set".into()));
        }
        if !(self.fps.is_finite() && self.fps > 0.0) {
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' has invalid fps {}",
                self.set_id, self.fps
            )));
        }
        if self.expected_pts_us.is_empty() {
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' declares no frames",
                self.set_id
            )));
        }
        let mut seen = BTreeSet::new();
        for &pts in &self.expected_pts_us {
            if pts < 0 {
                return Err(MaskError::InvalidMatte(format!(
                    "set '{}' has negative timestamp {pts}us",
                    self.set_id
                )));
            }
            if !seen.insert(pts) {
                return Err(MaskError::InvalidMatte(format!(
                    "set '{}' declares {pts}us twice",
                    self.set_id
                )));
            }
        }
        Ok(())
    }

    fn frame_bytes(&self) -> MaskResult<usize> {
        (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(self.format.bytes_per_px()))
            .ok_or_else(|| MaskError::InvalidMatte("matte frame size overflow".into()))
    }
}

/// Result of a completed transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedMatteSet {
    pub set_id: String,
    pub version: u32,
    pub frame_count: u32,
    pub dir: PathBuf,
}

/// One in-flight set transfer. Frames accumulate in a private temp directory;
/// [`MatteSetStager::finish`] promotes them atomically to project storage.
pub struct MatteSetStager {
    spec: MatteSetSpec,
    expected: BTreeSet<i64>,
    temp_dir: PathBuf,
    received: BTreeSet<i64>,
    bytes: usize,
}

impl MatteSetStager {
    pub fn begin(temp_root: &Path, staging_id: &str, spec: MatteSetSpec) -> MaskResult<Self> {
        spec.validate()?;
        validate_staging_id(staging_id)?;
        fs::create_dir_all(temp_root)?;
        let temp_dir = temp_root.join(staging_id);
        // Exclusive creation establishes ownership, including after a process restart.
        fs::create_dir(&temp_dir)?;
        if let Err(error) = fs::create_dir(temp_dir.join("frames")) {
            let _ = fs::remove_dir(&temp_dir);
            return Err(error.into());
        }
        let expected = spec.expected_pts_us.iter().copied().collect();
        Ok(Self {
            spec,
            expected,
            temp_dir,
            received: BTreeSet::new(),
            bytes: 0,
        })
    }

    pub fn spec(&self) -> &MatteSetSpec {
        &self.spec
    }

    pub fn bytes_written(&self) -> usize {
        self.bytes
    }

    pub fn frames_written(&self) -> usize {
        self.received.len()
    }

    /// Append one frame. Rejects unknown timestamps, duplicates and payloads
    /// whose length is not exactly `width * height * bytes_per_px`.
    pub fn append(&mut self, pts_us: i64, data: &[u8]) -> MaskResult<()> {
        if !self.expected.contains(&pts_us) {
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' was not expecting a frame at {pts_us}us",
                self.spec.set_id
            )));
        }
        if !self.received.insert(pts_us) {
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' received {pts_us}us twice",
                self.spec.set_id
            )));
        }
        let expected = self.spec.frame_bytes()?;
        if data.len() != expected {
            self.received.remove(&pts_us);
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' frame {pts_us}us: expected {expected} bytes, got {}",
                self.spec.set_id,
                data.len()
            )));
        }
        let path = self.temp_dir.join("frames").join(format!("{pts_us}.matte"));
        if let Err(err) = atomic_write(&path, data) {
            self.received.remove(&pts_us);
            return Err(err);
        }
        self.bytes += data.len();
        Ok(())
    }

    /// Promote the transfer into `<assets_root>/<set_id>/v<version>/`.
    ///
    /// Frames already on disk under that version are left byte-identical;
    /// timestamps the version has never carried are added. The manifest is
    /// written last so a partially copied directory is never visible as a
    /// finished set.
    pub fn finish(self, assets_root: &Path) -> MaskResult<StagedMatteSet> {
        let missing: Vec<i64> = self
            .spec
            .expected_pts_us
            .iter()
            .copied()
            .filter(|pts| !self.received.contains(pts))
            .collect();
        if !missing.is_empty() {
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' transfer incomplete: {} frame(s) missing (first: {}us)",
                self.spec.set_id,
                missing.len(),
                missing[0]
            )));
        }

        let version_dir = assets_root
            .join(&self.spec.set_id)
            .join(format!("v{}", self.spec.version));
        finish_inner(&self, &version_dir)
    }

    /// Discard the transfer. Only this staging session's temp directory is
    /// removed.
    pub fn abort(self) {}
}

impl Drop for MatteSetStager {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.temp_dir);
    }
}

/// Promote the transfer into `<assets_root>/<set_id>/v<version>/`.
///
/// A published version is a SET of frames keyed by source timestamp. Its
/// identity (set id, version, format, analysis size) and every frame already on
/// disk are immutable — corrected pixels must publish a new version. What a
/// version may do is GROW: the preview stages the whole timeline while an
/// export stages only its mark range, so a later consumer legitimately asks for
/// timestamps an earlier publish never covered, and refusing that would turn a
/// working matte into an unrenderable one. A version that has LOST frames —
/// fewer on disk than its manifest promised — is damage, not a gap to refill,
/// so it is reported and never silently repaired. The manifest is written last,
/// so a half-copied directory is never advertised as a finished set.
fn finish_inner(stager: &MatteSetStager, version_dir: &Path) -> MaskResult<StagedMatteSet> {
    let spec = &stager.spec;
    let frames_dir = version_dir.join("frames");
    let manifest = match read_manifest(version_dir)? {
        Some(existing) => {
            verify_manifest(spec, &existing)?;
            Some(existing)
        }
        None => None,
    };
    fs::create_dir_all(&frames_dir)?;

    let on_disk = count_published_frames(&frames_dir)?;
    if let Some(published) = &manifest {
        if on_disk < published.frame_count {
            return Err(MaskError::InvalidMatte(format!(
                "set '{}' v{} is damaged: its manifest promises {} frames but {} are on disk; \
                 publish a new matte version",
                spec.set_id, spec.version, published.frame_count, on_disk
            )));
        }
    }

    let mut added = 0u32;
    for &pts in &spec.expected_pts_us {
        let path = frames_dir.join(format!("{pts}.matte"));
        if path.is_file() {
            continue;
        }
        publish_frame(&stager.temp_dir, &path, spec, pts)?;
        added += 1;
    }

    let frame_count = on_disk + added;
    if manifest.is_none() || added > 0 {
        write_manifest(
            version_dir,
            &MaskManifest {
                mask_id: spec.set_id.clone(),
                revision: u64::from(spec.version),
                backend_id: STAGING_BACKEND_ID.to_string(),
                format: spec.format,
                frame_count,
                min_confidence: 1.0,
                version: spec.version,
                fps: spec.fps,
                total_frames: spec.total_frames,
                analysis_width: spec.width,
                analysis_height: spec.height,
            },
        )?;
    }

    Ok(StagedMatteSet {
        set_id: spec.set_id.clone(),
        version: spec.version,
        frame_count,
        dir: version_dir.to_path_buf(),
    })
}

fn publish_frame(
    temp_dir: &Path,
    dest: &Path,
    spec: &MatteSetSpec,
    pts_us: i64,
) -> MaskResult<()> {
    let raw = fs::read(temp_dir.join("frames").join(format!("{pts_us}.matte")))?;
    let time = MediaTime::new(pts_us, 1, 1_000_000)
        .ok_or_else(|| MaskError::InvalidMatte("invalid time base".into()))?;
    let frame = MatteFrame::new(spec.width, spec.height, time, spec.format, raw, 1.0)?;
    atomic_write(dest, &encode_frame(&frame))
}

/// Frames a reader can resolve — `atomic_write` means every `.matte` present is
/// a complete file, so a leftover `.tmp` from an interrupted write doesn't count.
fn count_published_frames(frames_dir: &Path) -> MaskResult<u32> {
    let mut count = 0u32;
    for entry in fs::read_dir(frames_dir)? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("matte") {
            count += 1;
        }
    }
    Ok(count)
}

fn verify_manifest(spec: &MatteSetSpec, manifest: &MaskManifest) -> MaskResult<()> {
    let mismatch = manifest.mask_id != spec.set_id
        || manifest.version != spec.version
        || manifest.format != spec.format
        || manifest.analysis_width != spec.width
        || manifest.analysis_height != spec.height;
    if mismatch {
        return Err(MaskError::InvalidMatte(format!(
            "set '{}' v{} already exists with different metadata; \
             matte versions are immutable — use a new version",
            spec.set_id, spec.version
        )));
    }
    Ok(())
}

fn read_manifest(version_dir: &Path) -> MaskResult<Option<MaskManifest>> {
    let path = version_dir.join("manifest.json");
    match fs::read(&path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(MaskError::Io(e)),
    }
}

fn write_manifest(version_dir: &Path, manifest: &MaskManifest) -> MaskResult<()> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    atomic_write(&version_dir.join("manifest.json"), &bytes)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> MaskResult<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Staging ids become directory names, so they get the same escaping rules as
/// matte set ids.
fn validate_staging_id(id: &str) -> MaskResult<()> {
    validate_id(id)
}

pub use crate::staging_gc::{gc_unreferenced_versions, sweep_stale_staging, MatteVersionRefs};

