"""Verify the pinned Chromium runtime and a fresh headless CDP launch."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import urllib.request

import psutil


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("runtime", type=Path)
    args = parser.parse_args()
    manifest = json.loads((args.runtime / "manifest.json").read_text(encoding="utf-8"))
    for name in manifest["requiredFiles"]:
        assert (args.runtime / name).exists(), name
    exe = args.runtime / manifest["browser"]["executable"]
    with exe.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    assert digest.lower() == manifest["browser"]["sha256"].lower()
    with tempfile.TemporaryDirectory(prefix="octavius-browser-audit-") as profile:
        child = subprocess.Popen([str(exe.resolve()), "--headless=new", "--no-first-run",
            "--disable-background-networking", "--disable-sync", "--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=0", f"--user-data-dir={profile}", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
        process = psutil.Process(child.pid)
        try:
            port_file = Path(profile) / "DevToolsActivePort"
            deadline = time.monotonic() + 30
            while not port_file.is_file() and child.poll() is None and time.monotonic() < deadline:
                time.sleep(0.1)
            assert port_file.is_file(), f"CDP did not start, exit={child.poll()}"
            port = int(port_file.read_text().splitlines()[0])
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/version", timeout=5) as response:
                version = json.load(response)
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=5) as response:
                targets = json.load(response)
            assert manifest["browser"]["version"] in version["Browser"], version
            assert any(t.get("type") == "page" for t in targets), targets
            print(json.dumps({"sha256": digest, "browser": version["Browser"],
                              "page_targets": len(targets), "cdp_ready": True}, indent=2))
        finally:
            try:
                descendants = process.children(recursive=True)
            except psutil.NoSuchProcess:
                descendants = []
            for p in reversed(descendants + [process]):
                try:
                    p.terminate()
                except psutil.NoSuchProcess:
                    pass
            _, alive = psutil.wait_procs(descendants + [process], timeout=5)
            for p in alive:
                try:
                    p.kill()
                except psutil.NoSuchProcess:
                    pass


if __name__ == "__main__":
    main()
