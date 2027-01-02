"""Append individual observed Rust failures to the consolidated ledger."""
import csv
import json
from pathlib import Path
import re

here = Path(__file__).resolve().parent

def read(path):
    data = path.read_bytes()
    return data.decode("utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig", errors="replace")

def main():
    results = json.loads(read(here / "test-results.json"))
    anchors = {}
    with (here / "source-declarations.csv").open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            anchors.setdefault(row["name"], []).append(f'{row["path"]}:{row["line"]}')
    passes = {}
    for path in here.glob("focused-*.log"):
        for name in re.findall(r"(?m)^test (.+?) \.\.\. ok\s*$", read(path)):
            passes.setdefault(name, []).append(path.name)
    changed = {
        "test_evaluation_transition_applies_easing", "blends::parity_two_clip_composite",
        "between_invariant_every_catalog_kind_resolves_to_canonical_pipeline", "transition_parity_all_18",
        "test_audio_mixer_fades_affect_samples", "test_saturation_honors_keyframed_output_gain",
        "transition_chain::tests::evaluation_order_effects_then_transition_per_runtime_authority",
        "integrations::sha256::tests::sha256_empty", "integrations::sha256::tests::sha256_a",
        "integrations::sha256::tests::sha256_abc", "integrations::sha256::tests::sha256_abcdef0123456789",
    }
    old_image = "image_provider_qualifies_only_eight_bit_stills_for_fp16"
    vcs = ("fresh_process_reopen", "lifecycle_branch_merge_restore_reopen",
           "preserves_persisted_state", "deletion_under_clip_reference")
    with (here / "qualification-ledger.csv").open("a", encoding="utf-8", newline="") as f:
        writer = csv.writer(f)
        for log in ("export-all-serial.log", "engine-all-serial.log", "desktop-all-serial.log"):
            for name in results.get(log, {}).get("failed_test_names", []):
                candidates = [name]
                if name == old_image:
                    candidates.append("image_provider_qualifies_integer_stills_for_fp16")
                corrected = name in changed or name == old_image or (
                    log == "engine-all-serial.log" and any(term in name for term in vcs))
                evidence = sorted({p for candidate in candidates for p in passes.get(candidate, [])})
                fixed = corrected and bool(evidence)
                source = anchors.get(name.split("::")[-1], [])
                writer.writerow((
                    name, "FIXED AND REVERIFIED" if fixed else "FAILED",
                    " | ".join(source[:6]), "", "Original serial test execution",
                    log + ("; " + "; ".join(evidence) if fixed else ""),
                    "" if fixed else "Original failing case remains unqualified or lacks a successful focused recheck",
                    "See original panic and focused logs. Passing a test does not qualify the full subsystem."
                ))
if __name__ == "__main__":
    main()
