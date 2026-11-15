/**
 * spectrogram-fft.ts — minimal radix-2 FFT for the clip spectrogram.
 *
 * Iterative Cooley-Tukey, no dependencies. `forward` computes the DFT of a
 * real signal (windowed before calling). Magnitudes in dB are the caller's
 * concern. Length must be a power of two.
 */

export function fftRadix2(real: Float32Array, imag: Float32Array): void {
  const n = real.length;
  if (n !== imag.length || (n & (n - 1)) !== 0 || n < 2) {
    throw new Error(`fftRadix2: length must be a power of two >= 2, got ${n}`);
  }

  // Bit-reversal permutation
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) {
      const tr = real[i];
      real[i] = real[j];
      real[j] = tr;
      const ti = imag[i];
      imag[i] = imag[j];
      imag[j] = ti;
    }
  }

  for (let len = 2; len <= n; len <<= 1) {
    const ang = (-2 * Math.PI) / len;
    const wlenCos = Math.cos(ang);
    const wlenSin = Math.sin(ang);
    const half = len >> 1;
    for (let i = 0; i < n; i += len) {
      let wCos = 1;
      let wSin = 0;
      for (let j = 0; j < half; j++) {
        const uR = real[i + j];
        const uI = imag[i + j];
        const vR = real[i + j + half] * wCos - imag[i + j + half] * wSin;
        const vI = real[i + j + half] * wSin + imag[i + j + half] * wCos;
        real[i + j] = uR + vR;
        imag[i + j] = uI + vI;
        real[i + j + half] = uR - vR;
        imag[i + j + half] = uI - vI;
        const nextCos = wCos * wlenCos - wSin * wlenSin;
        wSin = wSin * wlenCos + wCos * wlenSin;
        wCos = nextCos;
      }
    }
  }
}

const hannCache = new Map<number, Float32Array>();
/** Periodic Hann window, cached per size. */
export function hannWindow(size: number): Float32Array {
  const cached = hannCache.get(size);
  if (cached) return cached;
  const w = new Float32Array(size);
  for (let i = 0; i < size; i++) {
    w[i] = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / size);
  }
  hannCache.set(size, w);
  return w;
}

/** dB magnitude of one bin, floored at `floorDb`. */
export function magnitudeDb(re: number, im: number, floorDb = -100): number {
  const mag = Math.sqrt(re * re + im * im);
  const db = 20 * Math.log10(Math.max(mag, 1e-9));
  return Math.max(floorDb, db);
}
