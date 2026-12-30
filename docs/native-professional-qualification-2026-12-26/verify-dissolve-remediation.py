"""Verify paired dissolves against independently decoded export frames."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
DOCS = Path(__file__).resolve().parent
EXAMPLE = ROOT / "rust/export/crates/runtime/examples/octavius_remediation_dissolve_probe.rs"


def main():
    options = sys.argv[1:]
    if options not in ([], ["--rgb8"], ["--rgb16"]):
        raise ValueError("Use --rgb8 or --rgb16, or no option")
    created = False
    try:
        with EXAMPLE.open("x", encoding="utf-8") as stream:
            created = True
            probe = (DOCS / "verify-dissolve-export.rs").read_text(encoding="utf-8")
            if options == ["--rgb16"]:
                marker = '        assert!(providers.failed.is_empty(), "provider errors: {:?}", providers.failed);'
                check = '''
        for (name, expected) in [("a.mkv", [60001u16, 11003, 2005]), ("b.mkv", [4003u16, 14005, 58007])] {
            let provider = providers.providers.iter().find(|(key, _)| key.ends_with(name)).unwrap().1;
            let frame = provider.get_canonical_frame(0.0).unwrap();
            assert!(format!("{:?}", frame.descriptor.format).contains("Rgba16"));
            let actual: Vec<u16> = frame.data[..6].chunks_exact(2)
                .map(|v| u16::from_le_bytes([v[0], v[1]])).collect();
            println!("canonical_rgb16 {name} {actual:?}");
            for i in 0..3 { assert!((actual[i] as i32 - expected[i] as i32).abs() <= 3); }
        }
'''
                if marker not in probe:
                    raise RuntimeError("Probe provider boundary changed")
                probe = probe.replace(marker, marker + check, 1)
            stream.write(probe)
        build = subprocess.run([
            "cargo", "build", "--manifest-path", "rust/export/Cargo.toml",
            "-p", "ner-runtime", "--example", EXAMPLE.stem, "--locked", "--offline",
            "--message-format=json",
        ], cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True, timeout=360)
        executable = None
        for line in build.stdout.splitlines():
            try:
                item = json.loads(line)
            except ValueError:
                continue
            if (item.get("reason") == "compiler-artifact"
                    and item.get("target", {}).get("name") == EXAMPLE.stem
                    and item.get("executable")):
                executable = item["executable"]
        if not executable:
            raise RuntimeError("Probe executable was not found")
        verifier = (DOCS / "verify-dissolve-export.py").read_text(encoding="utf-8")
        old = "assert min(correct_error, layered_error) <= 8, 'export matches neither reference within codec tolerance'"
        if old not in verifier:
            raise RuntimeError("Historical verifier changed")
        verifier = verifier.replace(old, "assert correct_error <= 8, 'export differs from linear-light reference'")
        if options:
            # The historical RGB case expected rejection. Exercise delivery
            # instead, using the same matched-frame reference.
            start = verifier.index("    if rgb_source:\n        result =")
            end = verifier.index("\n    print(run([native, str(root)])", start)
            verifier = verifier[:start] + verifier[end:]
            if options == ["--rgb16"]:
                verifier = verifier.replace("'bgr0'", "'gbrp16le'")
                verifier = verifier.replace("import json", "import json\nimport struct", 1)
                verifier = verifier.replace("bytes(rgb) * (64 * 36 * 24 * 5)",
                    "struct.pack('<HHH', *((60001, 11003, 2005) if name == 'a' else (4003, 14005, 58007))) * (64 * 36 * 24 * 5)", 1)
                verifier = verifier.replace("'-pixel_format', 'rgb24'", "'-pixel_format', 'rgb48le'", 1)
        invocation = "\n    print(run([native, str(root)]).decode(errors='replace'), flush=True)"
        checked = """    output = run([native, str(root)]).decode(errors='replace')
    print(output, flush=True)
    assert 'backend.gpu_frames=1' in output, 'export did not use the GPU'
"""
        if invocation not in verifier:
            raise RuntimeError("Historical export invocation changed")
        verifier = verifier.replace(invocation, "\n" + checked.rstrip(), 1)
        graph_check = next(line for line in verifier.splitlines()
                           if "graph = json.loads" in line)
        verifier = verifier.replace(graph_check, graph_check + "\n        assert sum('Transition' in node for node in graph['nodes']) == 1", 1)
        ffmpeg = ROOT / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe"
        gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
        env = dict(os.environ, PATH=os.pathsep.join([str(gst), str(ffmpeg.parent), os.environ["PATH"]]),
                   OCTAVIUS_EXPORT_PROFILE="1", OCTAVIUS_DISSOLVE_SINGLE="1")
        with tempfile.TemporaryDirectory(prefix="octavius-dissolve-check-") as temp:
            script = Path(temp) / "verify.py"
            script.write_text(verifier, encoding="utf-8")
            for quality in (False, True):
                if quality:
                    env["OCTAVIUS_DISSOLVE_QUALITY"] = "1"
                else:
                    env.pop("OCTAVIUS_DISSOLVE_QUALITY", None)
                print("quality_profile", quality, flush=True)
                flags = ["--rgb"] if options else []
                subprocess.run(["python", str(script), executable, str(ffmpeg), "--single", *flags],
                               cwd=ROOT, env=env, check=True, timeout=210)
    finally:
        if created:
            EXAMPLE.unlink()


if __name__ == "__main__":
    main()
