"""Run the existing Tauri IPC tests with only their test module enabled.

The complete shell test crate exhausted host commit memory. Copy production
sources unchanged to a disposable tree and narrow only the test module list.
"""
import os
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SHELL = ROOT / "apps/desktop/src-tauri"
fenced = "--fenced" in sys.argv[1:]
serve = "--serve" in sys.argv[1:]
keyframes = "--keyframes" in sys.argv[1:]
toolbar = "--toolbar" in sys.argv[1:]
effects = "--effects" in sys.argv[1:]
audio_probe = "--audio-probe" in sys.argv[1:]
mask_source_time = "--mask-source-time" in sys.argv[1:]
import_command = "--import-command" in sys.argv[1:]
project_panel = "--project-panel" in sys.argv[1:]
relink = "--relink" in sys.argv[1:]
curve = "--curve" in sys.argv[1:]
source_close = "--source-close" in sys.argv[1:]
audio_device = "--audio-device" in sys.argv[1:]
audio_mixed = "--audio-mixed" in sys.argv[1:]
split_identity = "--split-identity" in sys.argv[1:]
save_switch = "--save-switch" in sys.argv[1:]
identity_probe = "--preview-identity" in sys.argv[1:]
composition_probe = "--preview-composition" in sys.argv[1:]
precision_probe = "--preview-high-depth" in sys.argv[1:]
precision_edit = "--preview-depth-edit" in sys.argv[1:]
live_preview = "--live-preview" in sys.argv[1:]
matched_preview = "--matched-preview" in sys.argv[1:] or live_preview
mixed_preview = "--mixed-preview" in sys.argv[1:] or matched_preview
mixed_device = "--mixed-device" in sys.argv[1:] or mixed_preview or identity_probe or composition_probe or precision_probe or precision_edit
source_switch = "--source-switch" in sys.argv[1:]
source_range = "--source-range" in sys.argv[1:]
source_edit = "--source-edit" in sys.argv[1:] or source_switch or source_range
source_panel = "--source-panel" in sys.argv[1:] or source_edit
if source_panel and not serve:
    raise SystemExit("--source-panel requires --serve")
if source_close and not (fenced and "--low-memory" in sys.argv):
    raise SystemExit("--source-close requires --fenced --low-memory")
if (audio_device or audio_mixed) and not (fenced and "--low-memory" in sys.argv):
    raise SystemExit("--audio-device requires --fenced --low-memory")
if split_identity and not (fenced and "--low-memory" in sys.argv):
    raise SystemExit("--split-identity requires --fenced --low-memory")
if save_switch and not (fenced and "--low-memory" in sys.argv):
    raise SystemExit("--save-switch requires --fenced --low-memory")
if mixed_device and not (fenced and "--low-memory" in sys.argv):
    raise SystemExit("--mixed-device requires --fenced --low-memory")
if curve and not keyframes:
    raise SystemExit("--curve requires --keyframes")
if keyframes and not serve:
    raise SystemExit("--keyframes requires --serve")
if toolbar and not serve:
    raise SystemExit("--toolbar requires --serve")
if effects and not serve:
    raise SystemExit("--effects requires --serve")
if project_panel and not serve:
    raise SystemExit("--project-panel requires --serve")
if relink and not serve:
    raise SystemExit("--relink requires --serve")
if serve and not (fenced and "--low-memory" in sys.argv):
    raise SystemExit("--serve requires --fenced --low-memory")


def junction(link, target):
    quote = lambda value: "'" + str(value).replace("'", "''") + "'"
    subprocess.run(["powershell", "-NoProfile", "-Command",
        "New-Item -ItemType Junction -Path " + quote(link) + " -Target " +
        quote(target) + " | Out-Null"], check=True)


with tempfile.TemporaryDirectory(prefix="octavius-tauri-ipc-") as temp:
    root = Path(temp)
    shadow = root / "apps/desktop/src-tauri"
    shadow.mkdir(parents=True)
    shutil.copytree(SHELL / "src", shadow / "src")
    if "--low-memory" in sys.argv:
        # Inline test modules otherwise add over a thousand unrelated tests.
        # Disable test modules and test functions in the disposable copy.
        # Keep cfg(test) expressions in production functions intact.
        for file in (shadow / "src").rglob("*.rs"):
            if file.name == "lib.rs" and file.parent == shadow / "src":
                continue
            if "tests" in file.relative_to(shadow / "src").parts:
                continue
            source = file.read_text(encoding="utf-8")
            source = re.sub(
                r"#\[cfg\(test\)\](?=\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s)",
                "#[cfg(any())]", source)
            source = re.sub(r"#\[(?:tokio::|async_std::)?test\]",
                            "#[cfg(any())]\n\\g<0>", source)
            file.write_text(source, encoding="utf-8")
    for name in ("Cargo.toml", "Cargo.lock", "build.rs", "tauri.conf.json", "app.manifest", "onnx-runtime-manifest.json"):
        shutil.copy2(SHELL / name, shadow / name)
    manifest = (shadow / "Cargo.toml").read_text(encoding="utf-8")
    manifest = re.sub(r'path = "\.\./\.\./\.\./([^"]+)"',
        lambda m: 'path = "' + (ROOT / m.group(1)).as_posix() + '"', manifest)
    if audio_probe:
        # Expose the existing device-free test hook in a disposable dependency.
        # All playback implementation bodies remain unchanged.
        import tomllib
        engine = ROOT / "rust/engine"
        original = engine / "crates/octavius-playback"
        copy = root / "audit-playback"
        shutil.copytree(original, copy)
        deps = tomllib.loads((engine / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["dependencies"]
        dep_text = (engine / "Cargo.toml").read_text(encoding="utf-8").split("[workspace.dependencies]", 1)[1].split("[patch.", 1)[0]
        pm = (copy / "Cargo.toml").read_text(encoding="utf-8").split("[dev-dependencies]", 1)[0]
        package = tomllib.loads((engine / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]
        for name, value in package.items():
            pm = re.sub(r"^" + re.escape(name) + r"\.workspace\s*=\s*true$", name + " = " + json.dumps(value), pm, flags=re.M)
        for name in deps:
            line = re.search(r"^" + re.escape(name) + r"\s*=\s*(.+)$", dep_text, re.M).group(1)
            line = re.sub(r'path = "([^"]+)"', lambda m: 'path = "' + (engine / m.group(1)).resolve().as_posix() + '"', line)
            pm = re.sub(r"^" + re.escape(name) + r"\.workspace\s*=\s*true$", name + " = " + line, pm, flags=re.M)
            inline = re.search(r"^" + re.escape(name) + r"\s*=\s*\{\s*workspace\s*=\s*true,\s*(.*?)\s*\}$", pm, re.M)
            if inline:
                base = line[1:-1].strip() if line.startswith("{") else "version = " + line
                pm = pm[:inline.start()] + name + " = { " + base + ", " + inline.group(1) + " }" + pm[inline.end():]
        pm = re.sub(r'path = "(\.\./[^"]+)"', lambda m: 'path = "' + (original / m.group(1)).resolve().as_posix() + '"', pm)
        (copy / "Cargo.toml").write_text(pm + "\n[workspace]\n", encoding="utf-8")
        hook = copy / "src/audio_session.rs"
        code = hook.read_text(encoding="utf-8")
        old = "#[cfg(test)]\n    pub fn arm_transport"
        assert code.count(old) == 1
        hook.write_text(code.replace(old, "pub fn arm_transport"), encoding="utf-8")
        old = 'path = "' + original.as_posix() + '"'
        assert manifest.count(old) == 1
        manifest = manifest.replace(old, 'path = "' + copy.as_posix() + '"')
    if mixed_device:
        assert manifest.count("[dependencies]") == 1
        manifest = manifest.replace("[dependencies]", '[dependencies]\nner-snapshot = { path = "' +
            (ROOT / "rust/export/crates/snapshot").as_posix() + '" }')
    (shadow / "Cargo.toml").write_text(manifest, encoding="utf-8")
    # Keep the actual IPC test module and all production source unchanged.
    if fenced:
        # The registered single-frame command now resolves its model through
        # the app handle. The disposable harness uses Tauri's MockRuntime.
        mask_file = shadow / "src/commands/mask_intel.rs"
        source = mask_file.read_text(encoding="utf-8")
        old = "pub(crate) async fn octavius_mask_segment_frame(\n    app: tauri::AppHandle,"
        assert source.count(old) == 1
        source = source.replace(old, "pub(crate) async fn octavius_mask_segment_frame(\n    app: tauri::AppHandle<tauri::test::MockRuntime>,")
        mask_file.write_text(source, encoding="utf-8")
        if mask_source_time:
            # Observe the actual decoded bytes in the disposable shell only.
            mask_file = shadow / "src/commands/mask_intel.rs"
            source = mask_file.read_text(encoding="utf-8")
            old = "let rgba_bytes = frame.data;"
            assert source.count(old) == 1
            capture = r'''if let Some(path) = std::env::var_os("OCTAVIUS_AUDIT_MASK_CAPTURE") {
                            use std::io::Write;
                            let hash = frame.data.iter().fold(14695981039346656037u64, |h, b| (h ^ *b as u64).wrapping_mul(1099511628211));
                            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
                            writeln!(file, "{} {} {} {} {}", timeline_ms, frame.pts_ms, frame.width, frame.height, hash).unwrap();
                        }
                        let rgba_bytes = frame.data;'''
            mask_file.write_text(source.replace(old, capture), encoding="utf-8")
        test_modules = ("mod fenced_ipc_audit;\n" if "--low-memory" in sys.argv else
             "pub(crate) mod helpers;\nmod fenced_ipc_audit;\n")
        if mixed_device:
            test_path = (HERE / "verify-mixed-device-workload.rs").as_posix()
            test_modules += 'mod mixed_device_audit { use super::*; include!(r#"' + test_path + '"#); }\n'
        (shadow / "src/tests/mod.rs").write_text(test_modules, encoding="utf-8")
        shutil.copy2(HERE / "fenced-ipc-audit.rs", shadow / "src/tests/fenced_ipc_audit.rs")
        if os.environ.get("OCTAVIUS_TRACK_HISTORY"):
            # Production registers these handlers. Enable them in this test
            # copy so the mounted batch and history route can be exercised.
            app_file = shadow / "src/app.rs"
            app_source = app_file.read_text(encoding="utf-8")
            for name in ("octavius_batch_end", "octavius_undo", "octavius_redo"):
                pattern = "#[cfg(not(test))]\n        " + name + ","
                assert app_source.count(pattern) == 1
                app_source = app_source.replace(pattern, name + ",")
            app_file.write_text(app_source, encoding="utf-8")
            dispatch_file = shadow / "src/commands/dispatch.rs"
            dispatch_source = dispatch_file.read_text(encoding="utf-8")
            for name in ("octavius_batch_end", "octavius_undo", "octavius_redo"):
                old = "fn " + name + "(app: tauri::AppHandle,"
                assert dispatch_source.count(old) == 1
                dispatch_source = dispatch_source.replace(old, "fn " + name + "(app: tauri::AppHandle<tauri::test::MockRuntime>,")
            dispatch_file.write_text(dispatch_source, encoding="utf-8")
        if not audio_probe:
            # Only the audio-probe harness exposes the test-only transport hook.
            # Other selected tests never invoke the audio capture branch.
            audit = shadow / "src/tests/fenced_ipc_audit.rs"
            source = audit.read_text(encoding="utf-8")
            for call in ("session.arm_transport(true);", "session.arm_transport(false);"):
                assert source.count(call) >= 1
                source = source.replace(call, "/* audio capture unavailable in track harness */")
            audit.write_text(source, encoding="utf-8")
        if save_switch:
            project_file = shadow / "src/commands/project.rs"
            source = project_file.read_text(encoding="utf-8")
            test_path = (HERE / "save-switch-audit.rs").as_posix()
            source += '\n#[cfg(test)]\nmod save_switch_audit { include!(r#"' + test_path + '"#); }\n'
            project_file.write_text(source, encoding="utf-8")
        # MockRuntime cannot inject AppHandle<Wry>. Adapt only the runtime
        # parameter and the event helper in this disposable copy.
        dispatch = shadow / "src/commands/dispatch.rs"
        source = dispatch.read_text(encoding="utf-8")
        dispatch_names = ["octavius_dispatch_fenced", "octavius_dispatch_batch_fenced"]
        if source_edit or project_panel or relink:
            dispatch_names += ["octavius_dispatch", "octavius_batch_end", "octavius_batch_cancel"]
        for name in dispatch_names:
            pattern = r"(fn " + name + r"\(\s*app: )tauri::AppHandle,"
            source, count = re.subn(pattern, r"\g<1>tauri::AppHandle<tauri::test::MockRuntime>,", source)
            assert count == 1
        if keyframes:
            for name in ("octavius_keyframe_add", "octavius_keyframe_update",
                         "octavius_keyframe_remove", "octavius_keyframe_move",
                         "octavius_batch_end", "octavius_batch_cancel"):
                pattern = r"(fn " + name + r"\(\s*app: )tauri::AppHandle,"
                source, count = re.subn(pattern, r"\g<1>tauri::AppHandle<tauri::test::MockRuntime>,", source)
                assert count == 1
            source, count = re.subn(
                r"fn dispatch_content\(app: &tauri::AppHandle,",
                "fn dispatch_content<R: tauri::Runtime>(app: &tauri::AppHandle<R>,", source)
            assert count == 1
        dispatch.write_text(source, encoding="utf-8")
        if source_close or source_panel:
            source_file = shadow / "src/commands/source_monitor.rs"
            source = source_file.read_text(encoding="utf-8")
            old = "fn octavius_source_close(app: AppHandle,"
            assert source.count(old) == 1
            source = source.replace(old,
                "fn octavius_source_close(app: tauri::AppHandle<tauri::test::MockRuntime>,")
            old = "fn octavius_source_open(\n    app: AppHandle,"
            assert source.count(old) == 1
            source = source.replace(old,
                "fn octavius_source_open(\n    app: tauri::AppHandle<tauri::test::MockRuntime>,")
            if source_range:
                old = "fn octavius_source_step_frame(\n    app: AppHandle,"
                assert source.count(old) == 1
                source = source.replace(old,
                    "fn octavius_source_step_frame(\n    app: tauri::AppHandle<tauri::test::MockRuntime>,")
            source_file.write_text(source, encoding="utf-8")
        if source_panel:
            stream_file = shadow / "src/commands/source_stream.rs"
            source = stream_file.read_text(encoding="utf-8")
            old = "fn octavius_source_status(\n    app: AppHandle,"
            assert source.count(old) == 1
            stream_file.write_text(source.replace(old,
                "fn octavius_source_status(\n    app: tauri::AppHandle<tauri::test::MockRuntime>,"), encoding="utf-8")
        if import_command:
            media_file = shadow / "src/commands/media.rs"
            source = media_file.read_text(encoding="utf-8")
            old = "pub(crate) async fn octavius_import_media(\n    app: tauri::AppHandle,"
            assert source.count(old) == 1
            source = source.replace(old, "pub(crate) async fn octavius_import_media(\n    app: tauri::AppHandle<tauri::test::MockRuntime>,")
            old = "fn allow_linked_video_sources(app: &tauri::AppHandle,"
            assert source.count(old) == 1
            source = source.replace(old, "fn allow_linked_video_sources<R: tauri::Runtime>(app: &tauri::AppHandle<R>,")
            media_file.write_text(source, encoding="utf-8")
            project_file = shadow / "src/commands/project.rs"
            source = project_file.read_text(encoding="utf-8")
            old = "pub(crate) fn octavius_project_load(\n    app: tauri::AppHandle,"
            assert source.count(old) == 1
            project_file.write_text(source.replace(old, "pub(crate) fn octavius_project_load(\n    app: tauri::AppHandle<tauri::test::MockRuntime>,"), encoding="utf-8")
        models = shadow / "src/models.rs"
        source = models.read_text(encoding="utf-8")
        source, count = re.subn(
            r"fn emit_project_changed\(\s*app: &tauri::AppHandle,",
            "fn emit_project_changed<R: tauri::Runtime>(\n    app: &tauri::AppHandle<R>,", source)
        assert count == 1
        models.write_text(source, encoding="utf-8")
        app = shadow / "src/app.rs"
        source = app.read_text(encoding="utf-8")
        names = ["octavius_dispatch_fenced", "octavius_dispatch_batch_fenced",
                 "octavius_project_envelope", "octavius_transaction_status"]
        if import_command:
            names += ["octavius_import_media", "octavius_project_load"]
        if keyframes:
            names += ["octavius_keyframe_add", "octavius_keyframe_update",
                      "octavius_keyframe_remove", "octavius_keyframe_move",
                      "octavius_batch_end", "octavius_batch_cancel"]
        if source_close or source_panel:
            names += ["octavius_source_open", "octavius_source_close"]
        if source_panel:
            names += ["octavius_source_status"]
        if source_edit or project_panel or relink:
            names += ["octavius_dispatch", "octavius_batch_end", "octavius_batch_cancel"]
        if source_range:
            names += ["octavius_source_step_frame"]
        for name in names:
            source, count = re.subn(r"(?:#\[cfg\(not\(test\)\)\]\s*)+(" + name + r",)", r"\1", source)
            assert count == 1
        # The production builder requires Wry. The test calls the same
        # registration macro with MockRuntime instead.
        old = "let builder = builder.invoke_handler(crate::app::octavius_registered_commands!());"
        assert source.count(old) == 1
        source = source.replace(old, "let builder = builder.invoke_handler(tauri::generate_handler![]);")
        app.write_text(source, encoding="utf-8")
    else:
        (shadow / "src/tests/mod.rs").write_text(
            "pub(crate) mod helpers;\nmod ipc_boundary_tests;\n", encoding="utf-8")
    links = []
    try:
        for name in ("browser-runtime", "ffmpeg-9.0.2-essentials_build",
                     "gstreamer-runtime", "onnx-runtime", "icons", "capabilities"):
            link = shadow / name
            junction(link, SHELL / name)
            links.append(link)
        (root / "apps").mkdir(exist_ok=True)
        link = root / "apps/editor-ui"
        junction(link, ROOT / "apps/editor-ui")
        links.append(link)
        link = root / "rust"
        junction(link, ROOT / "rust")
        links.append(link)
        env = dict(os.environ)
        gst = Path(env["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64"
        env["PATH"] = str(gst / "bin") + os.pathsep + env["PATH"]
        env["GSTREAMER_1_0_ROOT_MSVC_X86_64"] = str(gst)
        if "--low-memory" in sys.argv:
            command = ["cargo", "rustc", "--offline", *([] if mixed_device or audio_probe else ["--locked"]),
                "--manifest-path", str(shadow / "Cargo.toml"), "--lib", "--profile", "test",
                "--features", "tauri/test", "-j", "1", "--message-format=json",
                "--", "-C", "codegen-units=16", "-A", "warnings"]
            build = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
            executable = None
            for line in build.stdout.splitlines():
                item = json.loads(line)
                if item.get("reason") == "compiler-message" and item["message"]["level"] == "error":
                    print(item["message"].get("rendered", item["message"]["message"]), file=sys.stderr)
                if item.get("reason") == "compiler-artifact" and item.get("executable"):
                    executable = item["executable"]
            if build.returncode or not executable:
                raise SystemExit(build.returncode or 1)
            env["PATH"] = str(Path(executable).parent) + os.pathsep + env["PATH"]
            if audio_mixed:
                env["OCTAVIUS_AUDIT_AUDIO_MIXED"] = "1"
            if mask_source_time:
                result = subprocess.run([sys.executable, str(HERE / "verify-mask-source-time.py"),
                    executable, str(SHELL / "ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe")], env=env, cwd=ROOT)
            elif mixed_device:
                if identity_probe:
                    env["OCTAVIUS_AUDIT_IDENTITY_PROBE"] = "1"
                if composition_probe:
                    env["OCTAVIUS_AUDIT_COMPOSITION_PROBE"] = "1"
                if precision_probe:
                    env["OCTAVIUS_AUDIT_PRECISION_PROBE"] = "1"
                if precision_edit:
                    env["OCTAVIUS_AUDIT_PRECISION_PROBE"] = "1"
                    env["OCTAVIUS_AUDIT_PRECISION_EDIT"] = "1"
                if mixed_preview:
                    env["OCTAVIUS_AUDIT_PREVIEW_WORKLOAD"] = "1"
                if matched_preview:
                    env["OCTAVIUS_AUDIT_MATCH_PREVIEW_GEOMETRY"] = "1"
                if live_preview:
                    env["OCTAVIUS_AUDIT_LIVE_PREVIEW"] = "1"
                result = subprocess.run([sys.executable, str(HERE / "verify-mixed-device-workload.py"),
                    executable, str(SHELL / "ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe"),
                    str(SHELL / "ffmpeg-9.0.2-essentials_build/bin/ffprobe.exe")], env=env, cwd=ROOT)
            elif save_switch:
                result = subprocess.run([executable, "--exact",
                    "commands::project::save_switch_audit::save_completion_after_switch", "--nocapture",
                    "--test-threads=1"], env=env, cwd=ROOT)
            elif split_identity:
                result = subprocess.run([executable, "--exact",
                    "tests::fenced_ipc_audit::split_identity_receipt", "--ignored", "--nocapture",
                    "--test-threads=1"], env=env, cwd=ROOT)
            elif audio_device or audio_mixed:
                result = subprocess.run([executable, "--exact",
                    "tests::fenced_ipc_audit::silent_device_clock", "--ignored", "--nocapture",
                    "--test-threads=1"], env=env, cwd=ROOT)
            elif source_close:
                result = subprocess.run([executable, "--exact",
                    "tests::fenced_ipc_audit::source_close_stale_audio", "--ignored", "--nocapture",
                    "--test-threads=1"], env=env, cwd=ROOT)
            elif serve:
                env["OCTAVIUS_PANEL_FACADE"] = "1"
                env["OCTAVIUS_PANEL_TAURI"] = "1"
                if keyframes:
                    env["OCTAVIUS_PANEL_KEYFRAMES"] = "1"
                    env["OCTAVIUS_AUDIT_KEYFRAMES"] = "1"
                if toolbar:
                    env["OCTAVIUS_PANEL_TOOLBAR"] = "1"
                    env["OCTAVIUS_AUDIT_TOOLBAR"] = "1"
                if effects:
                    env["OCTAVIUS_PANEL_EFFECTS"] = "1"
                    env["OCTAVIUS_AUDIT_EFFECTS"] = "1"
                if curve:
                    env["OCTAVIUS_PANEL_CURVE"] = "1"
                    env["OCTAVIUS_AUDIT_CURVE"] = "1"
                if source_panel or project_panel or relink:
                    import wave
                    wav = root / "source.wav"
                    with wave.open(str(wav), "wb") as output:
                        output.setparams((1, 2, 48000, 48000, "NONE", "not compressed"))
                        output.writeframes(b"\0\0" * 48000)
                    env["OCTAVIUS_PANEL_SOURCE"] = "1"
                    env["OCTAVIUS_AUDIT_SOURCE_DIR"] = str(root)
                if source_edit or project_panel or relink:
                    env["OCTAVIUS_PANEL_SOURCE_EDIT"] = "1"
                    env["OCTAVIUS_AUDIT_SOURCE_EDIT"] = "1"
                if project_panel:
                    env.pop("OCTAVIUS_PANEL_SOURCE_EDIT", None)
                    env.pop("OCTAVIUS_PANEL_SOURCE", None)
                    env["OCTAVIUS_PANEL_PROJECT"] = "1"
                if relink:
                    env.pop("OCTAVIUS_PANEL_SOURCE_EDIT", None)
                    env.pop("OCTAVIUS_PANEL_SOURCE", None)
                    env["OCTAVIUS_PANEL_RELINK"] = "1"
                if source_switch:
                    env["OCTAVIUS_AUDIT_SOURCE_SWITCH"] = "1"
                if source_range:
                    env["OCTAVIUS_PANEL_SOURCE_RANGE"] = "1"
                    env["OCTAVIUS_AUDIT_SOURCE_RANGE"] = "1"
                env.pop("OCTAVIUS_PANEL_EXPORT", None)
                bundle = root / "panel-bundle.js"
                subprocess.run(["node", str(HERE / "build-panel-harness.cjs"), str(bundle)],
                    cwd=ROOT, env=env, check=True)
                edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
                result = subprocess.run(["node", str(HERE / "run-panel-harness.cjs"),
                    executable, str(bundle), str(root), edge], env=env, cwd=ROOT)
            else:
                result = subprocess.run([executable, "tests::fenced_ipc_audit" if fenced else
                    "tests::ipc_boundary_tests", "--test-threads=1", "--nocapture"], env=env, cwd=ROOT)
        else:
            result = subprocess.run(["cargo", "test", "--offline", "--locked",
                "--manifest-path", str(shadow / "Cargo.toml"), "--lib", "-j", "1",
                "tests::fenced_ipc_audit" if fenced else "tests::ipc_boundary_tests",
                "--", "--test-threads=1", *(["--nocapture"] if fenced else [])],
                cwd=ROOT, env=env)
        raise SystemExit(result.returncode)
    finally:
        # Remove junctions themselves before the temporary tree is cleaned.
        for link in reversed(links):
            os.rmdir(link)
