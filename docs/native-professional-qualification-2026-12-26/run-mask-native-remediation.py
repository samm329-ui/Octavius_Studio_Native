"""Run the mask regression against a disposable copy of the registered Tauri IPC."""
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
root = here.parent.parent
original_copy = shutil.copy2
original_run = subprocess.run

def copy_with_mask_test(src, dst, *args, **kwargs):
    result = original_copy(src, dst, *args, **kwargs)
    if Path(src).name == "fenced-ipc-audit.rs":
        source = Path(dst).read_text(encoding="utf-8")
        imports = source[:source.index("#[test]")]
        invoke = source[source.index("fn invoke("):source.index("// Compare the exact time")]
        harness = source[source.index("fn harness()"):source.index("#[test]", source.index("fn harness()"))]
        test = (here / "verify-mask-remediation.rs").read_text(encoding="utf-8")
        Path(dst).write_text(imports + invoke + harness + test, encoding="utf-8")
    return result

def run_mask_test(args, *rest, **kwargs):
    if isinstance(args, list) and len(args) > 1 and args[1] == "tests::fenced_ipc_audit":
        args = [args[0], "--exact", "tests::fenced_ipc_audit::mask_remediation_source_time",
                "--ignored", "--nocapture", "--test-threads=1"]
    return original_run(args, *rest, **kwargs)

with tempfile.TemporaryDirectory(prefix="octavius-mask-remediation-") as directory:
    path = Path(directory) / "source.mkv"
    ffmpeg = root / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe"
    original_run([str(ffmpeg), "-v", "error", "-f", "lavfi", "-i",
                  "testsrc2=size=160x96:rate=25", "-t", "4", "-c:v", "ffv1", str(path)], check=True)
    os.environ["OCTAVIUS_AUDIT_MASK_SOURCE"] = str(path)
    shutil.copy2 = copy_with_mask_test
    subprocess.run = run_mask_test
    runner = here / "run-isolated-tauri-ipc.py"
    sys.argv = [str(runner), "--fenced", "--low-memory"]
    runpy.run_path(str(runner), run_name="__main__")
