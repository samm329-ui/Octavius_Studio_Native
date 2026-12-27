"""Read existing TXT-060 captures without changing the text workstream."""
from pathlib import Path
import hashlib
import json
import math
import numpy as np
from PIL import Image

root = Path(__file__).resolve().parents[2]
evidence = root / "docs/text-subtitle-workstream/evidence"
paths = {
    "producer": evidence / "frames/face-exact-800-italic.png",
    "transport_reference": evidence / "monitor-backing/native-monitor-texture-1280x720.png",
    "old_backing": evidence / "monitor-backing/old-layout-backed-canvas-640x360.png",
    "old_presentation": evidence / "monitor-backing/old-css-upscaled-presentation-1280x720.png",
}
images = {key: Image.open(path).convert("RGB") for key, path in paths.items()}
def compare(actual, expected):
    assert actual.size == expected.size
    a, b = np.asarray(actual, dtype=np.float64), np.asarray(expected, dtype=np.float64)
    mse = float(np.mean((a-b)**2))
    return {"mse": mse, "psnr_db": None if mse == 0 else 10*math.log10(255**2/mse)}

producer = images["producer"]
backing_reference = images["transport_reference"].resize((640, 360), Image.Resampling.LANCZOS)
presentation_reference = images["old_backing"].resize(producer.size, Image.Resampling.BILINEAR)
result = {
    "captures": {key: {"size": list(image.size), "file_sha256": hashlib.sha256(paths[key].read_bytes()).hexdigest()}
                 for key, image in images.items()},
    "producer_vs_transport": compare(images["transport_reference"], producer),
    "backing_vs_expected_resample": compare(images["old_backing"], backing_reference),
    "presentation_vs_expected_resample": compare(images["old_presentation"], presentation_reference),
    "presentation_vs_producer": compare(images["old_presentation"], producer),
}
print(json.dumps(result, indent=2))
assert result["producer_vs_transport"]["mse"] == 0
assert result["backing_vs_expected_resample"]["mse"] == 0
assert result["presentation_vs_expected_resample"]["mse"] == 0
assert result["presentation_vs_producer"]["mse"] > 0
