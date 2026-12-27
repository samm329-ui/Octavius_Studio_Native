"""Reproduce the Program Monitor backing-store defect offline.

Current canvas (before this fix):
    native monitor texture (1280x720)
      -> canvas backing sized from untransformed layout at zoom 0.5 (640x360)
      -> CSS transform upscales the canvas back to 1280x720

Fixed canvas:
    native monitor texture (1280x720)
      -> backing store follows the transformed box (1280x720)
      -> one canvas pixel per device pixel

The native texture already contains the detail. The old chain throws it away
before the CSS presentation step. This script quantifies that loss; it does not
run the UI.
"""

from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "docs/text-subtitle-workstream/evidence/frames/face-exact-800-italic.png"
OUT = ROOT / "docs/text-subtitle-workstream/evidence/monitor-backing"
OUT.mkdir(parents=True, exist_ok=True)


def luminance(image: Image.Image) -> np.ndarray:
    return np.asarray(image.convert("RGB"), dtype=np.float32).mean(axis=2)


def psnr(a: Image.Image, b: Image.Image) -> float:
    x = np.asarray(a.convert("RGB"), dtype=np.float32)
    y = np.asarray(b.convert("RGB"), dtype=np.float32)
    mse = float(np.mean((x - y) ** 2))
    return float("inf") if mse == 0 else 10.0 * np.log10((255.0**2) / mse)


def tenengrad(image: Image.Image) -> float:
    "Mean gradient magnitude; higher is sharper."
    y = luminance(image)
    gx = y[:, 1:] - y[:, :-1]
    gy = y[1:, :] - y[:-1, :]
    return float(np.mean(gx[:-1, :] ** 2 + gy[:, :-1] ** 2))


native = Image.open(SOURCE).convert("RGB")
assert native.size == (1280, 720), native.size

# The monitor is scaled to half its layout size by CSS zoom, while the shell
# must still deliver the full 1280x720 texture. The old backing store used the
# 640x360 layout size; the browser then transformed it back to 1280x720.
layout = (native.width // 2, native.height // 2)
old_backing = native.resize(layout, Image.Resampling.LANCZOS)
old_chain = old_backing.resize(native.size, Image.Resampling.BILINEAR)

native.save(OUT / "native-monitor-texture-1280x720.png")
old_backing.save(OUT / "old-layout-backed-canvas-640x360.png")
old_chain.save(OUT / "old-css-upscaled-presentation-1280x720.png")

# Locate the text so a 100% crop can be inspected without downscaling.
gray = np.asarray(native.convert("L"))
ys, xs = np.where(gray > 80)
box = (max(0, int(xs.min()) - 24), max(0, int(ys.min()) - 24),
       min(native.width, int(xs.max()) + 24), min(native.height, int(ys.max()) + 24))
# Keep the crop a fixed size so both rows are directly comparable.
left, top, right, bottom = box
crop = native.crop((left, top, min(left + 760, 1280), min(top + 180, 720)))
old_crop = old_chain.crop((left, top, min(left + 760, 1280), min(top + 180, 720)))

sheet = Image.new("RGB", (crop.width, crop.height * 2 + 48), (28, 28, 30))
sheet.paste(crop, (0, 24))
sheet.paste(old_crop, (0, crop.height + 48))
draw = ImageDraw.Draw(sheet)
draw.text((8, 6), "Native 1:1", fill=(235, 235, 235))
draw.text((8, crop.height + 30), "Old chain: downscale to layout backing, then CSS upscale", fill=(235, 235, 235))
sheet.save(OUT / "old-vs-native-crop-100pct.png")

report = {
    "native_size": native.size,
    "old_backing_size": old_backing.size,
    "old_chain_psnr_vs_native_db": round(psnr(native, old_chain), 3),
    "native_tenengrad": round(tenengrad(native), 3),
    "old_chain_tenengrad": round(tenengrad(old_chain), 3),
    "tenengrad_loss_percent": round(
        100.0 * (1.0 - tenengrad(old_chain) / tenengrad(native)), 2
    ),
}
print(report)
