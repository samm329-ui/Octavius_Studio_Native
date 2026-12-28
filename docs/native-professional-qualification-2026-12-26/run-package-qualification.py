"""Build an unsigned debug installer from a disposable source copy.

The output target must be new. Existing frontend output is used unchanged.
Windows, the pinned runtimes, Rust and the repository's Tauri CLI are required.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import uuid
from mask_bundle import mask_bundle_resources

ROOT = Path(__file__).resolve().parents[2]
SHELL = ROOT / "apps/desktop/src-tauri"


def junction(link, target):
    quote = lambda p: "'" + str(p).replace("'", "''") + "'"
    subprocess.run(["powershell", "-NoProfile", "-Command", "New-Item -ItemType Junction -Path " +
                    quote(link) + " -Target " + quote(target) + " | Out-Null"], check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("target", type=Path)
    parser.add_argument("--build-cache", type=Path, help="reuse an existing Cargo build cache")
    parser.add_argument("--frontend", type=Path, help="editor-ui directory containing the built out directory")
    parser.add_argument("--fast-compression", action="store_true", help="use NSIS zlib for a faster smoke build")
    parser.add_argument("--served-frontend", action="store_true",
                        help="bundle the built frontend as resources and serve it during debug qualification")
    parser.add_argument("--serial-shell-codegen", action="store_true",
                        help="serialize LLVM codegen for the isolated shell to reduce peak memory")
    parser.add_argument("--private-shell-exports", action="store_true",
                        help="limit public exports in the disposable shell copy to its binary entry point")
    parser.add_argument("--mask-bundle", type=Path, help="include the verified SAM 2.1 Tiny bundle")
    args = parser.parse_args()
    target = args.target.resolve()
    target.mkdir(parents=True, exist_ok=False)
    frontend = args.frontend.resolve() if args.frontend else ROOT / "apps/editor-ui"
    assert (frontend / "out/index.html").exists(), "frontend output missing"
    with tempfile.TemporaryDirectory(prefix="octavius-package-source-") as tmp:
        base = Path(tmp) / "apps/desktop"
        shell = base / "src-tauri"
        shell.mkdir(parents=True)
        shutil.copytree(SHELL / "src", shell / "src")
        if args.private_shell_exports:
            # The executable only imports run(). Avoid encoding the entire shell
            # API as public Rust metadata on memory-constrained build hosts.
            library = shell / "src/lib.rs"
            source = library.read_text(encoding="utf-8")
            source = re.sub(r"(?m)^pub mod ", "mod ", source)
            source = re.sub(r"(?m)^pub use (?!app::run;)", "use ", source)
            library.write_text(source, encoding="utf-8")
        for name in ("Cargo.toml", "Cargo.lock", "build.rs", "tauri.conf.json", "app.manifest", "onnx-runtime-manifest.json"):
            shutil.copy2(SHELL / name, shell / name)
        shutil.copy2(ROOT / "apps/desktop/package.json", base / "package.json")
        manifest = (shell / "Cargo.toml").read_text(encoding="utf-8")
        manifest = re.sub(r'path = "\.\./\.\./\.\./([^"]+)"',
                          lambda m: 'path = "' + (ROOT / m.group(1)).as_posix() + '"', manifest)
        # A unique identity keeps the smoke installer and executable separate
        # from any existing application or bundle artifacts.
        nonce = uuid.uuid4().hex[:12]
        name = f"octavius-qualification-{nonce}"
        manifest = manifest.replace('"octavius-tauri-shell"', f'"{name}"')
        manifest = manifest.replace("[package]\n", "[package]\nautobins = false\n", 1)
        (shell / "Cargo.toml").write_text(manifest, encoding="utf-8")
        lock = (shell / "Cargo.lock").read_text(encoding="utf-8")
        old = 'name = "octavius-tauri-shell"'
        assert lock.count(old) == 1
        (shell / "Cargo.lock").write_text(lock.replace(old, f'name = "{name}"'), encoding="utf-8")
        override = Path(tmp) / "override.json"
        config = {"build": {"beforeBuildCommand": None},
            "productName": f"Octavius Qualification {nonce}",
            "identifier": f"studio.octavius.qualification.{nonce}", "mainBinaryName": name}
        if args.fast_compression:
            config["bundle"] = {"windows": {"nsis": {"compression": "zlib"}}}
        if args.served_frontend:
            # Debug-only qualification fallback for hosts unable to compile
            # Tauri's embedded asset table. The installer still carries the
            # exact built frontend as resources for the local static server.
            config["build"]["devUrl"] = "http://localhost:39871"
            shutil.copytree(frontend / "out", shell / "qualification-frontend")
            config.setdefault("bundle", {}).setdefault("resources", {})[
                "qualification-frontend/"] = "qualification-frontend/"
        if args.mask_bundle:
            verified = mask_bundle_resources(args.mask_bundle)
            staged = shell / "models/sam2.1-tiny-video-onnx"
            staged.mkdir(parents=True)
            for destination in verified.values():
                filename = Path(destination).name
                shutil.copy2(args.mask_bundle / filename, staged / filename)
            config.setdefault("bundle", {})["resources"] = mask_bundle_resources(staged, shell)
        override.write_text(json.dumps(config), encoding="utf-8")
        links = []
        try:
            for resource_name in ("browser-runtime", "ffmpeg-9.0.2-essentials_build", "gstreamer-runtime", "onnx-runtime", "icons", "capabilities"):
                link = shell / resource_name
                junction(link, SHELL / resource_name)
                links.append(link)
            for link, dest in ((base.parent / "editor-ui", frontend),
                               (Path(tmp) / "rust", ROOT / "rust")):
                junction(link, dest)
                links.append(link)
            env = os.environ.copy()
            cache = args.build_cache.resolve() if args.build_cache else target
            if args.build_cache:
                assert cache.is_dir(), "build cache missing"
                assert not (cache / "debug" / f"{name}.exe").exists(), "binary already exists"
            env.update(CARGO_TARGET_DIR=str(cache), CARGO_BUILD_JOBS="1")
            rust_bin = Path.home() / ".rustup/toolchains/stable-x86_64-pc-windows-msvc/bin"
            if (rust_bin / "cargo.exe").is_file():
                env["PATH"] = str(rust_bin) + os.pathsep + env.get("PATH", "")
                env["CARGO"] = str(rust_bin / "cargo.exe")
            gst = Path(env["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64"
            if gst.is_dir():
                env["GSTREAMER_1_0_ROOT_MSVC_X86_64"] = str(gst)
                env["GSTREAMER_ROOT_X86_64"] = str(gst)
                env["PATH"] = str(gst / "bin") + os.pathsep + env["PATH"]
            cli = ROOT / "apps/desktop/node_modules/@tauri-apps/cli/tauri.js"
            if args.served_frontend:
                env["TAURI_CONFIG"] = json.dumps(config)
                if args.serial_shell_codegen:
                    wrapper_source = Path(tmp) / "serial-rustc.rs"
                    wrapper = Path(tmp) / "serial-rustc.exe"
                    wrapper_source.write_text(r'''
use std::{env, process::{Command, exit}};
fn main() {
    let mut args = env::args_os().skip(1);
    let compiler = args.next().expect("rustc path");
    let args: Vec<_> = args.collect();
    let shell = args.windows(2).any(|w| w[0] == "--crate-name" &&
        w[1] == "octavius_tauri_shell");
    let mut command = Command::new(compiler);
    command.args(&args);
    if shell { command.args(["-Zno-parallel-backend=yes", "-Zfewer-names=yes", "-Zthreads=1"]); }
    exit(command.status().expect("run rustc").code().unwrap_or(1));
}
''', encoding="utf-8")
                    subprocess.run(["rustc", str(wrapper_source), "-o", str(wrapper)], check=True, env=env)
                    env.update(RUSTC_WORKSPACE_WRAPPER=str(wrapper), RUSTC_BOOTSTRAP="1")
                result = subprocess.run([env.get("CARGO", "cargo"), "build", "--manifest-path",
                    str(shell / "Cargo.toml"), "--bin", name, "--locked", "--offline", "-j", "1"],
                    cwd=base, env=env)
                if result.returncode == 0:
                    result = subprocess.run(["node", str(cli), "bundle", "--debug", "--bundles", "nsis",
                        "--ci", "--no-sign", "--config", str(override)], cwd=base, env=env)
            else:
                result = subprocess.run(["node", str(cli), "build", "--debug", "--bundles", "nsis", "--ci",
                                         "--no-sign", "--config", str(override), "--", "--locked", "--offline"],
                                        cwd=base, env=env)
            if result.returncode == 0 and args.build_cache:
                installers = list((cache / "debug/bundle/nsis").glob(f"*{nonce}*"))
                assert installers, "installer was not generated"
                for installer in installers:
                    if installer.is_file():
                        shutil.copy2(installer, target / installer.name)
                shutil.copy2(cache / "debug" / f"{name}.exe", target / f"{name}.exe")
            raise SystemExit(result.returncode)
        finally:
            for link in reversed(links):
                os.rmdir(link)


if __name__ == "__main__":
    main()
