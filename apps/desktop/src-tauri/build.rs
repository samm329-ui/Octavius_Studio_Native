//! Build script for the Octavius Studio desktop binary.
//!
//! In addition to letting Tauri generate its context, this gates every build
//! (debug and release) on the pinned Chromium browser runtime being present
//! and complete under `browser-runtime/`. A developer who deletes or empties
//! that directory must get a readable failure here — never a binary whose
//! entire Agent X browser feature is dead at runtime with
//! `BROWSER_HOST_ENV_FAILED: no browser runtime found`.

use sha2::{Digest, Sha256};
use std::path::Path;

fn main() {
    verify_onnx_runtime();
    tauri_build::build();
    verify_browser_runtime();
    verify_ffmpeg_runtime();
    verify_gstreamer_runtime();
    embed_test_manifest();
}

/// Require the same native inference runtime on development and packaged hosts.
fn verify_onnx_runtime() {
    let manifest_path = Path::new("onnx-runtime-manifest.json");
    println!("cargo:rerun-if-changed={}", manifest_path.display());
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(manifest_path).expect("missing ONNX runtime manifest"),
    ).expect("invalid ONNX runtime manifest");
    let archives = manifest["archives"].as_array().expect("missing ONNX archives");
    for archive in archives {
        for file in archive["files"].as_array().expect("missing ONNX files") {
            let target = file["target"].as_str().expect("missing ONNX target");
            let expected = file["sha256"].as_str().expect("missing ONNX hash");
            let path = Path::new("onnx-runtime").join(target);
            println!("cargo:rerun-if-changed={}", path.display());
            assert_eq!(sha256_file(&path), expected,
                "ONNX runtime missing or changed at {}. Run packaging/scripts/prepare-onnx-runtime.py", path.display());
        }
    }
    println!("cargo:warning=Pinned ONNX Runtime and DirectML verified");
}

/// Embed a Common-Controls v6 application manifest into TEST harness
/// binaries only.
///
/// `tauri_build::build()` embeds a manifest into the `bin` target, but NOT
/// into `cargo test` harness binaries. Without a manifest the loader binds
/// the old comctl32 v5, which lacks `TaskDialogIndirect` that linked code
/// imports — every `cargo test` binary then dies at load time with
/// STATUS_ENTRYPOINT_NOT_FOUND before main() runs.
///
/// The manifest is compiled to a .res with the Windows SDK `rc.exe` and
/// linked into every test target; a resource-level manifest cannot be
/// reordered away by link-flag handling the way /MANIFESTINPUT can.
fn embed_test_manifest() {
    let manifest_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        "\n",
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">"#,
        "\n",
        r#"  <dependency>"#,
        "\n",
        r#"    <dependentAssembly>"#,
        "\n",
        r#"      <assemblyIdentity"#,
        "\n",
        r#"        type="win32""#,
        "\n",
        r#"        name="Microsoft.Windows.Common-Controls""#,
        "\n",
        r#"        version="6.0.0.0""#,
        "\n",
        r#"        processorArchitecture="*""#,
        "\n",
        r#"        publicKeyToken="6595b64144ccf1df""#,
        "\n",
        r#"        language="*""#,
        "\n",
        r#"      />"#,
        "\n",
        r#"    </dependentAssembly>"#,
        "\n",
        r#"  </dependency>"#,
        "\n",
        r#"</assembly>"#,
        "\n",
    );

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR is set by cargo");
    let rc_path = std::path::Path::new(&out_dir).join("test-harness.rc");
    let res_path = std::path::Path::new(&out_dir).join("test-harness.res");

    // Only recompile when the manifest text changes.
    let res_up_to_date = std::fs::read_to_string(&res_path)
        .ok()
        .map(|existing| existing.len() > 0)
        .unwrap_or(false)
        && std::fs::read_to_string(&rc_path)
            .map(|rc| rc.contains("Common-Controls"))
            .unwrap_or(false);

    if !res_up_to_date {
        std::fs::write(
            &rc_path,
            format!("LANGUAGE 0x00, 0x00\n1 24 \"test-harness.manifest\"\n"),
        )
        .expect("write test-harness.rc");
        std::fs::write(rc_path.with_file_name("test-harness.manifest"), manifest_xml)
            .expect("write test-harness.manifest");

        // Locate rc.exe from the Windows SDK (same search Tauri/MSVC tooling
        // uses). If absent, skip embedding: tests then fail with the loader
        // error this exists to fix, but the build itself still succeeds.
        let rc_exe = locate_rc_exe();
        let Some(rc_exe) = rc_exe else {
            println!("cargo:warning=rc.exe not found; test binaries will lack the Common-Controls manifest");
            return;
        };
        let status = std::process::Command::new(&rc_exe)
            .arg("/nologo")
            .arg(format!("/fo{}", res_path.display()))
            .arg(&rc_path)
            .current_dir(std::path::Path::new(&out_dir))
            .output();
        match status {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                panic!(
                    "rc.exe failed ({}): {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            Err(e) => panic!("failed to run rc.exe: {e}"),
        }
    }

    // NOTE: `cargo:rustc-link-arg-tests` covers only integration tests; the
    // lib unit-test harness is a `--test`-compiled Lib target and would NOT
    // receive it (rust-lang/cargo#1061). Use the all-targets form so the
    // harness gets the manifest too. For the `bin` target tauri already
    // embeds its own id-1 RT_MANIFEST via resource.lib; MSVC keeps the FIRST
    // id-1 resource it sees, and tauri's res is linked last (it wins for the
    // bin), so production packaging is unchanged.
    // All-targets form. The lib unit-test harness is a lib target compiled
    // with `--test` — the exact binary that dies with
    // STATUS_ENTRYPOINT_NOT_FOUND without comctl32 v6 — and cargo has no
    // instruction scoped to it. `bin` targets carry Tauri's own manifest, so
    // building the bin together with this res trips CVT1100 (duplicate id-1
    // RT_MANIFEST); run tests with explicit --lib/--test filters.
    // All-targets: `-tests` does not reach the lib unit-test harness (a lib
    // target compiled with `--test`), which is the binary that needs this.
    // The resource is language-neutral (see the .rc below), so it does not
    // collide with Tauri's own id-1 manifest in the `bin` target.
    println!("cargo:rustc-link-arg={}", res_path.display());
}

/// Find Windows SDK rc.exe in the standard kits layout.
fn locate_rc_exe() -> Option<std::path::PathBuf> {
    let kits = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut best: Option<(std::path::PathBuf, String)> = None;
    let Ok(entries) = std::fs::read_dir(kits) else {
        return None;
    };
    for entry in entries.flatten() {
        let candidate = entry.path().join("x64").join("rc.exe");
        if candidate.exists() {
            let ver = entry.file_name().to_string_lossy().to_string();
            if best.as_ref().map(|(_, v)| ver > *v).unwrap_or(true) {
                best = Some((candidate, ver));
            }
        }
    }
    best.map(|(p, _)| p)
}

/// Fail the build when the pinned Chromium runtime is missing, unpinned
/// (REPLACE_ME placeholders), or missing a required file. Mirrors the
/// manifest validation that `packaging/scripts/build-release.ps1` performs
/// at release time so `cargo check`/`cargo build` catch it earlier.
fn verify_browser_runtime() {
    if std::env::var("OCTAVIUS_SKIP_BROWSER_VERIFY")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
    {
        println!("cargo:warning=OCTAVIUS_SKIP_BROWSER_VERIFY set — skipping browser-runtime check");
        return;
    }

    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory");
    let manifest_path = Path::new(&manifest_dir)
        .join("browser-runtime")
        .join("manifest.json");

    let Ok(manifest_text) = std::fs::read_to_string(&manifest_path) else {
        fail(&format!(
            "browser-runtime/manifest.json is missing (expected at {})\n\
             see docs/40_ARCHITECTURE_SURVEYS/system_INFO/browser/final_Browser_experience.md and\n\
             apps/desktop/src-tauri/browser-runtime/README.txt",
            manifest_path.display()
        ));
    };

    if manifest_text.contains("REPLACE_ME") {
        fail(
            "browser-runtime/manifest.json still contains REPLACE_ME placeholders — \
             the Chromium runtime is not pinned",
        );
    }

    // Extract "requiredFiles" without pulling a JSON crate into build-deps:
    // the manifest is machine-written and this array is one JSON array of
    // quoted strings, so a line-oriented scan is sufficient and stable.
    let required: Vec<String> = manifest_text
        .lines()
        .skip_while(|line| !line.contains("\"requiredFiles\""))
        .skip(1)
        .take_while(|line| !line.contains("]"))
        .filter_map(|line| {
            let trimmed = line.trim().trim_end_matches(',');
            let inner = trimmed.trim_matches('"');
            if inner.is_empty() || trimmed == inner && !trimmed.starts_with('"') {
                None
            } else {
                Some(inner.to_string())
            }
        })
        .collect();

    if required.is_empty() {
        fail("browser-runtime/manifest.json has an empty requiredFiles list");
    }

    let runtime_dir = manifest_path.parent().expect("manifest has a parent");
    for file in &required {
        if !runtime_dir.join(file).exists() {
            fail(&format!(
                "browser-runtime is missing required file: {}\n\
                 populate apps/desktop/src-tauri/browser-runtime/ per README.txt"
                , runtime_dir.join(file).display()
            ));
        }
    }

    let manifest: serde_json::Value = serde_json::from_str(&manifest_text)
        .unwrap_or_else(|e| fail(&format!("invalid browser manifest: {e}")));
    let executable = manifest["browser"]["executable"].as_str()
        .unwrap_or_else(|| fail("browser manifest has no executable"));
    if Path::new(executable).file_name().and_then(|s| s.to_str()) != Some(executable) {
        fail("browser executable must be a filename");
    }
    let expected = manifest["browser"]["sha256"].as_str()
        .unwrap_or_else(|| fail("browser manifest has no executable SHA-256"));
    let actual = sha256_file(&runtime_dir.join(executable));
    if expected.len() != 64 || !actual.eq_ignore_ascii_case(expected) {
        fail(&format!("browser executable SHA-256 mismatch: expected {expected}, actual {actual}"));
    }

    println!(
        "cargo:warning=browser runtime pinned: {} files verified",
        required.len()
    );
}

/// Emit a readable warning and fail the build. `cargo:warning=` alone does
/// not fail, so pair it with an explicit error line and a non-zero exit.
fn fail(message: &str) -> ! {
    println!("cargo:warning=BUILD FAILED: {message}");
    eprintln!("\nerror: browser runtime verification failed: {message}\n");
    std::process::exit(1);
}

/// Fail the build when the pinned FFmpeg binaries are missing or their
/// SHA-256 hashes do not match the recorded values for FFmpeg 9.0.2.
///
/// Checks both `ffmpeg.exe` and `ffprobe.exe` in the staged build directory
/// next to the crate (`<manifest_dir>/ffmpeg-9.0.2-essentials_build/bin/`).
/// Verifies integrity before packaging so a corrupt or swapped binary never
/// reaches the application bundle.
fn verify_ffmpeg_runtime() {
    if std::env::var("OCTAVIUS_SKIP_FFMPEG_VERIFY")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
    {
        println!("cargo:warning=OCTAVIUS_SKIP_FFMPEG_VERIFY set — skipping FFmpeg check");
        return;
    }

    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory");
    let ffmpeg_dir = Path::new(&manifest_dir)
        .join("ffmpeg-9.0.2-essentials_build")
        .join("bin");

    let ffmpeg_path = ffmpeg_dir.join("ffmpeg.exe");
    let ffprobe_path = ffmpeg_dir.join("ffprobe.exe");

    const EXPECTED_FFMPEG_HASH: &str = "3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec";
    const EXPECTED_FFPROBE_HASH: &str = "f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52";

    if !ffmpeg_path.is_file() {
        fail(&format!(
            "FFmpeg binary missing: {}\n\
             Place ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe next to the crate source.",
            ffmpeg_path.display()
        ));
    }
    if !ffprobe_path.is_file() {
        fail(&format!(
            "FFprobe binary missing: {}\n\
             Place ffmpeg-9.0.2-essentials_build/bin/ffprobe.exe next to the crate source.",
            ffprobe_path.display()
        ));
    }

    let ffmpeg_hash = sha256_file(&ffmpeg_path).to_lowercase();
    let ffprobe_hash = sha256_file(&ffprobe_path).to_lowercase();

    if ffmpeg_hash != EXPECTED_FFMPEG_HASH {
        fail(&format!(
            "FFmpeg integrity failure: {}\n  expected SHA-256 {EXPECTED_FFMPEG_HASH}\n  actual   SHA-256 {}\n\
             The binary has been modified or replaced. Restore from the pinned build.",
            ffmpeg_path.display(),
            ffmpeg_hash
        ));
    }
    if ffprobe_hash != EXPECTED_FFPROBE_HASH {
        fail(&format!(
            "FFprobe integrity failure: {}\n  expected SHA-256 {EXPECTED_FFPROBE_HASH}\n  actual   SHA-256 {}\n\
             The binary has been modified or replaced. Restore from the pinned build.",
            ffprobe_path.display(),
            ffprobe_hash
        ));
    }

    println!(
        "cargo:warning=FFmpeg 9.0.2 pinned: ffmpeg={} ffprobe={}",
        &ffmpeg_hash[..16], &ffprobe_hash[..16]
    );
}

/// Report the GStreamer SDK discovered for the optional preview decoder.
///
/// Unlike FFmpeg, GStreamer is gated at runtime (`OCTAVIUS_VIDEO_DECODER`), so
/// a missing or relocated SDK must not break a build whose default decoder is
/// still FFmpeg. The Rust bindings' own build script is authoritative: if the
/// SDK cannot be found, that dependency fails with its own error. Here we only
/// surface which root and plugins were seen, so packaging can verify the same
/// set on a clean machine.
fn verify_gstreamer_runtime() {
    if std::env::var("OCTAVIUS_SKIP_GSTREAMER_VERIFY")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
    {
        println!("cargo:warning=OCTAVIUS_SKIP_GSTREAMER_VERIFY set — skipping GStreamer check");
        return;
    }

    let Ok(root) = std::env::var("GSTREAMER_ROOT_X86_64") else {
        println!("cargo:warning=GStreamer SDK root not set — preview decoder will stay on FFmpeg unless configured");
        return;
    };

    let required = [
        "bin/gstreamer-1.0-0.dll",
        "bin/gstapp-1.0-0.dll",
        "bin/gstvideo-1.0-0.dll",
        "bin/pkg-config.exe",
        "lib/gstreamer-1.0/gstcoreelements.dll",
        "lib/gstreamer-1.0/gstplayback.dll",
        "lib/gstreamer-1.0/gstapp.dll",
        "lib/gstreamer-1.0/gstvideoconvertscale.dll",
    ];
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|rel| !Path::new(&root).join(rel).is_file())
        .collect();

    if missing.is_empty() {
        println!("cargo:warning=GStreamer SDK present at {root} (core + preview plugins verified)");
    } else {
        println!(
            "cargo:warning=GStreamer SDK incomplete at {root} (missing: {}); preview decoder will stay on FFmpeg",
            missing.join(", ")
        );
    }
}

/// Stream the SHA-256 hash of a file (hex-encoded, lowercase).
fn sha256_file(path: &Path) -> String {
    use std::io::Read;

    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => return format!("<read error: {e}>"),
    };
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) => return format!("<read error: {e}>"),
        }
    }
    hex::encode(hasher.finalize())
}
