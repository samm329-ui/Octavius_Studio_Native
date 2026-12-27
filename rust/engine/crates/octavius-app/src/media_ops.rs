//! N12 media import — the user-reachable entry point for the media registry.
//!
//! The audit's N12 HIGH finding was that the media registry (probe, hash,
//! thumbnail, `AssetRegistry`) existed in `octavius-media` but was **not
//! reachable from the shipped application**: "Media import therefore has no
//! user-reachable entry point at all." This module is that entry point.
//!
//! TS authority for the import contract:
//!   - `store/upload-store.ts` `handleFileUpload` — a picked file is probed
//!     for real metadata and becomes a media asset; nothing is fabricated.
//!   - `panels/project-panel.tsx` — the browser lists the assets and shows
//!     name / type / duration / size.
//!
//! Every value written here comes from a real probe of a real file on disk.
//! When probing fails the import is reported as a failure; the asset is never
//! inserted with invented metadata (NO-FAKE-PARITY).

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use octavius_core::commands::add_media_asset;
use octavius_core::model::{AssetProvenance, MediaAsset, StorageMode, StoredMediaProbeV1};

use crate::dispatch::Store;

/// Outcome of importing one file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedAsset {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub duration_ms: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Real on-disk size in bytes. Reported so the UI never has to invent a
    /// `0` placeholder (the "0B row" defect): a media row with no size is
    /// indistinguishable from a broken import.
    pub size_bytes: u64,
    /// Absolute filesystem path — the canonical native source identity.
    pub path: String,
    /// Content hash for managed imports. Linked files have a path identity.
    pub hash: Option<String>,
    /// Persistent storage identity decided at prepare time (F3 step 2):
    /// `Managed` for copied content-addressed imports, `Linked` for external
    /// large-video imports. Threaded to the IPC boundary so the TS side can
    /// persist the same identity it registers.
    pub storage_mode: StorageMode,
    /// Real frame rate from the probe, so the UI never falls back to a
    /// fabricated 30fps and mis-times the clip it is about to create.
    pub fps: Option<f64>,
    /// Display rotation in degrees, when the probe detected one.
    pub rotation_deg: Option<f64>,
    /// Variable-frame-rate flag: average rate in `fps`/`duration_ms`, with
    /// unevenly spaced frames underneath.
    pub vfr: bool,
    /// The user's original filename, preserved across the content-addressed
    /// copy. `name` is the stored hash name (`a1b2c3…mp4`) because project
    /// storage dedupes by content; the panel must still show what the user
    /// dropped in, so this rides alongside it.
    pub source_name: String,
    /// Whether the stored hash name was replaced by `source_name` in the media
    /// library. A rename that found no matching row stays `false` and keeps the
    /// storage name, so the panel can never show a name the store rejected.
    pub renamed: bool,
}

/// Map a file extension to the TS media kind.
///
/// Delegates to the canonical registry in `ner_decoder::formats` so this layer
/// and the native frame-provider gate can never disagree about what a file is.
/// That disagreement was the actual bug: extensions the editor UI accepted were
/// rejected here, and audio extensions that were missing fell through to
/// `"video"` and landed on a video track, where no audio could ever be decoded
/// for them.
///
/// The registry has no `_ => "video"` catch-all of its own — it returns
/// `Unknown` for a name it does not know. This function keeps the historical
/// `video` fallback because the drop path has always assumed motion for an
/// unrecognised file and a video decoder failing on an audio file is harmless,
/// whereas refusing to try is not.
pub fn kind_for_extension(ext: &str) -> &'static str {
    match octavius_media::class_for_extension(ext) {
        octavius_media::MediaClass::Video => "video",
        octavius_media::MediaClass::Image => "image",
        octavius_media::MediaClass::Audio => "audio",
        octavius_media::MediaClass::Text => "video",
        octavius_media::MediaClass::Unknown => "video",
    }
}

/// Map a file extension to a MIME type.
///
/// Delegates to the canonical registry for the same reason as
/// [`kind_for_extension`]. Unknown extensions return
/// `application/octet-stream` (honest "we do not know") rather than guessing
/// a media type, which is what lets the content sniffers run.
pub fn mime_for_extension(ext: &str) -> &'static str {
    octavius_media::mime_for_extension(ext)
}

/// Byte size of a real file, or `0` when it cannot be read.
///
/// A missing/unreadable file is not an import failure here — the probe and the
/// `is_file` guard upstream already own that decision — so this never fails an
/// otherwise valid import.
pub fn file_size_bytes(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Import a media file into the project's media library.
///
/// Probes the file for real metadata (duration / dimensions) and inserts a
/// `MediaAsset` through the normal command path so it participates in
/// undo/redo like every other edit. Returns the created asset.
///
/// The import is transactional: if probing fails, nothing is written.
pub fn import_media_file(store: &mut Store, path: &Path) -> Result<ImportedAsset> {
    import_media_file_with_provenance(store, path, None)
}

/// Import a media file, keeping the user's original filename in the media library.
///
/// Project storage names files by content hash (`a1b2c3…mp4`) so identical bytes
/// dedupe instead of duplicating. That is correct for the filesystem but wrong
/// for the panel: the user dropped `holiday.mp4` and must keep seeing that. This
/// entry point carries the original name through to `MediaAsset.name` while the
/// stored path keeps the hash name.
pub fn import_media_file_as(
    store: &mut Store,
    path: &Path,
    original_name: Option<&str>,
) -> Result<ImportedAsset> {
    import_media_file_as_prehashed(store, path, original_name, None, None)
}

/// [`import_media_file_as`] that accepts a caller-precomputed content hash
/// (the desktop ingest hashes the source to content-address the stored
/// copy; the stored copy is byte-identical, so re-hashing would double that
/// cost) and an optional cancellation check honored between the heavy
/// stages.
pub fn import_media_file_as_prehashed(
    store: &mut Store,
    path: &Path,
    original_name: Option<&str>,
    precomputed_hash: Option<String>,
    cancel: Option<&dyn Fn() -> bool>,
) -> Result<ImportedAsset> {
    let prepared = prepare_import_with_provenance(path, None, precomputed_hash, cancel)?;
    commit_import_as(store, prepared, original_name)
}

/// Commit and keep the user's original filename as the display name.
/// The reducer's `AddMediaAsset` is prepend-only, so re-adding would
/// duplicate the row — instead the store replaces the name in place through
/// the same update path the UI uses, keeping the id (and every clip pointing
/// at it) untouched.
///
/// Call with the `Store` lock held; commit is the only heavy step and it is
/// reducer work, never I/O.
pub fn commit_import_as(
    store: &mut Store,
    prepared: PreparedMediaImport,
    original_name: Option<&str>,
) -> Result<ImportedAsset> {
    let imported = commit_import(store, prepared)?;
    let Some(original) = original_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .filter(|name| *name != imported.name)
    else {
        return Ok(imported);
    };

    // One command, one identity: the reducer's `AddMediaAsset` is prepend-only,
    // so re-adding would duplicate the row. Instead the store is asked to replace
    // the name in place through the same update path the UI uses, keeping the id
    // (and therefore every clip pointing at it) untouched.
    let renamed = update_media_asset_name(store, &imported.id, original);
    Ok(ImportedAsset {
        name: original.to_string(),
        source_name: original.to_string(),
        renamed,
        ..imported
    })
}

/// Import-free half of the heavy pipeline, in one value: everything required
/// to register the asset once the caller holds the store lock.
///
/// Split out so the interactive-critical `Store` mutex is held for exactly
/// the reducer dispatch — never across hashing, copying or ffprobe.
pub struct PreparedMediaImport {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub duration_ms: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub rotation_deg: Option<f64>,
    pub vfr: bool,
    pub probe: Option<StoredMediaProbeV1>,
    pub hash: Option<String>,
    pub size_bytes: u64,
    pub path: PathBuf,
    pub provenance: Option<AssetProvenance>,
    /// Storage identity from [`ImportSource`]: copied imports are `Managed`,
    /// external large-video imports are `Linked`. Decided here, persisted by
    /// [`commit_import`], never re-derived from file size afterwards.
    pub storage_mode: StorageMode,
}

/// Heavy, store-free half of the import: validate, hash (or accept a
/// caller-precomputed hash — the desktop ingest hashes the source to
/// content-address the stored copy, and the copy is byte-identical so
/// hashing it again would double that cost on the hot path) and probe.
/// Nothing here touches the `Store`.
///
/// `precomputed_hash`, when present, is used verbatim; it must be the
/// SHA-256 of the bytes at `path` (the caller is responsible for that
/// correspondence — the desktop ingest supplies the hash it computed over
/// the identical source bytes).
/// Observational timing for the probe half of an import. Returned by
/// [`prepare_import_with_provenance_timed`] for Stage A measurement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProbeTiming {
    /// ffprobe (or still-header parse) duration, microseconds.
    pub probe_us: u64,
    /// Hash duration, microseconds (zero when a precomputed hash was supplied).
    pub hash_us: u64,
}

pub fn prepare_import_with_provenance(
    path: &Path,
    provenance: Option<AssetProvenance>,
    precomputed_hash: Option<String>,
    cancel: Option<&dyn Fn() -> bool>,
) -> Result<PreparedMediaImport> {
    prepare_import_with_provenance_timed(path, provenance, precomputed_hash, cancel)
        .map(|(prepared, _timing)| prepared)
}

/// [`prepare_import_with_provenance`] with an observational timing record.
/// Probing/hashing behavior is unchanged.
pub fn prepare_import_with_provenance_timed(
    path: &Path,
    provenance: Option<AssetProvenance>,
    precomputed_hash: Option<String>,
    cancel: Option<&dyn Fn() -> bool>,
) -> Result<(PreparedMediaImport, ProbeTiming)> {
    prepare_media_import(path, provenance, ImportSource::Managed(precomputed_hash), cancel)
}

enum ImportSource {
    Managed(Option<String>),
    LinkedVideo,
}

/// Probe an external video for playback directly from the selected file.
pub fn prepare_linked_video_import(
    path: &Path,
    cancel: Option<&dyn Fn() -> bool>,
) -> Result<(PreparedMediaImport, ProbeTiming)> {
    prepare_media_import(path, None, ImportSource::LinkedVideo, cancel)
}

fn stored_media_probe(media: octavius_media::media_probe::MediaProbe) -> Result<StoredMediaProbeV1> {
    Ok(StoredMediaProbeV1 {
        schema_version: 1,
        duration_ms: media.duration_ms,
        width: media.width,
        height: media.height,
        fps: media.fps,
        sample_rate: media.sample_rate,
        channels: media.channels,
        format_name: media.format_name,
        video_codec: media.video_codec,
        audio_codec: media.audio_codec,
        rotation_deg: media.rotation_deg,
        vfr: media.vfr,
        extra: std::collections::BTreeMap::from([
            ("sourceProbe".to_string(), serde_json::Value::from("ffprobe")),
            ("sourceStreams".to_string(), serde_json::to_value(&media.source_streams)?),
        ]),
    })
}

fn prepare_media_import(
    path: &Path,
    provenance: Option<AssetProvenance>,
    source: ImportSource,
    cancel: Option<&dyn Fn() -> bool>,
) -> Result<(PreparedMediaImport, ProbeTiming)> {
    let mut timing = ProbeTiming::default();
    if !path.is_file() {
        anyhow::bail!("import failed: '{}' is not a file", path.display());
    }
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let kind = kind_for_extension(ext);
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("asset")
        .to_string();
    let id = uuid::Uuid::new_v4().to_string();

    if cancel.is_some_and(|c| c()) {
        anyhow::bail!("import cancelled for {}", path.display());
    }

    let hash_t0 = Instant::now();
    let storage_mode = match &source {
        ImportSource::LinkedVideo => StorageMode::Linked,
        ImportSource::Managed(_) => StorageMode::Managed,
    };
    let hash = match source {
        ImportSource::LinkedVideo => None,
        ImportSource::Managed(Some(hash)) if !hash.trim().is_empty() => Some(hash),
        ImportSource::Managed(_) => Some(
            octavius_media::media_hash::sha256_of_file(path)
                .with_context(|| format!("hash '{}'", path.display()))?,
        ),
    };
    timing.hash_us = hash_t0.elapsed().as_micros() as u64;
    if cancel.is_some_and(|c| c()) {
        anyhow::bail!("import cancelled for {}", path.display());
    }

    // Failures here bail BEFORE anything is registered (transactional).
    // A still image takes the header-parser path; video/audio shell out to
    // ffprobe with a hard wall-clock budget.
    let probe_t0 = Instant::now();
    let (record, media) = octavius_media::media_probe::probe_to_record_with_metadata(
        path,
        &id,
        hash.as_deref().unwrap_or_default(),
        cancel,
    )
    .with_context(|| format!("probe '{}'", path.display()))?;
    if hash.is_none() && (kind != "video" || record.width.is_none() || record.height.is_none()) {
        anyhow::bail!("linked media has no video stream: '{}'", path.display());
    }
    timing.probe_us = probe_t0.elapsed().as_micros() as u64;

    Ok((
        PreparedMediaImport {
            id,
            name,
            kind: kind.to_string(),
            duration_ms: record.duration_ms,
            width: record.width,
            height: record.height,
            fps: record.fps,
            rotation_deg: record.rotation_deg,
            vfr: record.vfr,
            probe: Some(stored_media_probe(media)?),
            hash,
            size_bytes: file_size_bytes(path),
            path: path.to_path_buf(),
            provenance,
            storage_mode,
        },
        timing,
    ))
}

/// Commit half of the import: build the `MediaAsset` and dispatch it through
/// the normal reducer path. Call it with the `Store` lock held; do no other
/// work inside the lock.
pub fn commit_import(store: &mut Store, prepared: PreparedMediaImport) -> Result<ImportedAsset> {
    let PreparedMediaImport {
        id,
        name,
        kind,
        duration_ms,
        width,
        height,
        fps,
        rotation_deg,
        vfr,
        probe,
        hash,
        size_bytes,
        path,
        provenance,
        storage_mode,
    } = prepared;

    // F3 step 2 invariant, enforced at NEW managed commit boundaries only:
    // a managed import must carry the ingestion hash. Linked imports carry
    // none by design. Legacy assets without a hash are unaffected (this is
    // the import path, never load).
    if storage_mode.is_managed()
        && hash
            .as_deref()
            .map(|h| h.trim().is_empty())
            .unwrap_or(true)
    {
        anyhow::bail!("managed import requires a content hash (ingestion must hash first)");
    }

    let asset = MediaAsset {
        id: id.clone(),
        name: name.clone(),
        kind: kind.to_string(),
        // SECONDS, not milliseconds. `MediaAsset.duration` is seconds
        // everywhere else in the product: the TypeScript model writes seconds
        // (upload-store's mirror divides `duration_ms` by 1000), the timeline
        // and source monitor multiply by 1000 to get milliseconds, and every
        // persisted project carries seconds. The probe reports milliseconds
        // (`ImportResult.duration_ms`), so the conversion belongs exactly here,
        // at the model boundary — storing the raw probe value made the native
        // media-row label read `0.0s` for a normal clip.
        duration: duration_ms.map(|ms| ms / 1000.0),
        width,
        height,
        fps,
        probe: probe.map(|metadata| {
            metadata.validate().map_err(anyhow::Error::msg)?;
            Ok::<_, anyhow::Error>(serde_json::to_value(metadata)?)
        }).transpose()?,
        persist_status: None,
        asset_ref: Some(id.clone()),
        decode_strategy: None,
        native_path: Some(path.to_string_lossy().into_owned()),
        source_url: provenance
            .as_ref()
            .and_then(|value| value.source_url.clone()),
        provenance,
        // F3 step 2: persist storage identity at registration. Previously the
        // ingestion hash/size were computed then discarded, forcing later
        // code to re-derive "linked vs managed" from current file size.
        storage_mode: Some(storage_mode.clone()),
        content_hash: hash.clone().filter(|h| !h.trim().is_empty()),
        size_bytes: Some(size_bytes),
        source_review: None,
        proxy: None,
    };

    if !store.dispatch(add_media_asset(asset.clone())) {
        anyhow::bail!("import failed: reducer rejected the media asset");
    }

    Ok(ImportedAsset {
        id,
        name: name.clone(),
        source_name: name,
        renamed: false,
        kind,
        duration_ms,
        width,
        height,
        fps,
        rotation_deg,
        vfr,
        size_bytes,
        path: path.to_string_lossy().into_owned(),
        hash,
        storage_mode,
    })
}

pub fn import_media_file_with_provenance(
    store: &mut Store,
    path: &Path,
    provenance: Option<AssetProvenance>,
) -> Result<ImportedAsset> {
    let prepared = prepare_import_with_provenance(path, provenance, None, None)?;
    commit_import(store, prepared)
}

/// Rename an already-inserted media asset in place, without changing its id.
///
/// Returns `false` when no asset carries that id, so a caller can report the
/// rename as skipped rather than claiming a name the panel will not show.
fn update_media_asset_name(store: &mut Store, id: &str, name: &str) -> bool {
    let Some(asset) = store.project.media_assets.iter_mut().find(|a| a.id == id) else {
        return false;
    };
    asset.name = name.to_string();
    true
}

/// One row for the Project panel's media list.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaRow {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Human-readable duration, e.g. `"1.5s"`; empty for stills.
    pub duration: String,
    /// `"1920×1080"` when known, else empty.
    pub dimensions: String,
    /// Filesystem path when the asset is backed by a real file.
    pub path: String,
    /// Real on-disk size in bytes (`0` when the file is gone).
    pub size_bytes: u64,
    /// Human-readable size, e.g. `"12.4 MB"`; empty when unknown.
    pub size: String,
}

/// Format a duration in ms the way the TS browser label does (`1.5s`).
pub fn format_duration(ms: Option<f64>) -> String {
    match ms {
        Some(v) if v.is_finite() && v > 0.0 => format!("{:.1}s", v / 1000.0),
        _ => String::new(),
    }
}

/// Format a byte count the way the TS panel does (`12.4 MB`).
///
/// Binary units (1024) with one decimal, matching the browser path's
/// human-readable labels. `0` renders as an empty string rather than `"0 B"`:
/// a zero here means "unknown", and printing `0 B` is exactly the placeholder
/// this surface exists to stop showing.
pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Project the media library into panel rows, newest first.
///
/// Ordering matches the reducer, which inserts at index 0
/// (`AddMediaAsset` → `media_assets.insert(0, asset)`), so the most recently
/// imported asset is first — the same order TS shows.
pub fn media_rows(store: &Store) -> Vec<MediaRow> {
    store
        .project
        .media_assets
        .iter()
        .map(|a| {
            let size_bytes = a
                .native_path
                .as_deref()
                .map(|p| file_size_bytes(Path::new(p)))
                .unwrap_or(0);
            MediaRow {
                id: a.id.clone(),
                name: a.name.clone(),
                kind: a.kind.clone(),
                // The model stores SECONDS (see `commit_import`); this
                // formatter keeps its millisecond contract, so convert at the
                // call site rather than redefining the formatter.
                duration: format_duration(a.duration.map(|s| s * 1000.0)),
                dimensions: match (a.width, a.height) {
                    (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w}×{h}"),
                    _ => String::new(),
                },
                path: a.native_path.clone().unwrap_or_default(),
                size_bytes,
                size: format_size(size_bytes),
            }
        })
        .collect()
}

/// Case-insensitive substring filter over name + kind, matching the TS
/// browser's search box (`project-panel.tsx` filters on the query).
pub fn filter_media_rows(rows: &[MediaRow], query: &str) -> Vec<MediaRow> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return rows.to_vec();
    }
    rows.iter()
        .filter(|r| {
            r.name.to_ascii_lowercase().contains(&q) || r.kind.to_ascii_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::Store;

    /// Write a real, decodable RGBA PNG of the requested size.
    ///
    /// `ffprobe` reads the dimensions from the *decoded* image, so a PNG with
    /// only an IHDR and no IDAT reports `width=0, height=0`. The IDAT here is
    /// a zlib stream using a single *stored* (uncompressed) deflate block, so
    /// no compression dependency is needed.
    fn write_png(path: &Path, w: u32, h: u32) {
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);

        // ── IHDR ──
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, no interlace
        push_chunk(&mut bytes, b"IHDR", &ihdr);

        // ── IDAT: one stored deflate block wrapping the raw scanlines ──
        let mut raw: Vec<u8> = Vec::with_capacity((h * (1 + w * 4)) as usize);
        for _ in 0..h {
            raw.push(0); // filter type 0 (None)
            raw.extend(std::iter::repeat(0u8).take((w * 4) as usize));
        }
        let mut zlib: Vec<u8> = vec![0x78, 0x01];
        let len = raw.len() as u16;
        zlib.push(0x01); // BFINAL=1, BTYPE=00 (stored)
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
        push_chunk(&mut bytes, b"IDAT", &zlib);

        // ── IEND ──
        push_chunk(&mut bytes, b"IEND", &[]);

        std::fs::write(path, bytes).unwrap();
    }

    fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc = Crc32::new();
        crc.update(kind);
        crc.update(data);
        out.extend_from_slice(&crc.finish().to_be_bytes());
    }

    fn adler32(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in data {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    struct Crc32(u32);
    impl Crc32 {
        fn new() -> Self {
            Crc32(0xFFFF_FFFF)
        }
        fn update(&mut self, data: &[u8]) {
            for &b in data {
                self.0 ^= b as u32;
                for _ in 0..8 {
                    let mask = (self.0 & 1).wrapping_neg();
                    self.0 = (self.0 >> 1) ^ (0xEDB8_8320 & mask);
                }
            }
        }
        fn finish(self) -> u32 {
            self.0 ^ 0xFFFF_FFFF
        }
    }

    #[test]
    fn kind_classification_matches_ts_drop_defaults() {
        assert_eq!(kind_for_extension("mp4"), "video");
        assert_eq!(kind_for_extension("MOV"), "video");
        assert_eq!(kind_for_extension("png"), "image");
        assert_eq!(kind_for_extension("wav"), "audio");
        // TS `getFileTypeFromDrag` defaults unknown types to "video".
        assert_eq!(kind_for_extension("xyz"), "video");
        assert_eq!(kind_for_extension(""), "video");
    }

    /// The product requirement's video list, verbatim.
    ///
    /// The bug this guards: the old list named ten video extensions, so `.ts`,
    /// `.mxf`, `.flv`, `.f4v`, `.wmv`, `.asf`, `.vob`, `.ogv`, `.dv`, `.dif` and
    /// `.3gp` all fell through to the `video` default — which happened to be
    /// right by accident for kind, but the native frame provider rejected them
    /// outright, so they were recognised and unusable. Classification and
    /// decodability now come from the same table.
    #[test]
    fn every_required_video_extension_classifies_as_video_or_image() {
        for ext in [
            "mp4", "mov", "avi", "mkv", "webm", "mpeg", "mpg", "ts", "mts", "m2ts", "mxf", "flv",
            "f4v", "wmv", "asf", "vob", "ogv", "dv", "dif", "3gp", "m4v", "gif",
        ] {
            let kind = kind_for_extension(ext);
            assert!(
                kind == "video" || kind == "image",
                "{ext} must be video or image, got {kind}"
            );
        }
    }

    /// The product requirement's audio list, verbatim.
    ///
    /// The bug this guards: `.eac3`, `.caf`, `.wma`, `.ac3`, `.pcm`, `.bwf`,
    /// `.dts`, `.ape`, `.au`, `.amr`, `.mid` and `.midi` were absent from the old
    /// audio list and silently became `"video"`, which placed them on a video
    /// track where no audio could ever be decoded for them.
    #[test]
    fn every_required_audio_extension_classifies_as_audio() {
        for ext in [
            "mp3", "wav", "aac", "m4a", "flac", "ogg", "opus", "aiff", "aif", "caf", "wma", "ac3",
            "eac3", "pcm", "bwf", "dts", "ape", "au", "amr", "mid", "midi",
        ] {
            assert_eq!(
                kind_for_extension(ext),
                "audio",
                "{ext} must classify as audio so it lands on an audio track"
            );
        }
    }

    #[test]
    fn mime_classification_covers_the_required_lists() {
        assert_eq!(mime_for_extension("ts"), "video/mp2t");
        assert_eq!(mime_for_extension("mxf"), "application/mxf");
        assert_eq!(mime_for_extension("bwf"), "audio/wav");
        assert_eq!(mime_for_extension("3gp"), "video/3gpp");
        assert_eq!(mime_for_extension("mid"), "audio/midi");
        assert_eq!(mime_for_extension("avif"), "image/avif");
        // Honest unknown rather than a guess, which is what lets the content
        // sniffers run.
        assert_eq!(mime_for_extension("xyz"), "application/octet-stream");
    }

    #[test]
    fn prepare_import_honours_a_pre_cancelled_token() {
        // A cancel before any work starts must bail before hashing, probing
        // or touching the store — the error names the cancellation, never a
        // spurious probe failure.
        let dir = std::env::temp_dir().join(format!("octavius-import-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.png");
        write_png(&file, 2, 2);

        match prepare_import_with_provenance(&file, None, None, Some(&|| true)) {
            Ok(_) => panic!("a pre-cancelled import must not proceed"),
            Err(err) => assert!(
                format!("{err:#}").contains("cancelled"),
                "the refusal must name the cancellation, got: {err:#}"
            ),
        }
    }

    #[test]
    fn import_missing_file_is_rejected_without_writing_anything() {
        let mut s = Store::new("media");
        let before = s.project.media_assets.len();
        let err = import_media_file(&mut s, Path::new("definitely/not/here.mp4"))
            .expect_err("missing file must fail");
        assert!(format!("{err:?}").contains("is not a file"));
        assert_eq!(
            s.project.media_assets.len(),
            before,
            "a failed import must not insert an asset"
        );
    }

    #[test]
    fn import_image_records_real_dimensions_and_lists_newest_first() {
        let dir = std::env::temp_dir().join("octavius-n12-import");
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("first.png");
        let b = dir.join("second.png");
        write_png(&a, 64, 32);
        write_png(&b, 128, 96);

        let mut s = Store::new("media");
        let ia = import_media_file(&mut s, &a).expect("import first");
        assert_eq!(ia.kind, "image");
        assert_eq!(ia.width, Some(64));
        assert_eq!(ia.height, Some(32));

        let ib = import_media_file(&mut s, &b).expect("import second");
        assert_eq!(ib.width, Some(128));

        let rows = media_rows(&s);
        assert_eq!(rows.len(), 2);
        // Reducer inserts at 0 → newest first, like the TS browser.
        assert_eq!(rows[0].name, "second.png");
        assert_eq!(rows[1].name, "first.png");
        assert_eq!(rows[0].dimensions, "128×96");
        assert_eq!(rows[0].kind, "image");
        assert!(rows[0].path.ends_with("second.png"));

        // Undo removes the import like any other edit (command path, not a
        // direct field write).
        assert!(s.undo());
        assert_eq!(media_rows(&s).len(), 1);
    }

    #[test]
    fn importing_under_a_display_name_renames_in_place_without_duplicating() {
        // Project storage names files by content hash so identical bytes dedupe.
        // The panel must still show what the user picked, which means renaming
        // the row the reducer already inserted — re-adding it would leave two
        // entries for one file, the "duplicate media" defect.
        let dir = std::env::temp_dir().join("octavius-n12-rename");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("holiday.mov");
        write_png(&src, 8, 8);

        // Reproduce the real sequence: ingest into project storage first (which
        // renames the file to `<hash16>.<ext>`), then import THAT path under the
        // name the user actually picked.
        let base = dir.join("store");
        let stored =
            crate::asset_store::ingest_media_file(&base, "proj", "Project", &src).expect("ingest");
        assert_ne!(
            stored.path.file_name().unwrap(),
            std::ffi::OsStr::new("holiday.mov"),
            "content addressing must rewrite the stored filename"
        );
        assert_eq!(stored.source_name, "holiday.mov");

        let mut s = Store::new("media");
        let imported =
            import_media_file_as(&mut s, &stored.path, Some(&stored.source_name)).expect("import");

        assert_eq!(imported.source_name, "holiday.mov");
        assert!(imported.renamed, "the supplied name must be applied");
        assert_eq!(
            media_rows(&s).len(),
            1,
            "a rename must not add a second row"
        );
        assert_eq!(
            media_rows(&s)[0].name,
            "holiday.mov",
            "the library must display the user's filename"
        );
        // The id is the identity every clip points at; a rename must not move it.
        assert_eq!(
            s.project.media_assets[0].id, imported.id,
            "renaming must not change the asset id"
        );
    }

    #[test]
    fn a_blank_or_identical_display_name_is_a_no_op() {
        let dir = std::env::temp_dir().join("octavius-n12-rename-noop");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("clip.png");
        write_png(&src, 4, 4);

        let mut s = Store::new("media");
        // Same name as the file on disk: nothing to rename.
        let same = import_media_file_as(&mut s, &src, Some("clip.png")).expect("import");
        assert!(!same.renamed);
        assert_eq!(same.source_name, "clip.png");

        // Blank and whitespace names must not blank out a real row.
        let other = dir.join("second.png");
        write_png(&other, 4, 4);
        let blank = import_media_file_as(&mut s, &other, Some("   ")).expect("import");
        assert!(!blank.renamed);
        assert_eq!(
            media_rows(&s)
                .iter()
                .find(|row| row.name == "second.png")
                .map(|row| row.name.clone()),
            Some("second.png".to_string()),
            "a blank display name must leave the real filename alone"
        );
        assert_eq!(media_rows(&s).len(), 2, "still one row per file");
    }

    #[test]
    fn search_filters_on_name_and_kind() {
        let rows = vec![
            MediaRow {
                id: "1".into(),
                name: "Beach.mp4".into(),
                kind: "video".into(),
                duration: "1.5s".into(),
                dimensions: "1920×1080".into(),
                path: "/x/Beach.mp4".into(),
                size_bytes: 1024,
                size: "1.0 KB".into(),
            },
            MediaRow {
                id: "2".into(),
                name: "Logo.png".into(),
                kind: "image".into(),
                duration: String::new(),
                dimensions: "512×512".into(),
                path: "/x/Logo.png".into(),
                size_bytes: 0,
                size: String::new(),
            },
        ];
        assert_eq!(filter_media_rows(&rows, "").len(), 2);
        assert_eq!(filter_media_rows(&rows, "beach").len(), 1);
        assert_eq!(filter_media_rows(&rows, "IMAGE").len(), 1);
        assert_eq!(filter_media_rows(&rows, "nomatch").len(), 0);
    }

    #[test]
    fn duration_formatting_matches_panel_label() {
        assert_eq!(format_duration(Some(1500.0)), "1.5s");
        assert_eq!(format_duration(Some(0.0)), "");
        assert_eq!(format_duration(None), "");
        assert_eq!(format_duration(Some(f64::NAN)), "");
    }

    /// `MediaAsset.duration` is SECONDS; the probe reports milliseconds.
    ///
    /// A 1,500 ms asset must land in the model as `1.5`, and the panel label
    /// must still read `"1.5s"` — the formatter keeps its millisecond
    /// contract, so the conversion happens at the model boundary and at the
    /// call site, not inside the formatter.
    #[test]
    fn imported_asset_duration_is_stored_in_seconds() {
        let mut store = Store::new("duration-units");
        let prepared = PreparedMediaImport {
            id: "asset-duration-1".into(),
            name: "clip.mp4".into(),
            kind: "video".into(),
            duration_ms: Some(1500.0),
            width: Some(640),
            height: Some(360),
            fps: Some(30.0),
            rotation_deg: None,
            vfr: false,
            probe: None,
            hash: None,
            size_bytes: 1024,
            path: std::path::PathBuf::from("/media/clip.mp4"),
            provenance: None,
            // Linked: this test's purpose is the duration unit conversion;
            // a managed commit would (correctly) require a hash.
            storage_mode: StorageMode::Linked,
        };

        commit_import(&mut store, prepared).expect("commit the prepared import");

        assert_eq!(
            store.project.media_assets[0].duration,
            Some(1.5),
            "the model boundary must store seconds, not the probe's milliseconds"
        );
        assert_eq!(
            media_rows(&store)[0].duration,
            "1.5s",
            "the native media row must still render the human label"
        );
    }

    #[test]
    #[ignore = "requires disposable RGB and tagged YUV fixtures in OCTAVIUS_METADATA_FIXTURES"]
    fn source_stream_metadata_real_import_roundtrip() {
        let directory = std::path::PathBuf::from(
            std::env::var_os("OCTAVIUS_METADATA_FIXTURES").expect("fixture directory")
        );
        for (name, format, bits, alpha) in [
            ("rgb8.png", "rgb24", 8, false),
            ("rgb16.png", "rgb48be", 16, false),
            ("tagged.mkv", "yuv444p10le", 10, false),
        ] {
            let prepared = prepare_import_with_provenance(&directory.join(name), None, None, None).unwrap();
            let mut store = Store::new("source-metadata-fixture");
            commit_import(&mut store, prepared).unwrap();
            let project_json = serde_json::to_string(&store.project).unwrap();
            let reopened: octavius_core::Project = serde_json::from_str(&project_json).unwrap();
            let probe = reopened.media_assets[0].probe.as_ref().unwrap();
            let stream = &probe["sourceStreams"][0];
            assert_eq!(stream["pixelFormat"], format, "{name}");
            assert_eq!(stream["componentBits"], bits, "{name}");
            assert_eq!(stream["hasAlpha"], alpha, "{name}");
            if name == "tagged.mkv" {
                assert_eq!(stream["colorSpace"], "bt709");
                assert_eq!(stream["colorRange"], "tv");
            }
        }
    }

    #[test]
    fn source_stream_metadata_survives_stored_probe_roundtrip() {
        let streams: Vec<octavius_media::media_probe::SourceStreamProbe> = serde_json::from_value(
            serde_json::json!([{"index": 0, "kind": "video", "codec": "exr",
                "pixelFormat": "gbrapf16le", "componentBits": 16, "hasAlpha": true,
                "colorTransfer": "linear", "timeBase": "1/24"}])
        ).unwrap();
        let media = octavius_media::media_probe::MediaProbe {
            source_streams: streams, ..Default::default()
        };
        let stored = stored_media_probe(media).unwrap();
        let json = serde_json::to_value(&stored).unwrap();
        let reopened: StoredMediaProbeV1 = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(reopened, stored);
        assert_eq!(json["sourceProbe"], "ffprobe");
        assert_eq!(json["sourceStreams"][0]["componentBits"], 16);
        assert_eq!(json["sourceStreams"][0]["hasAlpha"], true);
    }

    #[test]
    fn committed_import_persists_versioned_probe_metadata() {
        let mut store = Store::new("probe-persistence");
        let prepared = PreparedMediaImport {
            id: "asset-probe-1".into(),
            name: "clip.mp4".into(),
            kind: "video".into(),
            duration_ms: Some(1500.0),
            width: Some(640),
            height: Some(360),
            fps: Some(30.0),
            rotation_deg: None,
            vfr: false,
            probe: Some(StoredMediaProbeV1 {
                schema_version: 1,
                duration_ms: Some(1500.0),
                width: Some(640),
                height: Some(360),
                fps: Some(30.0),
                sample_rate: Some(48000),
                channels: Some(2),
                format_name: Some("mov,mp4".into()),
                video_codec: Some("h264".into()),
                audio_codec: Some("aac".into()),
                rotation_deg: None,
                vfr: false,
                extra: Default::default(),
            }),
            hash: None,
            size_bytes: 1024,
            path: std::path::PathBuf::from("/media/clip.mp4"),
            provenance: None,
            storage_mode: StorageMode::Linked,
        };
        commit_import(&mut store, prepared).expect("commit");
        let probe = store.project.media_assets[0].probe.as_ref().expect("probe persisted");
        assert_eq!(probe["schemaVersion"], 1);
        assert_eq!(probe["durationMs"], 1500.0);
        assert_eq!(probe["sampleRate"], 48000);
        assert_eq!(probe["audioCodec"], "aac");
    }

    #[test]
    fn mime_classification_covers_the_drop_taxonomy() {
        assert_eq!(mime_for_extension("mp4"), "video/mp4");
        assert_eq!(mime_for_extension("MOV"), "video/quicktime");
        assert_eq!(mime_for_extension("png"), "image/png");
        assert_eq!(mime_for_extension("jpeg"), "image/jpeg");
        assert_eq!(mime_for_extension("wav"), "audio/wav");
        // Unknown is honestly unknown — never a guessed media type.
        assert_eq!(mime_for_extension("xyz"), "application/octet-stream");
        assert_eq!(mime_for_extension(""), "application/octet-stream");
    }

    #[test]
    fn size_formatting_matches_the_panel_label_and_never_fakes_zero() {
        assert_eq!(format_size(0), "", "0 bytes means unknown, not '0 B'");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1024 * 1024), "1.0 MB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.0 GB");
    }

    /// The defect this closes: a native import must report the REAL byte size,
    /// so the Project Media row can never show a `0B` placeholder for a file
    /// that is genuinely on disk.
    #[test]
    fn import_reports_real_size_and_absolute_path() {
        let dir = std::env::temp_dir().join("octavius-n12-size");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sized.png");
        write_png(&file, 8, 8);
        let expected = std::fs::metadata(&file).unwrap().len();
        assert!(expected > 0);

        let mut s = Store::new("media");
        let imported = import_media_file(&mut s, &file).expect("import");
        assert_eq!(imported.size_bytes, expected, "must report the real size");
        assert!(imported.size_bytes > 0, "a real file is never 0 bytes");
        assert_eq!(imported.path, file.to_string_lossy());

        let rows = media_rows(&s);
        assert_eq!(rows[0].size_bytes, expected);
        assert!(!rows[0].size.is_empty(), "panel label must be non-empty");
    }

    #[test]
    fn missing_native_file_reports_zero_size_without_panicking() {
        // The asset row survives a deleted file; the size degrades to "unknown"
        // rather than failing the whole listing.
        let mut s = Store::new("media");
        let asset: octavius_core::model::MediaAsset = serde_json::from_value(serde_json::json!({
            "id": "gone",
            "name": "gone.mp4",
            "kind": "video",
            "nativePath": "definitely/not/here.mp4",
        }))
        .unwrap();
        s.project.media_assets.push(asset);

        let rows = media_rows(&s);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].size_bytes, 0);
        assert_eq!(rows[0].size, "");
    }

    // ── F3 step 2: persisted storage identity at commit ────────────────

    fn prepared_for_commit(
        id: &str,
        mode: StorageMode,
        hash: Option<String>,
    ) -> PreparedMediaImport {
        PreparedMediaImport {
            id: id.into(),
            name: "clip.mp4".into(),
            kind: "video".into(),
            duration_ms: Some(1500.0),
            width: Some(640),
            height: Some(360),
            fps: Some(30.0),
            rotation_deg: None,
            vfr: false,
            probe: None,
            hash,
            size_bytes: 1024,
            path: std::path::PathBuf::from("/media/clip.mp4"),
            provenance: None,
            storage_mode: mode,
        }
    }

    #[test]
    fn invalid_versioned_probe_rejects_commit_without_inserting_asset() {
        let mut store = Store::new("invalid-probe");
        let mut prepared = prepared_for_commit("bad-probe", StorageMode::Linked, None);
        prepared.probe = Some(serde_json::from_value(serde_json::json!({
            "schemaVersion": 1,
            "fps": 0.0
        })).expect("typed malformed probe"));
        let error = commit_import(&mut store, prepared).expect_err("invalid metadata rejected");
        assert!(format!("{error:#}").contains("fps must be finite and positive"));
        assert!(store.project.media_assets.is_empty());
    }

    #[test]
    fn managed_commit_without_hash_is_rejected_and_inserts_nothing() {
        let mut store = Store::new("f3-managed-hash");
        let err = commit_import(
            &mut store,
            prepared_for_commit("m1", StorageMode::Managed, None),
        )
        .expect_err("managed commit without a hash must fail closed");
        assert!(
            format!("{err:#}").contains("requires a content hash"),
            "got: {err:#}"
        );
        assert!(
            store.project.media_assets.is_empty(),
            "a rejected commit must not register an asset"
        );
    }

    #[test]
    fn managed_commit_persists_storage_identity() {
        let mut store = Store::new("f3-managed-persist");
        let hash = "a".repeat(64);
        let imported = commit_import(
            &mut store,
            prepared_for_commit("m2", StorageMode::Managed, Some(hash.clone())),
        )
        .expect("managed commit with hash");
        assert!(imported.storage_mode.is_managed());
        let asset = &store.project.media_assets[0];
        assert_eq!(asset.storage_mode, Some(StorageMode::Managed));
        assert_eq!(asset.content_hash.as_deref(), Some(hash.as_str()));
        assert_eq!(asset.size_bytes, Some(1024));
        let v = serde_json::to_value(asset).unwrap();
        assert_eq!(v["storageMode"], serde_json::json!("managed"));
        assert_eq!(v["contentHash"], serde_json::json!(hash));
        assert_eq!(v["sizeBytes"], serde_json::json!(1024));
    }

    #[test]
    fn linked_commit_persists_linked_without_hash() {
        let mut store = Store::new("f3-linked-persist");
        let imported = commit_import(
            &mut store,
            prepared_for_commit("l1", StorageMode::Linked, None),
        )
        .expect("linked commit needs no hash");
        assert!(imported.storage_mode.is_linked());
        let asset = &store.project.media_assets[0];
        assert_eq!(asset.storage_mode, Some(StorageMode::Linked));
        assert_eq!(asset.content_hash, None);
        assert_eq!(asset.size_bytes, Some(1024));
    }

    #[test]
    fn real_managed_import_persists_hash_and_size() {
        let dir = std::env::temp_dir().join("octavius-f3-persist");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("persisted.png");
        write_png(&file, 8, 8);
        let expected_size = std::fs::metadata(&file).unwrap().len();

        let mut s = Store::new("media");
        let imported = import_media_file(&mut s, &file).expect("import");
        assert!(imported.storage_mode.is_managed());
        let hash = imported.hash.expect("managed import computes a hash");
        assert_eq!(hash.len(), 64, "SHA-256 hex");

        let asset = &s.project.media_assets[0];
        assert_eq!(asset.storage_mode, Some(StorageMode::Managed));
        assert_eq!(asset.content_hash.as_deref(), Some(hash.as_str()));
        assert_eq!(asset.size_bytes, Some(expected_size));
    }
}
