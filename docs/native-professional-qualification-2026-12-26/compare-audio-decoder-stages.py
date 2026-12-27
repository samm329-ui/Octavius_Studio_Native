"""Compare mono 44.1 kHz f32 dumps from dump-audio-decoder-stages.rs."""
import sys
from pathlib import Path
import numpy as np

root = Path(sys.argv[1])
def read(stream, backend, span):
    return np.fromfile(root / f"{stream}-{backend}-{span}.f32", dtype="<f4").astype(float)

def compare(a, b):
    n = min(len(a), len(b))
    a, b = a[:n], b[:n]
    # Positive lag means b is delayed relative to a.
    candidates = []
    for lag in range(-2048, 2049):
        x, y = (a[-lag:], b[:n+lag]) if lag < 0 else (a[:n-lag], b[lag:])
        candidates.append((float(np.mean((x-y)**2)), lag))
    mse, lag = min(candidates)
    cross = lambda x: int(np.count_nonzero((x[:-1] <= 0) & (x[1:] > 0)))
    return dict(frames=n, crossings=[cross(a), cross(b)],
                rms=[float(np.sqrt(np.mean(x*x))) for x in (a,b)],
                unaligned_rmse=float(np.sqrt(np.mean((a-b)**2))),
                best_lag_samples=lag, aligned_rmse=float(np.sqrt(mse)))

for stream in range(2):
    print(f"stream={stream}")
    for backend in ("symphonia", "ffmpeg"):
        full, part = read(stream, backend, "full"), read(stream, backend, "range")
        print(backend, "range vs full slice", compare(full[4410:4410+len(part)], part))
    print("full cross-backend", compare(read(stream,"symphonia","full"), read(stream,"ffmpeg","full")))
    print("range cross-backend", compare(read(stream,"symphonia","range"), read(stream,"ffmpeg","range")))
