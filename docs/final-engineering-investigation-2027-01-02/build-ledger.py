"""Build the consolidated qualification ledger from reviewed source anchors.

Source and test paths are navigation evidence. They do not imply execution.
"""
import csv
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
E = "rust/engine/crates/"
X = "rust/export/crates/"
D = "apps/desktop/src-tauri/src/"
U = "apps/editor-ui/src/features/editor/"

# Capability, implementation anchors, related test filename terms, remaining gate.
ITEMS = [
    ("Project model and validation", [E+"octavius-core/src/model.rs", E+"octavius-core/src/settings_validation.rs"], "project|settings", "Cross-version project corpus and malformed-input round trips"),
    ("Store and revision fences", [E+"octavius-app/src/dispatch.rs", E+"octavius-app/src/dispatch_fenced.rs"], "native-store|batch|transaction", "Concurrent edits, cancellation and history under desktop load"),
    ("Undo and redo", [E+"octavius-app/src/dispatch_fenced.rs", E+"octavius-core/src/history.rs"], "history|undo|redo", "Long editing sessions with interrupted transactions"),
    ("Save, load and recovery", [E+"octavius-app/src/persistence_ops.rs", "apps/desktop/src-tauri/src/commands/project.rs"], "persist|recovery|project", "Crash and power-loss recovery on supported filesystems"),
    ("Version history and merges", [E+"octavius-vcs/src", "apps/desktop/src-tauri/src/commands/vcs.rs"], "vcs|historical|version", "Repository lifecycle and conflict resolution on real projects"),
    ("Timeline edits and tracks", [E+"octavius-core/src/reducer", E+"octavius-app/src/timeline_ops.rs"], "timeline|track|split|trim", "Interactive gesture and boundary coverage"),
    ("Ripple and snapping", [E+"octavius-core/src/ripple_delete.rs", "apps/desktop/src-tauri/src/commands/snap.rs"], "ripple|snap", "Multi-track lock and overlap cases in desktop"),
    ("Retime and source mapping", [E+"octavius-core/src/temporal.rs", X+"evaluation/src/clip_eval"], "retime|time-remap|source-time", "VFR and reverse media corpus with frame identity checks"),
    ("Media import and identity", [E+"octavius-media/src/registry.rs", E+"octavius-media/src/media_probe.rs", D+"commands/media.rs"], "media|import|relink", "Independent formats and relink after files move"),
    ("Decode and seek", [X+"decoder/src/video_provider.rs", X+"decoder/src/decoder_policy.rs"], "decode|seek|vfr", "Independent codec corpus and long seeks"),
    ("Audio DSP and mixing", [X+"audio/src", E+"octavius-playback/src/audio_chain.rs"], "audio|mix|dsp", "Hardware loopback continuity and complex mixes"),
    ("CPAL and clock", [E+"octavius-playback/src/audio_sink.rs", E+"octavius-playback/src/device_clock.rs", D+"playback_clock.rs"], "audio|transport|clock", "Device changes, underruns and physical output"),
    ("Legacy audio reader", [E+"octavius-playback/src/audio_session.rs", X+"decoder/src/audio_provider.rs"], "audio|reader|playback", "Repeated desktop and device qualification"),
    ("GStreamer worker and IPC", [X+"decoder/src/gstreamer_audio", X+"decoder/src/gstreamer_worker.rs", D+"gstreamer_runtime.rs"], "audio|worker|gstreamer", "Clean Windows installation and repeatable performance equivalence"),
    ("Preview scheduling", [D+"preview_scheduler.rs", D+"preview_loop"], "preview|scheduler", "Low-overhead scheduling traces and long desktop runs"),
    ("Native presentation", [D+"preview_surface", D+"monitor_presentation", U+"scene/native-preview-surface.tsx"], "preview|surface|presentation", "Physical display, occlusion, resize and multi-monitor tests"),
    ("GPU and device lifecycle", [X+"gpu/src/device.rs", X+"gpu/src/surface", X+"gpu/src/resource_budget.rs"], "gpu|device|preview", "Multiple GPU drivers and device-loss recovery"),
    ("Effects and grading", [E+"octavius-core/src/effects.rs", X+"evaluation/src/effect_eval", X+"renderer/src/effects"], "effect|color|grading", "Preview and export parity across effect combinations"),
    ("Transitions and keyframes", [E+"octavius-app/src/transition_ops.rs", X+"evaluation/src/keyframe_eval.rs", X+"evaluation/src/transition_eval.rs"], "transition|keyframe", "Boundary frames and animated transition parity"),
    ("Masks and segmentation", [E+"octavius-core/src/masks.rs", X+"mask-intel/src", D+"mask_tracking.rs"], "mask|segment|tracking", "Real model assets, long tracks and cancellation"),
    ("Color and pixel precision", [X+"color/src", X+"renderer/src/color.rs", X+"gpu/src/canonical.rs"], "color|precision|alpha|hdr", "HDR and high-bit-depth display/export measurements"),
    ("Text and typography", [X+"evaluation/src/typography_eval.rs", X+"evaluation/src/text_renderer", E+"octavius-app/src/text_ops.rs"], "text|font|typography", "Multilingual shaping, missing fonts and rendered parity"),
    ("Captions and interchange", [E+"octavius-core/src/caption_file_parse.rs", E+"octavius-core/src/caption_file_export.rs", D+"commands/captions.rs"], "caption|subtitle", "Real SRT/VTT corpora and editing/persistence round trips"),
    ("Export evaluation and rendering", [X+"runtime/src", X+"renderer/src/pipeline.rs", X+"evaluation/src"], "export|render|parity", "Long real-media preview/export comparisons"),
    ("Encoding and muxing", [X+"encoder/src", X+"muxer/src"], "export|codec|mux|format", "Independent codec/container validation and audio integrity"),
    ("Resource admission and pressure", [D+"resource_governor.rs", D+"resource_telemetry.rs", X+"protocol/src/resource_pressure.rs"], "resource|pressure|admission", "Sustained mixed workloads under real memory pressure"),
    ("Cancellation and jobs", [D+"process_lifecycle.rs", D+"commands/export_watchdog.rs"], "cancel|job|scope", "Interrupted jobs and process cleanup on desktop"),
    ("Tauri command bridge", [D+"commands/dispatch.rs", D+"app.rs", U+"bridge/dispatch-facade.ts"], "bridge|native-store|dispatch", "Real IPC round trips under concurrent edits"),
    ("React presentation and timeline", [U+"editor.tsx", U+"panels", U+"scene"], "panel|timeline|preview", "Visual and interaction qualification in packaged desktop"),
    ("AI tools and browser integration", [U+"ai", D+"ai", D+"browser"], "agent|browser|ai-", "Provider and browser integration with real configured services"),
    ("Clipping and media analysis", [E+"octavius-clipping/src", D+"commands/clipping.rs", D+"mds.rs"], "clipping|analysis|mds", "Independent media and long-running job qualification"),
    ("Audio lab", [E+"octavius-audio-lab-core/src", D+"commands/audio_lab.rs"], "audio-lab|audio-effect", "Real voice input and device/output parity"),
    ("Packaging and installation", ["packaging/scripts/build-release.ps1", "apps/desktop/src-tauri/tauri.conf.json", D+"gstreamer_runtime.rs"], "installer|packaging", "Clean Windows VM installation, playback and uninstall"),
    ("Telemetry and diagnostics", [D+"preview_diag.rs", D+"resource_telemetry.rs", X+"protocol/src"], "diagnostic|telemetry|trace", "Authorized low-overhead CPU scheduling and GPU trace"),
]


def main():
    with (HERE / "source-inventory.csv").open(encoding="utf-8", newline="") as inventory:
        candidates = [Path(row["path"]) for row in csv.DictReader(inventory)]
    tests = sorted(p for p in candidates if
                   p.name.endswith((".test.ts", "_test.rs", "_tests.rs")) or
                   (p.suffix == ".rs" and "tests" in p.parts))
    import re
    with (HERE / "qualification-ledger.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(("capability", "status", "source_anchors", "related_test_files",
                    "investigated", "evidence", "missing_or_blocked", "why_unverified"))
        for name, paths, terms, gate in ITEMS:
            missing = [p for p in paths if not (ROOT / p).exists()]
            if missing:
                raise ValueError(f"{name}: missing anchors {missing}")
            matched = [p.as_posix() for p in tests if re.search(terms, p.name, re.I)]
            status = "BLOCKED" if name == "Packaging and installation" else "UNVERIFIED"
            w.writerow((name, status, " | ".join(paths), " | ".join(matched),
                        "Source anchors and related test inventory inspected",
                        "source-inventory.csv; source-declarations.csv; test logs in this directory",
                        gate, "Source and test presence alone cannot establish the listed acceptance gate. "
                        + ("No clean Windows VM or installed candidate was available."
                           if status == "BLOCKED" else "The specific runtime or corpus gate was not completed in this investigation.")))
        for row in [
            ("UI TypeScript typecheck", "VERIFIED", "apps/editor-ui/tsconfig.json", "ui-typecheck.log", "Typecheck completed with exit 0"),
            ("Browser TypeScript typecheck", "VERIFIED", "apps/editor-ui/tsconfig.browser.json", "browser-typecheck.log", "Typecheck completed with exit 0"),
            ("Frontend production builds", "VERIFIED", "apps/editor-ui", "ui-build.log; tauri-frontend-build.log", "Next and Tauri frontend builds completed"),
            ("Desktop executable build", "VERIFIED", "apps/desktop/src-tauri", "desktop-build.log", "Custom protocol debug executable built successfully"),
            ("Desktop all-target typecheck", "FIXED AND REVERIFIED", "apps/desktop/src-tauri/tests/gstreamer_preview_integration.rs", "desktop-check.log; desktop-check-final.log", "Added missing project epoch to test fixture and all-target check passed"),
            ("Save-time media dimensions", "FIXED AND REVERIFIED", "rust/engine/crates/octavius-app/src/persistence_ops.rs", "dimension-cast-before.log; dimension-regression-test.log", "Checked conversion prevents unsigned dimension wrap"),
            ("Development frontend port", "FIXED AND REVERIFIED", "apps/editor-ui/scripts/dev-stable.js", "dev-server-port-check.log; dev-server-http-elevated.json", "Next now listens on Tauri devUrl port 3001 and returned HTTP 200"),
            ("Optional media feature compilation", "FIXED AND REVERIFIED", "rust/engine/crates/craft-media/Cargo.toml", "craft-media-all-features.log; craft-media-all-features-workspace-temp.log", "Enabled serde derive. 393 library tests passed with bounded hostile inputs and workspace temp"),
            ("Legacy desktop playback smoke", "VERIFIED", "tools/run_desktop_audio_qualification.py", "desktop-current-build/legacy-summary.json", "One bounded development-host run completed. Sustained performance remains unqualified"),
            ("Desktop library suite", "FAILED", "apps/desktop/src-tauri/src", "desktop-tests.log; desktop-tests-serial-cargo.log", "Initial run had 21 failures. See report for source and environment limitations"),
            ("Experimental GStreamer desktop playback", "FAILED", "tools/run_desktop_audio_qualification.py", "desktop-gstreamer-build.log; desktop-gstreamer-retry.log; desktop-gstreamer-localhost.log", "Two runs failed at WebView startup. With localhost available the playback probe still failed"),
            ("Windows CPU GPU disk tracing", "BLOCKED", "Windows Performance Recorder", "wpr-start.log; wpr-status.log", "WPR refused the profiling policy with 0xc5585011 even in the elevated attempt. No ETL captured"),
            ("Python trace analyzer unit test", "VERIFIED", "tools/test_analyze_media_pipeline_trace.py", "python-tools-tests.log", "One test passed"),
            ("UI full test run", "FAILED", "apps/editor-ui/tests", "ui-tests.log; ui-tests-final.log; ui-glow-retry.log; ui-legacy-retry.log", "Two full runs each lost one esbuild service process. Both isolated retries passed."),
            ("Integration manifest SHA-256", "FIXED AND REVERIFIED", "rust/export/crates/mds/src/integrations/sha256.rs", "export-all-serial.log; focused-mds.log", "Replaced incorrect local digest implementation with workspace sha2 and corrected invalid test vector. All 36 MDS tests passed"),
            ("Audio test contracts", "FIXED AND REVERIFIED", "rust/export/crates/audio/tests", "focused-audio.log", "Both audio test binaries passed after fixture levels were lowered below the master limiter ceiling"),
            ("Still image precision test", "FIXED AND REVERIFIED", "rust/export/crates/decoder/tests/color_metadata_test.rs", "focused-decoder.log", "Updated the test to require retained 16-bit canonical precision. Nine tests passed"),
            ("Transition and compositing tests", "FIXED AND REVERIFIED", "rust/export/tests/tests", "focused-transitions.log; focused-transition-engine.log", "Updated paired-transition and linear-light expectations. All selected binaries passed"),
            ("VCS subprocess and media fixture tests", "FIXED AND REVERIFIED", "rust/engine/crates/octavius-vcs/tests", "focused-vcs.log; focused-vcs-retry.log", "Read subprocess markers after libtest prefixes and normalized legacy probe fixtures before comparing canonical state. Selected binaries passed"),
            ("Root Cargo metadata", "NOT APPLICABLE", "Cargo.toml", "root-metadata-error.log", "Empty root manifest. Documented builds use separate manifests."),
        ]:
            name, status, path, evidence, detail = row
            w.writerow((name, status, path, "", detail, evidence, "", "See report for scope and limitations"))


if __name__ == "__main__":
    main()
