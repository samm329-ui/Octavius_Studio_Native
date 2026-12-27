"""Smoke-test only an isolated qualification NSIS installer on Windows.

Requires websocket-client and an installed WebView2 runtime. The installer must
have been produced by run-package-qualification.py. No existing app is stopped.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import time
from urllib.request import urlopen

import websocket
from mask_bundle import mask_bundle_resources


def get_json(url):
    with urlopen(url, timeout=2) as response:
        return json.load(response)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("installer", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--require-mask", action="store_true", help="verify the installed neural bundle")
    args = parser.parse_args()
    installer = args.installer.resolve(strict=True)
    match = re.fullmatch(r"Octavius Qualification ([0-9a-f]{12})_.*-setup\.exe", installer.name)
    if os.name != "nt" or not match:
        parser.error("requires a uniquely named Octavius Qualification NSIS installer on Windows")
    if args.report.exists():
        parser.error("report must be a new file")
    nonce = match.group(1)
    report = {"qualificationId": nonce, "status": "failed", "installed": False, "ipc": False}
    hidden = subprocess.STARTUPINFO()
    hidden.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    hidden.wShowWindow = 0
    with tempfile.TemporaryDirectory(prefix="octavius-installed-qualification-") as temp:
        root = Path(temp)
        dest = root / "app"
        process = None
        installed = False
        try:
            # NSIS requires /D to be the final, unquoted argument.
            subprocess.run(f'"{installer}" /S /D={dest}', check=True, timeout=240,
                           startupinfo=hidden)
            installed = True
            report["installed"] = True
            exe = dest / f"octavius-qualification-{nonce}.exe"
            assert exe.is_file(), "installed executable missing"
            if not (dest / "gstreamer-1.0-0.dll").is_file():
                report["installedLayout"] = {
                    "rootFiles": sorted(p.name for p in dest.iterdir() if p.is_file())[:200],
                    "gstreamerDllLocations": [str(p.relative_to(dest)) for p in dest.rglob("gstreamer-1.0-0.dll")],
                    "onnxDllLocations": [str(p.relative_to(dest)) for p in dest.rglob("onnxruntime.dll")],
                }
                raise RuntimeError("startup DLL missing")
            assert (dest / "onnx-runtime/onnxruntime.dll").is_file() and (dest / "onnx-runtime/DirectML.dll").is_file(), "inference runtime missing"
            manifest = json.loads((Path(__file__).resolve().parents[2] /
                "apps/desktop/src-tauri/onnx-runtime-manifest.json").read_text(encoding="utf-8"))
            for archive in manifest["archives"]:
                for item in archive["files"]:
                    rel = Path(item["target"])
                    installed_file = dest / "onnx-runtime" / rel
                    with installed_file.open("rb") as stream:
                        assert hashlib.file_digest(stream, "sha256").hexdigest() == item["sha256"], f"Runtime mismatch: {rel}"
            report["inferenceRuntimeVerified"] = True
            assert (dest / "gstreamer-runtime/libexec/gstreamer-1.0/gst-plugin-scanner.exe").is_file()
            if args.require_mask:
                mask_bundle_resources(dest / "models/masks/sam2.1-tiny-video-onnx", dest)
                report["maskBundleVerified"] = True
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
            env = {k: v for k, v in os.environ.items()
                   if not k.upper().startswith(("GST_", "GSTREAMER_", "OCTAVIUS_", "ORT_", "WEBVIEW2_"))}
            env["PATH"] = os.pathsep.join(p for p in env.get("PATH", "").split(os.pathsep)
                                           if "gstreamer" not in p.lower())
            env["WEBVIEW2_USER_DATA_FOLDER"] = str(root / "webview")
            env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={port}"
            with (root / "application.log").open("wb") as log:
                process = subprocess.Popen([str(exe)], cwd=dest, env=env, stdout=log,
                                           stderr=subprocess.STDOUT, startupinfo=hidden)
                deadline = time.monotonic() + 180
                target = None
                while time.monotonic() < deadline and process.poll() is None:
                    try:
                        targets = get_json(f"http://127.0.0.1:{port}/json/list")
                        target = next((t for t in targets if t.get("type") == "page"
                                       and "tauri.localhost" in t.get("url", "")
                                       and t.get("webSocketDebuggerUrl")), None)
                        if target:
                            break
                    except (OSError, ValueError):
                        pass
                    time.sleep(1)
                assert target, f"WebView target unavailable, app exit {process.poll()}"
                ws = websocket.create_connection(target["webSocketDebuggerUrl"], timeout=180,
                                                 suppress_origin=True)
                try:
                    expression = """(async () => {
                      for (let i = 0; i < 300 && (!window.__TAURI_INTERNALS__ ||
                           document.readyState !== 'complete' || !document.body?.textContent?.trim()); i++)
                        await new Promise(r => setTimeout(r, 100));
                      const e = await window.__TAURI_INTERNALS__.invoke('octavius_project_envelope');
                      let modelLoaded = false;
                      if (REQUIRE_MASK) {
                        try {
                          await window.__TAURI_INTERNALS__.invoke('octavius_mask_segment_frame',
                            {clipId: null, maskId: null, timeMs: null, prompts: []});
                        } catch (err) {
                          modelLoaded = String(err).includes('A clip is required for segmentation');
                        }
                      }
                      return {ready: document.readyState, hasContent: !!document.body?.textContent?.trim(), epoch: e.fence.epoch,
                              revision: e.fence.revision, hasProject: !!e.project, modelLoaded};
                    })()"""
                    expression = expression.replace("REQUIRE_MASK", "true" if args.require_mask else "false")
                    for attempt in range(1, 11):
                        ws.send(json.dumps({"id": attempt, "method": "Runtime.evaluate", "params": {
                            "expression": expression, "awaitPromise": True, "returnByValue": True}}))
                        while True:
                            result = json.loads(ws.recv())
                            if result.get("id") == attempt:
                                break
                        if "context was destroyed" not in str(result).lower():
                            break
                        time.sleep(2)
                    if "error" in result or "exceptionDetails" in result.get("result", {}):
                        raise RuntimeError(f"WebView evaluation failed: {result}")
                    value = result["result"]["result"].get("value", {})
                    assert value.get("hasProject") and value.get("epoch") and value.get("hasContent"), f"native IPC or UI failed: {value}"
                    if args.require_mask:
                        assert value.get("modelLoaded"), "packaged neural model did not load through native IPC"
                        command = (f"(Get-Process -Id {process.pid}).Modules | "
                                   "Where-Object { $_.ModuleName -in @('onnxruntime.dll','DirectML.dll') } | "
                                   "ForEach-Object { $_.FileName }")
                        modules = subprocess.check_output(["powershell", "-NoProfile", "-Command", command],
                                                          text=True, startupinfo=hidden).splitlines()
                        loaded = {os.path.normcase(str(Path(p.strip()).resolve())) for p in modules if p.strip()}
                        expected = {os.path.normcase(str((dest / "onnx-runtime" / dll).resolve()))
                                    for dll in ("onnxruntime.dll", "DirectML.dll")}
                        assert expected <= loaded, "native process did not load both packaged inference DLLs"
                        report["nativeModelLoaded"] = True
                        report["packagedInferenceModulesLoaded"] = True
                    report.update(ipc=True, webviewReady=value["ready"], revision=value["revision"])
                    report["status"] = "passed"
                finally:
                    ws.close()
        except Exception as exc:
            report["error"] = str(exc)
            log_path = root / "application.log"
            if log_path.is_file():
                report["applicationLogTail"] = log_path.read_text(encoding="utf-8", errors="replace")[-4000:]
        finally:
            if process is not None and process.poll() is None:
                subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, startupinfo=hidden)
                process.wait(timeout=30)
            if installed:
                uninstallers = list(dest.glob("*ninstall*.exe"))
                if len(uninstallers) == 1:
                    try:
                        # Run in place so the parent waits for uninstall completion.
                        subprocess.run(f'"{uninstallers[0]}" /S _?={dest}', check=True, timeout=120,
                                       startupinfo=hidden)
                        report["uninstalled"] = True
                    except Exception as exc:
                        report.update(status="failed", uninstallError=str(exc))
                else:
                    report.update(status="failed", uninstallError="uninstaller not found uniquely")
    args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report))
    raise SystemExit(0 if report["status"] == "passed" else 1)


if __name__ == "__main__":
    main()
