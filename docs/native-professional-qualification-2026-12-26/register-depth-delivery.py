"""Add fixture-specific depth and range findings to the audit register."""
import json
from pathlib import Path

path = Path(__file__).with_name("stage-register.json")
data = json.loads(path.read_text(encoding="utf-8"))
stages = ("input", "producer", "transport", "consumer", "presentation", "final")


def record(name, identity, position, geometry, entries, last_good, first_bad):
    boundaries = []
    incoming = "unknown"
    for stage, entry in zip(stages, entries):
        status, representation, backend, transforms, observed, expected, evidence = entry
        outgoing = "unknown" if status == "unverified" else f"{name}/{stage}"
        boundaries.append(dict(stage=stage, status=status, identity=identity, position=position,
                               geometry=geometry, representation=representation, backend=backend,
                               transformations=transforms, copies="See evidence for capture limits",
                               timing="See fixture evidence", errors="See observed result",
                               expected=expected, observed=observed, evidence=evidence,
                               input_identity=incoming, output_identity=outgoing))
        incoming = outgoing
    return dict(id=name, last_good=last_good, first_bad=first_bad, boundaries=boundaries)


depth = record("stream-depth-ffv1", "Static tagged FFV1 ramp", "frame 0", "1024x128", [
    ("confirmed", "YUV444 10-bit BT.709 limited", "FFmpeg fixture", "lossless FFV1",
     "877 luma codes", "877 source codes", "verify-depth-delivery.py"),
    ("confirmed", "RGBA16 and binary16", "native decoder and working conversion", "canonical to working",
     "877 red values in both", "retain distinctions on this ramp", "depth-delivery-prores.log"),
    ("defective", "RGBA8", "GPU reconstructed boundary", "export_boundary_rgba8",
     "255 red values in separate reconstruction; runtime explicitly converts before writing",
     "preserve precision for high-depth delivery", "DEPTH_DELIVERY_FINDING.md"),
    ("partial", "raw RGBA8 to encoded YUV", "FFmpeg", "codec conversion",
     "ProRes and HEVC 10-bit; DNxHR 8-bit; decoded comparisons use stated range",
     "declared encoder input and precision", "depth-delivery-limited.log"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "correct presentation", "DEPTH_DELIVERY_FINDING.md"),
    ("partial", "independently decoded file", "pinned FFmpeg", "declared range conversion",
     "Matches reduced boundary within recorded error; ProRes range interpretation differs",
     "match source precision and metadata", "depth-delivery-prores.log"),
], "producer", "transport")

range_config = record("export-range-config", "Limited export settings", "configuration", "1024x128", [
    ("confirmed", "Limited", "native settings", "none", "requested Limited", "Limited", "depth-config-range.log"),
    ("defective", "Full", "canonical config adapter", "from_settings then to_settings",
     "Limited round-trips as Full", "retain selected range", "depth-config-range.log"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "retain selected range", "DEPTH_DELIVERY_FINDING.md"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "apply requested range", "DEPTH_DELIVERY_FINDING.md"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "consistent presentation", "DEPTH_DELIVERY_FINDING.md"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "matching samples and tags", "DEPTH_DELIVERY_FINDING.md"),
], "input", "producer")

matrix = record("export-matrix-default", "Eight tagged BT.709 patches", "frame 0 patch centers", "1024x128", [
    ("confirmed", "YUV444 10-bit BT.709 limited", "FFmpeg fixture", "lossless source",
     "tagged source patches", "fixed patches", "verify-depth-delivery.py"),
    ("partial", "RGBA8", "GPU separate reconstruction", "quality render and export conversion",
     "sampled RGB reference recorded", "known RGB at patch centers", "depth-delivery-patches.log"),
    ("defective", "YUV", "FFmpeg isolated conversion", "default RGB-to-YUV conversion",
     "default matches BT.601 full; no matrix reported; explicit BT.709 control matches tagged limited output",
     "declared and consistently applied output color policy", "export-matrix.log"),
    ("partial", "encoded YUV", "ProRes and HEVC", "independent decode",
     "decoded patch errors depend on chosen matrix and range", "matching declared interpretation", "depth-delivery-patches.log"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "correct presentation", "DEPTH_DELIVERY_FINDING.md"),
    ("partial", "RGB samples", "pinned FFmpeg", "matrix and range controlled decode",
     "sample errors vary with interpretation", "consistent tagged delivery", "depth-delivery-patches.log"),
], "producer", "transport")

parity = record("matched-edit-depths", "Matched static BT.709 FFV1 sources", "timeline 500 ms", "320x180", [
    ("confirmed", "YUV444 8, 10, 12 and 16 bit", "FFmpeg fixture", "higher-depth codes scale from 8-bit",
     "all lossless frames match generated bytes", "matched spatial input", "verify-edit-format-parity.py"),
    ("confirmed", "evaluated clip", "native evaluator", "transform, effect, opacity keyframes, rate, mask and mixed dissolve",
     "both depths request 500 ms or 250 ms at half speed; dissolve evaluates two layers at 0.5",
     "same edit and source time", "edit-format-parity.log"),
    ("partial", "native provider frames", "native decoder", "source decode",
     "individual decoded payloads not intercepted", "matched decoded samples", "EDIT_FORMAT_PARITY.md"),
    ("partial", "RGBA8 or FP16 working", "GPU", "same edit per working profile",
     "both profiles reported GPU; intermediate textures not captured", "equivalent composition", "edit-format-parity.log"),
    ("confirmed", "RGBA8", "GPU readback", "quality profile converted at output",
     "maximum cross-depth difference one code on tested cases", "at most two codes", "edit-format-parity.log"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "matched display and delivery", "EDIT_FORMAT_PARITY.md"),
], "presentation", None)

delivery = record("matched-edited-delivery", "Static mixed-depth edit at timeline 500 ms", "frame 15", "320x180", [
    ("confirmed", "YUV444 8, 10, 12 and 16 bit", "FFmpeg fixture", "scaled equivalent source codes",
     "source bytes verified", "matched spatial inputs", "verify-edit-format-parity.py"),
    ("confirmed", "evaluated clips", "native evaluator", "transform, brightness, keyframes, speed, mask and dissolve",
     "two layers at opacity 0.5; outgoing source time 250 ms", "same edit across depths", "edit-delivery.log"),
    ("partial", "RGBA8 reconstruction", "GPU", "FP16 to RGBA8",
     "separately reconstructed, actual encoder pipe not intercepted", "matched encoder input", "verify-edit-delivery.rs"),
    ("defective", "ProRes 422 10-bit", "FFmpeg", "RGBA8 to YUV",
     "file reports tv and omits matrix; closest reconstruction match uses full BT.601",
     "consistent sample and range metadata", "edit-delivery.log"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "correct presentation", "EDIT_FORMAT_PARITY.md"),
    ("partial", "decoded RGB", "pinned FFmpeg", "full BT.601 interpretation",
     "cross-depth decoded RGBA MAE 0.280, maximum 4", "matched decoded output", "edit-delivery.log"),
], "producer", "consumer")

motion = record("matched-moving-edit-delivery", "Moving mixed-depth edit at timeline 500 ms", "frame 15", "320x180", [
    ("confirmed", "YUV444 8, 10, 12 and 16 bit", "FFmpeg fixture", "30 distinct lossless frames",
     "all source bytes verified", "distinct reference frames", "verify-edit-format-parity.py"),
    ("confirmed", "evaluated clips", "native evaluator", "half speed and dissolve",
     "outgoing requests 250 ms; incoming requests 0 ms", "same evaluated source times", "edit-delivery-motion-identity.log"),
    ("partial", "RGBA8 or RGBA16", "native canonical provider", "separate reconstruction capture",
     "RGB matches source frame 8 at 267 ms and frame 0 at 0 ms exactly; descriptors report requested 250 ms",
     "identify actual selected source frame", "edit-delivery-motion-identity.log"),
    ("partial", "FP16 working to RGBA8", "GPU", "composed reconstruction",
     "GPU reconstruction recorded separately from actual export", "same composition", "EDIT_FORMAT_PARITY.md"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "correct presentation", "EDIT_FORMAT_PARITY.md"),
    ("partial", "ProRes 422 10-bit", "pinned FFmpeg", "full BT.601 interpretation",
     "RGB MAE 0.844–0.869 against reconstruction; cross-depth RGBA MAE 0.542",
     "equivalent delivery with correct tags", "edit-delivery-motion-identity.log"),
], "transport", None)

codec = record("compressed-edit-controls", "Six compressed sources and decoded FFV1 controls",
               "timeline 500 ms", "320x180", [
    ("confirmed", "six codec and pixel layouts", "FFmpeg", "lossless control creation",
     "native-format decoded bytes identical to controls", "same decoded source samples", "codec-edit-delivery.log"),
    ("confirmed", "evaluated clips", "native evaluator", "transform, brightness, keyframes, rate, mask and dissolve",
     "same snapshot and requested times", "same edit", "verify-edit-delivery.rs"),
    ("partial", "RGBA8 or RGBA16", "native provider", "source decode",
     "canonical RGB matches controls exactly for both clips", "equivalent canonical samples", "codec-edit-delivery.log"),
    ("partial", "FP16 working", "GPU", "composed reconstruction",
     "separate reconstruction; internal textures not captured", "correct composition", "CODEC_EDIT_DELIVERY.md"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "correct presentation", "CODEC_EDIT_DELIVERY.md"),
    ("partial", "ProRes 422 10-bit", "FFmpeg", "independent full BT.601 decode",
     "decoded delivery matches control exactly", "equivalent delivery", "codec-edit-delivery.log"),
], "transport", None)

rgb = record("rgb-avc-identity", "RGB AVC with gbr matrix", "timeline 500 ms", "320x180", [
    ("confirmed", "GBR 8-bit full range", "FFmpeg", "lossless control creation",
     "FFprobe reports gbr and decoded RGB matches control", "valid tagged RGB input", "codec-edit-delivery.log"),
    ("partial", "evaluated clips", "native evaluator", "composed edit",
     "canonical request issued", "source frame request", "codec-edit-delivery.log"),
    ("defective", "unsupported gbr tag", "native decoder", "color validation",
     "fast and quality paths reject source matrix gbr", "interpret RGB identity with matching layout", "codec-edit-rgb8-fast.log"),
    ("unverified", "unknown", "unknown", "unknown", "no composed frame", "correct composition", "CODEC_EDIT_DELIVERY.md"),
    ("unverified", "unknown", "unknown", "unknown", "unknown", "correct presentation", "CODEC_EDIT_DELIVERY.md"),
    ("unverified", "unknown", "unknown", "unknown", "export not reached", "correct delivery", "CODEC_EDIT_DELIVERY.md"),
], "input", "transport")

for item in (depth, range_config, matrix, parity, delivery, motion, codec, rgb):
    data["records"] = [r for r in data["records"] if r["id"] != item["id"]]
    data["records"].append(item)
path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
