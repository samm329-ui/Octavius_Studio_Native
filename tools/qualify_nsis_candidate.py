"""Exercise a local NSIS candidate in a unique temporary installation.

Requires Windows. Refuses to run if an Octavius uninstall entry already exists.
The installer may create Start menu entries and an uninstall registration.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def existing_installations():
    import winreg
    key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
    found = []
    for hive in (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE):
        for view in (winreg.KEY_WOW64_32KEY, winreg.KEY_WOW64_64KEY):
            try:
                with winreg.OpenKey(hive, key, 0, winreg.KEY_READ | view) as root:
                    for i in range(winreg.QueryInfoKey(root)[0]):
                        try:
                            with winreg.OpenKey(root, winreg.EnumKey(root, i)) as item:
                                name = winreg.QueryValueEx(item, "DisplayName")[0]
                                if "octavius" in str(name).lower():
                                    found.append(str(name))
                        except OSError:
                            pass
            except OSError:
                pass
    return found


def main():
    p = argparse.ArgumentParser()
    for key in ("installer", "project", "output", "decoder-test"):
        p.add_argument("--" + key, required=True, type=Path)
    p.add_argument("--ffmpeg", type=Path, help="Fixture encoder; defaults to the bundled copy")
    p.add_argument("--clean-machine", action="store_true", help="Require no detected development media tools")
    p.add_argument("--expected-plugins", type=int)
    p.add_argument("--bundled-worker", action="store_true",
                   help="Verify and exercise the installed experimental audio worker")
    a = p.parse_args()
    if os.name != "nt" or existing_installations():
        p.error("requires Windows with no existing Octavius installation")
    a.output.mkdir(parents=True, exist_ok=True)
    sdk_roots = [Path(base) / suffix for base in filter(None, (
        os.environ.get("ProgramFiles"), os.environ.get("LOCALAPPDATA"),
        str(Path.home() / "AppData/Local")))
        for suffix in ("gstreamer", "Programs/gstreamer")]
    sdk_roots.extend(Path(value) for key, value in os.environ.items()
                     if key.upper().startswith("GSTREAMER_ROOT") and value)
    detected = {"sdk_directories": sorted({str(p) for p in sdk_roots if p.exists()}),
                "ffmpeg_on_path": shutil.which("ffmpeg"),
                "gst_inspect_on_path": shutil.which("gst-inspect-1.0"),
                "media_environment_keys": [k for k in os.environ
                    if k.upper().startswith(("GST_", "GSTREAMER_"))]}
    (a.output / "machine-preflight.json").write_text(json.dumps(detected, indent=2), encoding="utf-8")
    if a.clean_machine and any(detected.values()):
        p.error("development media tools or overrides detected; use a clean Windows machine")
    root = Path(tempfile.mkdtemp(prefix="octavius-nsis-")).resolve()
    install = root / "app"
    env = os.environ.copy()
    for key in list(env):
        if key.upper().startswith(("GST_", "GSTREAMER_", "OCTAVIUS_GSTREAMER_")):
            env.pop(key)
    env["PATH"] = os.pathsep.join(x for x in env.get("PATH", "").split(os.pathsep)
                                  if "gstreamer" not in x.lower())
    installed = False
    try:
        subprocess.run([str(a.installer.resolve()), "/S", f"/D={install}"],
                       env=env, check=True, timeout=300)
        installed = True
        exe = install / "octavius-tauri-shell.exe"
        runtime = install / "gstreamer-runtime"
        required = [exe, install / "gstreamer-1.0-0.dll",
                    runtime / "lib/gstreamer-1.0/gstcoreelements.dll",
                    runtime / "libexec/gstreamer-1.0/gst-plugin-scanner.exe"]
        worker = install / "octavius-gst-audio-worker.exe"
        if a.bundled_worker:
            required.append(worker)
        missing = [str(x) for x in required if not x.is_file()]
        (a.output / "installed-layout.json").write_text(json.dumps({
            "missing": missing,
            "executable_sha256": hashlib.sha256(exe.read_bytes()).hexdigest() if exe.exists() else None,
            "runtime_plugins": len(list((runtime / "lib/gstreamer-1.0").glob("*.dll"))),
        }, indent=2), encoding="utf-8")
        if missing:
            raise RuntimeError(f"missing installed files: {missing}")
        plugin_count = len(list((runtime / "lib/gstreamer-1.0").glob("*.dll")))
        if a.expected_plugins is not None and plugin_count != a.expected_plugins:
            raise RuntimeError(f"expected {a.expected_plugins} installed plugins, found {plugin_count}")
        ffmpeg = a.ffmpeg or next(install.glob("ffmpeg*/bin/ffmpeg.exe"), None)
        if not ffmpeg or not ffmpeg.is_file():
            raise RuntimeError("fixture FFmpeg executable missing")
        test_env = env | {
            "PATH": str(install) + os.pathsep + env["PATH"],
            "GST_PLUGIN_PATH_1_0": str(runtime / "lib/gstreamer-1.0"),
            "GST_PLUGIN_SYSTEM_PATH_1_0": "",
            "GST_PLUGIN_SCANNER_1_0": str(runtime / "libexec/gstreamer-1.0/gst-plugin-scanner.exe"),
            "GST_REGISTRY": str(root / "test-registry.bin"),
            "OCTAVIUS_TEST_FFMPEG": str(ffmpeg.resolve()),
        }
        test_codes = []
        with (a.output / "installed-decoder-tests.log").open("wb") as log:
            for extra in ([], ["--ignored"]):
                result = subprocess.run([str(a.decoder_test.resolve()), "gstreamer_audio::tests",
                                "--test-threads=1", *extra], env=test_env, stdout=log,
                               stderr=subprocess.STDOUT, timeout=180)
                test_codes.append(result.returncode)
        (a.output / "installed-decoder-exits.json").write_text(json.dumps(test_codes), encoding="utf-8")
        desktop_command = ["python", "tools/run_desktop_audio_qualification.py",
                        "--exe", str(exe), "--runtime", str(runtime),
                        "--project", str(a.project.resolve()), "--output", str(a.output / "desktop"),
                        "--seconds", "30", "--trials", "1", "--verify-loopback",
                        "--packaged-runtime"]
        if a.bundled_worker:
            desktop_command += ["--bundled-worker", "--worker-metrics"]
        subprocess.run(desktop_command, env=env, check=True, timeout=360)
        if any(test_codes):
            raise RuntimeError(f"installed decoder tests failed: {test_codes}")
    finally:
        uninstaller = install / "uninstall.exe"
        if installed and uninstaller.is_file():
            subprocess.run([str(uninstaller), "/S", f"_?={install}"], env=env,
                           check=True, timeout=180)
        if root.parent == Path(tempfile.gettempdir()).resolve() and root.name.startswith("octavius-nsis-"):
            shutil.rmtree(root)


if __name__ == "__main__":
    main()
