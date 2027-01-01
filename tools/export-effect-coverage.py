"""Export native video and audio effect definitions and declared routing.

Build editor_bridge_probe first, then pass its executable path as the argument.
The output describes declarations. It does not certify rendering or presets.
"""
import csv
import json
import re
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[1]
probe = subprocess.run(
    [sys.argv[1]], input='{"command":"effect_catalog"}\n',
    capture_output=True, text=True, check=True,
)
catalog = json.loads(probe.stdout)["ok"]
domain_source = (root / "rust/export/crates/evaluation/src/effect_domain.rs").read_text(encoding="utf-8")
bridge_source = (root / "rust/export/crates/evaluation/src/effect_eval/bridges.rs").read_text(encoding="utf-8")
renderer_source = (root / "rust/export/crates/renderer/src/types.rs").read_text(encoding="utf-8")

def string_list(source, name):
    match = re.search(r"\b" + name + r"\s*:[^=]+=\s*&?\s*\[(.*?)\];", source, re.S)
    if not match:
        raise ValueError(f"Missing native list {name}")
    return set(re.findall(r'"([^"]+)"', match.group(1)))

domains = [
    ("AudioDsp", "AUDIO_DSP_KINDS"),
    ("ClipTime", "CLIP_TIME_KINDS"),
    ("AnalysisOnly", "ANALYSIS_ONLY_KINDS"),
    ("VideoPixel", "VIDEO_PIXEL_KINDS"),
]
domains = [(label, string_list(domain_source, name)) for label, name in domains]
aliases = dict(re.findall(r'"([^"]+)"\s*=>\s*"([^"]+)"', bridge_source.split("pub fn prepare_effect_params", 1)[0]))
renderer_kinds = string_list(renderer_source, "CPU_EFFECT_KINDS")
output = root / "docs/qualification/THREE_PANEL_VIDEO_EFFECT_COVERAGE.csv"
fields = [
    "effect_id", "kind", "canonical_kind", "parameter", "type", "default",
    "min", "max", "unit", "animatable_declared", "options",
    "evaluation_domain_declared", "cpu_renderer_kind_declared",
    "renderer_entry", "preset_qualification", "preview_export_qualification",
]
with output.open("w", encoding="utf-8", newline="") as f:
    writer = csv.DictWriter(f, fieldnames=fields)
    writer.writeheader()
    for effect in catalog:
        kind = effect["kind"]
        canonical = aliases.get(kind, kind)
        domain = next((label for label, kinds in domains if canonical in kinds), "Unknown")
        cpu = canonical in renderer_kinds
        for control in effect["controls"] or [{}]:
            writer.writerow({
                "effect_id": effect["id"], "kind": kind, "canonical_kind": canonical,
                "parameter": control.get("key", ""), "type": control.get("type", ""),
                "default": json.dumps(control.get("default"), ensure_ascii=False),
                "min": control.get("min"), "max": control.get("max"), "unit": control.get("unit"),
                "animatable_declared": control.get("animatable"),
                "options": json.dumps(control.get("options", []), ensure_ascii=False),
                "evaluation_domain_declared": domain, "cpu_renderer_kind_declared": cpu,
                "renderer_entry": "renderer::timeline::effects::apply_effects (dispatch candidate)" if cpu else "unresolved",
                "preset_qualification": "not verified",
                "preview_export_qualification": "not verified",
            })
print(f"Wrote {len(catalog)} video effect definitions to {output}")

audio_probe = subprocess.run(
    [sys.argv[1]], input='{"command":"audio_catalog"}\n',
    capture_output=True, text=True, check=True,
)
audio = json.loads(audio_probe.stdout)["ok"]
audio_output = root / "docs/qualification/THREE_PANEL_AUDIO_EFFECT_COVERAGE.csv"
audio_fields = [
    "effect_id", "kind", "parameter", "type", "default", "min", "max", "unit",
    "animatable_declared", "options", "catalog_status", "catalog_implementation",
    "evaluation_domain_declared", "renderer_entry", "preset_qualification",
    "preview_export_qualification",
]
with audio_output.open("w", encoding="utf-8", newline="") as f:
    writer = csv.DictWriter(f, fieldnames=audio_fields)
    writer.writeheader()
    for effect in audio:
        kind = effect["kind"]
        canonical = aliases.get(kind, kind)
        domain = next((label for label, kinds in domains if canonical in kinds), "Unknown")
        for control in effect["controls"] or [{}]:
            writer.writerow({
                "effect_id": effect["id"], "kind": kind,
                "parameter": control.get("key", ""), "type": control.get("type", ""),
                "default": json.dumps(control.get("default"), ensure_ascii=False),
                "min": control.get("min"), "max": control.get("max"), "unit": control.get("unit"),
                "animatable_declared": control.get("animatable"),
                "options": json.dumps(control.get("options", []), ensure_ascii=False),
                "catalog_status": effect["status"], "catalog_implementation": effect["implementation"],
                "evaluation_domain_declared": domain,
                "renderer_entry": "ner_audio::AudioMixer (dispatch candidate)" if domain == "AudioDsp" else "unresolved",
                "preset_qualification": "not verified", "preview_export_qualification": "not verified",
            })
print(f"Wrote {len(audio)} audio effect definitions to {audio_output}")
