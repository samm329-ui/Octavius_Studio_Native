"""Capture an isolated installed qualification build through WebView2 and WASAPI.

Requires soundcard, comtypes, numpy, websocket-client, psutil and Pillow.
The input project and its media are read only. Only the uniquely named
qualification installer is accepted. Audio samples are reduced to levels and
tone measurements in memory and are never written to disk.
"""
import argparse
import copy
import ctypes
from ctypes import wintypes
import hashlib
from http.server import HTTPServer, SimpleHTTPRequestHandler
from functools import partial
import json
import math
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import threading
import time
from urllib.parse import quote
from urllib.request import urlopen
import uuid
import wave

import numpy as np
import psutil
import soundcard as sc
import websocket
from PIL import ImageGrab


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def wait_until(fn, seconds=60):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        try:
            result = fn()
            if result:
                return result
        except (OSError, ValueError, KeyError, RuntimeError, websocket.WebSocketException):
            pass
        time.sleep(0.25)
    raise TimeoutError("qualification condition did not become ready")


class Cdp:
    def __init__(self, url):
        self.ws = websocket.create_connection(url, timeout=30, suppress_origin=True)
        self.seq = 0

    def call(self, method, **params):
        self.seq += 1
        seq = self.seq
        self.ws.send(json.dumps({"id": seq, "method": method, "params": params}))
        while True:
            response = json.loads(self.ws.recv())
            if response.get("id") == seq:
                if "error" in response:
                    raise RuntimeError(response["error"])
                return response.get("result", {})

    def evaluate(self, expression):
        result = self.call("Runtime.evaluate", expression=expression, awaitPromise=True,
                           returnByValue=True, userGesture=True)
        if "exceptionDetails" in result:
            raise RuntimeError(result["exceptionDetails"])
        return result["result"].get("value")

    def invoke(self, command, args=None):
        return self.evaluate("window.__TAURI_INTERNALS__.invoke(" + json.dumps(command) + "," +
                             json.dumps(args or {}) + ")")

    def key(self, key, code, vk, modifiers=0):
        self.call("Input.dispatchKeyEvent", type="rawKeyDown", key=key, code=code,
                  windowsVirtualKeyCode=vk, modifiers=modifiers)
        self.call("Input.dispatchKeyEvent", type="keyUp", key=key, code=code,
                  windowsVirtualKeyCode=vk, modifiers=modifiers)

    def close(self):
        self.ws.close()


class LocalServer(HTTPServer):
    address_family = socket.AF_INET6
    allow_reuse_address = True


class StaticHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


class Loopback:
    def __init__(self):
        self.ready = threading.Event()
        self.stop = threading.Event()
        self.rows = []
        self.error = None
        self.thread = threading.Thread(target=self.run, daemon=True)

    def run(self):
        try:
            speaker = sc.default_speaker()
            mic = sc.get_microphone(id=speaker.id, include_loopback=True)
            with mic.recorder(samplerate=48000) as recorder:
                self.ready.set()
                t = np.arange(1024) / 48000
                refs = [np.exp(-2j * np.pi * f * t) for f in (440, 880)]
                while not self.stop.is_set():
                    block = recorder.record(numframes=1024)
                    mono = block.mean(axis=1) if block.ndim > 1 else block
                    self.rows.append({"time": time.perf_counter(),
                        "rms": float(np.sqrt(np.mean(mono ** 2))),
                        "tone440": float(abs(np.dot(mono, refs[0])) * 2 / len(mono)),
                        "tone880": float(abs(np.dot(mono, refs[1])) * 2 / len(mono))})
        except Exception as exc:
            self.error = repr(exc)
            self.ready.set()

    def start(self):
        self.thread.start()
        if not self.ready.wait(20) or self.error:
            raise RuntimeError("WASAPI loopback unavailable: " + str(self.error))

    def finish(self):
        self.stop.set()
        self.thread.join(timeout=5)
        if self.error:
            raise RuntimeError(self.error)


def window_bounds(pid):
    """Find the visible top-level app window for OS-level screen capture."""
    user = ctypes.windll.user32
    user.SetProcessDPIAware()
    callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user.IsWindowVisible.argtypes = [wintypes.HWND]
    user.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user.EnumWindows.argtypes = [callback_type, wintypes.LPARAM]
    found = []
    @callback_type
    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user.IsWindowVisible(hwnd):
            rect = wintypes.RECT()
            if user.GetWindowRect(hwnd, ctypes.byref(rect)) and rect.right > rect.left and rect.bottom > rect.top:
                found.append((rect.left, rect.top, rect.right, rect.bottom))
        return True
    user.EnumWindows(visit, 0)
    return max(found, key=lambda r: (r[2]-r[0])*(r[3]-r[1])) if found else None


def resource_sample(pid):
    try:
        root = psutil.Process(pid)
        processes = [root] + root.children(recursive=True)
        cpu, rss = 0.0, 0
        for process in processes:
            try:
                t = process.cpu_times()
                cpu += t.user + t.system
                rss += process.memory_info().rss
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                pass
        return {"cpuSeconds": cpu, "workingSetBytes": rss, "processes": len(processes)}
    except psutil.Error:
        return None


def waveform_check(cdp):
    """Compare native channel tiles with independent PCM reads on their source grid."""
    project = cdp.invoke("octavius_project_envelope")["project"]
    clip = next(c for c in project["clips"].values() if c["type"] == "audio")
    details = clip["details"]
    results = []
    for start, buckets in ((0, 100), (5, 100), (5, 400)):
        tile = cdp.invoke("octavius_audio_waveform_peaks", {
            "nativePath": details["nativePath"], "assetId": clip["assetId"],
            "audioStream": details.get("audioStreamOrdinal"), "startSec": start,
            "durationSec": 2, "buckets": buckets})
        level = tile["channelLevel"]
        maximum_error = 0.0
        checked = 0
        with wave.open(details["nativePath"], "rb") as source:
            assert source.getsampwidth() == 2 and source.getframerate() == level["sampleRate"]
            source.setpos(level["sourceStartFrame"])
            for bucket in level["buckets"]:
                frames = bucket[0]["sampleFrames"]
                samples = np.frombuffer(source.readframes(frames), dtype="<i2").reshape(-1, source.getnchannels()) / 32767.0
                if not len(samples):
                    break
                for ch, stats in enumerate(bucket):
                    maximum_error = max(maximum_error, abs(float(samples[:, ch].min()) - stats["min"]),
                                        abs(float(samples[:, ch].max()) - stats["max"]))
                    checked += 1
        results.append({"startSec": start, "requestedBuckets": buckets, "cache": tile.get("cache"),
                        "channelBucketsChecked": checked, "maxExtremaError": maximum_error})
    return results


def fixture(path, mode, media_dir):
    p = json.loads(path.read_text(encoding="utf-8-sig"))
    clips = sorted(p["clips"].values(), key=lambda c: c["display"]["from"])
    audio = copy.deepcopy(next(c for c in clips if c["type"] == "audio"))
    video = copy.deepcopy(next(c for c in clips if c["type"] == "video"))
    p["id"] = "qualification-" + uuid.uuid4().hex
    p["name"] = "Isolated audio qualification"
    p["ui"]["playheadTime"] = 0
    p["ui"]["isPlaying"] = False
    p["ui"]["selection"] = []
    p["clips"] = {}
    for c in (audio, video):
        c["display"] = {"from": 0, "to": 1630714.0}
        c["trim"] = {"from": 0, "to": 1630714.0}
        c["insertionIn"] = 0
        c["insertionOut"] = 1630714.0
        p["clips"][c["id"]] = c
    audio["linkGroupId"] = video["linkGroupId"] = "qualification-linked"
    track = p["tracks"][audio["trackId"]]
    track["muted"] = mode == "muted"
    track["clipIds"] = [audio["id"]]
    p["tracks"][video["trackId"]]["clipIds"] = [video["id"]]
    ids = {audio["assetId"], video["assetId"]}
    p["mediaAssets"] = [a for a in p["mediaAssets"] if a["id"] in ids]
    p["uploads"] = [a for a in p["uploads"] if a["id"] in ids]
    if mode == "video-only":
        p["clips"].pop(audio["id"])
        track["clipIds"] = []
    if mode in ("single", "both", "both-video", "mute-first", "solo-first", "solo-second"):
        p["clips"].pop(video["id"])
        p["tracks"].pop(video["trackId"])
        next(iter(p["sequences"].values()))["trackIds"] = [track["id"]]
        next(iter(p["sequences"].values()))["duration"] = 10000
        p["mediaAssets"] = []
        p["uploads"] = []
        p["clips"] = {}
        tracks = []
        for index, frequency in enumerate((440, 880)):
            if mode == "single" and index == 1:
                break
            wav = media_dir / (str(frequency) + ".wav")
            t = np.arange(480000) / 48000
            samples = (0.1 * 32767 * np.sin(2 * np.pi * frequency * t)).astype("<i2")
            if not wav.exists():
                with wave.open(str(wav), "wb") as out:
                    out.setparams((2, 2, 48000, 0, "NONE", "not compressed"))
                    out.writeframes(np.repeat(samples, 2).tobytes())
            tid = "qual-track-" + str(index)
            aid = "qual-asset-" + str(index)
            cid = "qual-clip-" + str(index)
            url = "http://asset.localhost/" + quote(str(wav), safe="")
            tr = copy.deepcopy(track)
            tr.update(id=tid, clipIds=[cid], pairedTrackId=None, muted=(mode == "mute-first" and index == 0),
                      solo=(mode == "solo-first" and index == 0) or (mode == "solo-second" and index == 1))
            p["tracks"][tid] = tr
            c = copy.deepcopy(audio)
            c.update(id=cid, trackId=tid, assetId=aid, linkGroupId=None,
                     display={"from": 0, "to": 10000}, trim={"from": 0, "to": 10000},
                     insertionIn=0, insertionOut=10000)
            c["details"].update(nativePath=str(wav), src=url, volume=100, playbackRate=1)
            p["clips"][cid] = c
            a = copy.deepcopy(next(a for a in json.loads(path.read_text(encoding="utf-8-sig"))["mediaAssets"]
                                   if a["id"] == audio["assetId"]))
            a.update(id=aid, nativePath=str(wav), duration=10, sizeBytes=wav.stat().st_size,
                     contentHash=digest(wav), name=wav.name)
            p["mediaAssets"].append(a)
            tracks.append(tid)
        p["tracks"] = {k: p["tracks"][k] for k in tracks}
        next(iter(p["sequences"].values()))["trackIds"] = tracks
        if mode == "both-video":
            video_track = copy.deepcopy(json.loads(path.read_text(encoding="utf-8-sig"))["tracks"][video["trackId"]])
            video_track["clipIds"] = [video["id"]]
            video_track["pairedTrackId"] = None
            p["tracks"][video_track["id"]] = video_track
            p["clips"][video["id"]] = video
            original = json.loads(path.read_text(encoding="utf-8-sig"))
            p["mediaAssets"].append(next(a for a in original["mediaAssets"] if a["id"] == video["assetId"]))
            next(iter(p["sequences"].values()))["trackIds"].append(video_track["id"])
    return p


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("installer", type=Path)
    parser.add_argument("project", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--cases", default="video-only,project,muted,single,both,both-video,mute-first,solo-first,solo-second")
    parser.add_argument("--expected-exe", type=Path, help="compare installed executable with the build artifact")
    args = parser.parse_args()
    match = re.fullmatch(r"Octavius Qualification ([0-9a-f]{12})_.*-setup\.exe", args.installer.name)
    if os.name != "nt" or not match or args.report.exists():
        parser.error("requires a unique qualification installer and a new report path on Windows")
    nonce = match.group(1)
    report = {"installerSha256": digest(args.installer), "cases": {}, "status": "incomplete"}
    process = None
    server = None
    with tempfile.TemporaryDirectory(prefix="octavius-installed-qual-") as temp:
        root = Path(temp)
        dest = root / "app"
        media_dir = Path(os.environ["TEMP"]) / "native-export" / ("qual-" + uuid.uuid4().hex)
        media_dir.mkdir(parents=True)
        try:
            subprocess.run(f'"{args.installer.resolve()}" /S /D={dest}', check=True, timeout=300)
            exe = dest / ("octavius-qualification-" + nonce + ".exe")
            report["installedExeSha256"] = digest(exe)
            if args.expected_exe:
                assert digest(args.expected_exe) == report["installedExeSha256"], "installed executable hash differs"
                report["installedMatchesBuild"] = True
            frontend = dest / "qualification-frontend"
            if frontend.is_dir():
                assert (frontend / "index.html").is_file(), "installed frontend missing"
                server = LocalServer(("::1", 39871), partial(StaticHandler, directory=str(frontend)))
                threading.Thread(target=server.serve_forever, daemon=True).start()
                report["frontendIndexSha256"] = digest(frontend / "index.html")
                report["frontendMode"] = "installed resources served over loopback"
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
            env = os.environ.copy()
            env.update(WEBVIEW2_USER_DATA_FOLDER=str(root / "webview"),
                       WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}")
            if server:
                env["OCTAVIUS_DEV_URL"] = "http://localhost:39871"
            with (root / "app.log").open("wb") as log:
                process = subprocess.Popen([str(exe)], cwd=dest, env=env, stdout=log, stderr=subprocess.STDOUT)
            def target():
                with urlopen(f"http://127.0.0.1:{port}/json/list", timeout=2) as response:
                    pages = json.load(response)
                return next((p["webSocketDebuggerUrl"] for p in pages if p.get("type") == "page"
                             and ("tauri.localhost" in p.get("url", "") or
                                  "localhost:39871" in p.get("url", ""))), None)
            ws_url = wait_until(target, 120)
            cdp = Cdp(ws_url)
            wait_until(lambda: cdp.evaluate("!!window.__TAURI_INTERNALS__ && !!document.body?.textContent?.trim()"), 120)
            for mode in args.cases.split(","):
                project = fixture(args.project, mode, media_dir)
                encoded = json.dumps(json.dumps(project))
                cdp.evaluate("localStorage.setItem('acs_project_v1'," + encoded + "); true")
                cdp.call("Page.reload")
                cdp.close()
                time.sleep(2)
                cdp = Cdp(wait_until(target, 60))
                wait_until(lambda: cdp.evaluate("!!window.__TAURI_INTERNALS__"), 60)
                wait_until(lambda: (cdp.invoke("octavius_project_envelope") or {}).get("project", {}).get("id") == project["id"], 120)
                time.sleep(2)
                cdp.evaluate("""(async () => {
                  window.__qualProjectEvents = [];
                  const t = window.__TAURI_INTERNALS__;
                  const handler = t.transformCallback(e => window.__qualProjectEvents.push(e.payload));
                  await t.invoke('plugin:event|listen', {event:'octavius://project-changed', target:{kind:'Any'}, handler});
                  return true;
                })()""")
                fence = cdp.invoke("octavius_project_envelope")["fence"]
                cdp.evaluate("document.activeElement?.blur(); true")
                loop = Loopback()
                loop.start()
                cdp.invoke("octavius_preview_perf_reset")
                start = time.perf_counter()
                cdp.key(" ", "Space", 32)
                samples = []
                try:
                    count = 128 if mode == "project" else 20
                    for i in range(count):
                        samples.append({"elapsed": time.perf_counter() - start,
                            "transport": cdp.invoke("octavius_playback_get_transport"),
                            "audio": cdp.invoke("octavius_audio_session_stats"),
                            "resources": resource_sample(process.pid)})
                        if mode in ("video-only", "project", "muted", "both-video") and i in (0, count // 2, count - 1):
                            bounds = window_bounds(process.pid)
                            if bounds:
                                screenshot = args.report.with_name(args.report.stem + f"-{mode}-{i}.png")
                                ImageGrab.grab(bbox=bounds, all_screens=True).save(screenshot)
                        time.sleep(0.25)
                finally:
                    cdp.key(" ", "Space", 32)
                    loop.finish()
                audible = [r for r in loop.rows if r["time"] >= start and r["rms"] > 0.005]
                report["cases"][mode] = {"firstAudibleUpperBoundMs":
                    round((audible[0]["time"] - start) * 1000, 2) if audible else None,
                    "projectFence": fence, "loopbackBlocks": len(loop.rows), "audioSamples": samples,
                    "loopbackLevels": [{**r, "time": round(r["time"] - start, 4)} for r in loop.rows]}
                report["cases"][mode]["previewPerformance"] = cdp.invoke("octavius_preview_perf_snapshot")
                stable = [r for r in loop.rows if 0.5 <= r["time"] - start <= 3.0]
                report["cases"][mode]["stableToneMedian"] = {
                    key: float(np.median([r[key] for r in stable])) if stable else None
                    for key in ("rms", "tone440", "tone880")}
                if mode == "project":
                    cdp.invoke("octavius_playback_seek", {"timeMs": 5000, "origin": "qualification"})
                    before = cdp.invoke("octavius_project_envelope")
                    cdp.key("K", "KeyK", 75, modifiers=10)
                    time.sleep(2)
                    after = cdp.invoke("octavius_project_envelope")
                    report["cases"][mode]["cutClipCounts"] = [len(before["project"]["clips"]), len(after["project"]["clips"])]
                    report["cases"][mode]["cutFences"] = [before["fence"], after["fence"]]
                    report["cases"][mode]["projectChangeEvents"] = cdp.evaluate("window.__qualProjectEvents")
                    cdp.invoke("octavius_playback_seek", {"timeMs": 0, "origin": "qualification"})
                    after_loop = Loopback()
                    after_loop.start()
                    cut_start = time.perf_counter()
                    cdp.key(" ", "Space", 32)
                    time.sleep(5)
                    cdp.key(" ", "Space", 32)
                    after_loop.finish()
                    hits = [r for r in after_loop.rows if r["time"] >= cut_start and r["rms"] > 0.005]
                    report["cases"][mode]["afterCutFirstAudibleUpperBoundMs"] = round((hits[0]["time"] - cut_start) * 1000, 2) if hits else None
                    report["cases"][mode]["waveformsAfterCut"] = waveform_check(cdp)
                    saved = cdp.invoke("octavius_project_envelope")["project"]
                    cdp.evaluate("localStorage.setItem('acs_project_v1'," + json.dumps(json.dumps(saved)) + "); true")
                    cdp.call("Page.reload")
                    cdp.close()
                    time.sleep(2)
                    cdp = Cdp(wait_until(target, 60))
                    wait_until(lambda: (cdp.invoke("octavius_project_envelope") or {}).get("project", {}).get("id") == project["id"], 120)
                    report["cases"][mode]["waveformsAfterSessionReload"] = waveform_check(cdp)
            expected = {"single": (True, False), "both": (True, True), "both-video": (True, True),
                        "mute-first": (False, True), "solo-first": (True, False), "solo-second": (False, True)}
            checks = {}
            for mode, flags in expected.items():
                if mode not in report["cases"]:
                    continue
                levels = report["cases"][mode]["stableToneMedian"]
                checks[mode] = all(levels[key] is not None and
                    (levels[key] > 0.002 if present else levels[key] < 0.002)
                    for key, present in zip(("tone440", "tone880"), flags))
            report["toneChecksAtAbsoluteThreshold"] = checks
            cdp.close()
            report["status"] = "captured-review-required"
        except Exception as exc:
            report["error"] = repr(exc)
            if (root / "app.log").is_file():
                report["appLogTail"] = (root / "app.log").read_text(encoding="utf-8", errors="replace")[-4000:]
        finally:
            if process and process.poll() is None:
                process.terminate()
                process.wait(timeout=20)
            if server:
                server.shutdown()
                server.server_close()
            uninstallers = list(dest.glob("uninstall*.exe")) if dest.exists() else []
            if uninstallers:
                subprocess.run([str(uninstallers[0]), "/S"], timeout=120, check=False)
            # The directory is uniquely created above and contains generated test tones only.
            import shutil
            shutil.rmtree(media_dir, ignore_errors=True)
            args.report.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps({"status": report["status"], "error": report.get("error"), "report": str(args.report)}))
    if report["status"] == "incomplete":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
