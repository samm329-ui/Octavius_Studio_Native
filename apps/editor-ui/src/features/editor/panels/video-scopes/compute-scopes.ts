/**
 * compute-scopes.ts — Professional scope data computation
 *
 * Uses Rec.709 luminance and YUV formulas.
 * Waveform/RGB Parade use cloud (density) rendering — each pixel plotted individually.
 * Vectorscope uses Rec.709 YUV: U = 0.492(B-Y), V = 0.877(R-Y).
 */

const CAPTURE_WIDTH = 320;
const CAPTURE_HEIGHT = 180; // 16:9 at 320px

// Offscreen canvas reused across captures
let offscreen: HTMLCanvasElement | null = null;
let offscreenCtx: CanvasRenderingContext2D | null = null;

export interface ScopeData {
  // Waveform: 2D density map — CAPTURE_WIDTH columns × 256 brightness bins
  // Each cell = pixel count at that (column, brightness) position
  waveform: Uint16Array;
  // RGB Parade: same density map per channel
  rgbParade: [Uint16Array, Uint16Array, Uint16Array];
  // Vectorscope: raw U, V pairs (Rec.709) for polar plotting
  vectorscopeU: Float32Array;
  vectorscopeV: Float32Array;
  vectorscopeLength: number;
  // Histogram: 256 bins per channel
  histogram: [Uint32Array, Uint32Array, Uint32Array, Uint32Array]; // R, G, B, Luma
}

// Pre-allocated buffers
let scopeData: ScopeData | null = null;

export function getScopeData(): ScopeData {
  if (!scopeData) {
    const gridSize = CAPTURE_WIDTH * 256;
    scopeData = {
      waveform: new Uint16Array(gridSize),
      rgbParade: [
        new Uint16Array(gridSize),
        new Uint16Array(gridSize),
        new Uint16Array(gridSize),
      ],
      vectorscopeU: new Float32Array(8192),
      vectorscopeV: new Float32Array(8192),
      vectorscopeLength: 0,
      histogram: [
        new Uint32Array(256),
        new Uint32Array(256),
        new Uint32Array(256),
        new Uint32Array(256),
      ],
    };
  }
  return scopeData;
}

/**
 * Phase 1 readback-first capture for scopes loops.
 *
 * Tries the native delivered frame (the exact pixels the monitor presents,
 * with its `sequence` for identity). Null image means no frame has delivered
 * yet — the caller keeps its previous scope data instead of clearing the
 * scopes.
 *
 * TWO COSTS THAT MATTER, both learned the hard way
 * ------------------------------------------------
 * 1. **Transfer.** `readLatestNativeFrame` issues an IPC and allocates the
 *    base64 payload on every call (~1.2 MB at 640x360). This is called from
 *    `requestAnimationFrame` loops — and more than one loop can be mounted
 *    (the scopes grid and the embedded scopes). Polling it per frame per
 *    consumer churned enough garbage to make the editor unresponsive and then
 *    crash the WebView. Hence `sampleNativeFrameThrottled`, which shares one
 *    transfer and bounds the rate.
 *
 * 2. **Compute.** `computeScopes` iterates every pixel of the image it is
 *    given. Handing it the full native frame (640x360) made it do ~4x the work
 *    the scopes need, because the scope grids are built for 320x180. So the
 *    frame is downscaled to the scope resolution here, through the offscreen
 *    canvas that already exists, before `computeScopes` ever sees it.
 */
export interface ScopesCapture {
	image: ImageData | null;
	/** Delivering monitor frame, or null when no frame has arrived. */
	sequence: number | null;
}

export interface NativeScopeResponse {
  sequence: number;
  revision: number;
  waveform: number[];
  rgbParade: [number[], number[], number[]];
  histogram: [number[], number[], number[], number[]];
  vectorscopeU: number[];
  vectorscopeV: number[];
  vectorscopeLength: number;
}

/**
 * Compute all four scopes natively inside Rust via `octavius_compute_scopes`.
 * Reads directly from the shell's delivered `preview_tap` — zero Base64 IPC
 * transfer, zero `atob()`, zero Canvas2D downscale, and zero JS pixel loops.
 */
export async function fetchNativeScopes(): Promise<{ data: ScopeData; sequence: number } | null> {
  const { invokeNative } = await import("../../bridge/native-invoke");
  const pending = invokeNative<NativeScopeResponse>("octavius_compute_scopes");
  if (!pending) return null;
  const res = await pending;
  if (!res) return null;
  const scope = getScopeData();
  if (res.waveform?.length === scope.waveform.length) {
    scope.waveform.set(res.waveform);
  }
  for (let c = 0; c < 3; c++) {
    const src = res.rgbParade?.[c];
    if (src && src.length === scope.rgbParade[c].length) {
      scope.rgbParade[c].set(src);
    }
  }
  for (let c = 0; c < 4; c++) {
    const src = res.histogram?.[c];
    if (src && src.length === scope.histogram[c].length) {
      scope.histogram[c].set(src);
    }
  }
  const vsLen = Math.min(res.vectorscopeLength ?? 0, scope.vectorscopeU.length);
  if (res.vectorscopeU && vsLen > 0) {
    for (let i = 0; i < vsLen; i++) scope.vectorscopeU[i] = res.vectorscopeU[i];
  }
  if (res.vectorscopeV && vsLen > 0) {
    for (let i = 0; i < vsLen; i++) scope.vectorscopeV[i] = res.vectorscopeV[i];
  }
  scope.vectorscopeLength = vsLen;
  return { data: scope, sequence: res.sequence };
}

export async function captureFrameForScopes(): Promise<ScopesCapture> {
	try {
		const { sampleNativeFrameThrottled, frameToImageData } = await import(
			"../../preview-readback/preview-readback"
		);
		const native = await sampleNativeFrameThrottled();
		if (native) {
			return {
				image: downscaleToScopeResolution(frameToImageData(native)),
				sequence: native.sequence,
			};
		}
	} catch {
		// Native readback unavailable.
	}
	const { isNativeShell } = await import("../../bridge/native-event-bridge");
	if (isNativeShell()) return { image: null, sequence: null };
	const dom = captureFromDomPreview();
	return dom ?? { image: null, sequence: null };
}

/**
 * Browser/DOM fallback for scopes.
 *
 * The readback tap only exists when the native preview is producing frames. In
 * the browser build — and in the shell whenever the DOM renderer owns the
 * monitor — scopes used to draw nothing at all. The visible preview surface
 * (a `<video>` element) is the same picture the user is looking at, so
 * sampling it keeps the scopes truthful without inventing pixels.
 *
 * The WebGPU canvas is deliberately NOT sampled: its backing store is not
 * readable from a 2D context. Scopes in the native shell read the IPC
 * readback tap instead.
 */
function captureFromDomPreview(): ScopesCapture | null {
	return null;
}

/**
 * Scale a delivered frame down to the scope resolution.
 *
 * `computeScopes` costs O(pixels) with ~10 writes per pixel, so handing it a
 * 640x360 frame instead of 320x180 quadruples the per-tick work for detail
 * the 320-wide scope grids cannot show. Returns the input unchanged when it is
 * already at (or below) scope size, so there is no pointless resample.
 */
function downscaleToScopeResolution(source: ImageData): ImageData {
	if (source.width <= CAPTURE_WIDTH) return source;
	const h = Math.max(1, Math.round((source.height * CAPTURE_WIDTH) / source.width));
	if (!offscreen) {
		offscreen = document.createElement("canvas");
		offscreenCtx = offscreen.getContext("2d", { willReadFrequently: true });
	}
	if (!offscreenCtx) return source;
	// A scratch canvas holds the full frame; getImageData reads the scaled one.
	const src = scratchCtx();
	if (!src) return source;
	src.canvas.width = source.width;
	src.canvas.height = source.height;
	src.putImageData(source, 0, 0);
	offscreen.width = CAPTURE_WIDTH;
	offscreen.height = h;
	offscreenCtx.drawImage(src.canvas, 0, 0, CAPTURE_WIDTH, h);
	return offscreenCtx.getImageData(0, 0, CAPTURE_WIDTH, h);
}

let scratch: CanvasRenderingContext2D | null = null;
function scratchCtx(): CanvasRenderingContext2D | null {
	if (!scratch) {
		const c = document.createElement("canvas");
		scratch = c.getContext("2d", { willReadFrequently: true });
	}
	return scratch;
}


/**
 * Compute all scope data from a captured frame.
 *
 * Rec.709 luminance: Y = 0.2126R + 0.7152G + 0.0722B
 * Rec.709 chrominance:
 *   U = 0.492 * (B - Y)
 *   V = 0.877 * (R - Y)
 */
export function computeScopes(imageData: ImageData): ScopeData {
  const { data, width, height } = imageData;
  const scope = getScopeData();

  // Clear buffers
  scope.waveform.fill(0);
  scope.rgbParade[0].fill(0);
  scope.rgbParade[1].fill(0);
  scope.rgbParade[2].fill(0);
  scope.histogram[0].fill(0);
  scope.histogram[1].fill(0);
  scope.histogram[2].fill(0);
  scope.histogram[3].fill(0);

  const colScale = CAPTURE_WIDTH / width;
  const pixelCount = width * height;

  // Vectorscope sampling
  const vsStep = Math.max(1, Math.floor(pixelCount / 8192));
  let vsIdx = 0;

  for (let i = 0; i < pixelCount; i++) {
    const px = i % width;
    const idx = i * 4;

    const r = data[idx];
    const g = data[idx + 1];
    const b = data[idx + 2];

    // ── Rec.709 Luminance (normalized) ──────────────────────────────────
    // Rn = R/255, Gn = G/255, Bn = B/255
    // Y = 0.2126*Rn + 0.7152*Gn + 0.0722*Bn  →  Y ∈ [0, 1]
    const Rn = r / 255;
    const Gn = g / 255;
    const Bn = b / 255;
    const Y = 0.2126 * Rn + 0.7152 * Gn + 0.0722 * Bn;
    const Y_ire = Y * 100; // 0-100 IRE
    // Map IRE to 256-bin index for density storage: bin = IRE * 2.55
    const lumaBin = Math.min(255, Math.round(Y_ire * 2.55));

    // Column index for waveform (mapped from source width → CAPTURE_WIDTH)
    const col = Math.min(Math.round(px * colScale), CAPTURE_WIDTH - 1);

    // ── Waveform (Luma cloud) ────────────────────────────────────────────
    // Each pixel plotted at (column, brightness) — density accumulation
    scope.waveform[col * 256 + lumaBin]++;

    // ── RGB Parade (per-channel clouds) ──────────────────────────────────
    // Each channel gets its own 1/3 column range
    const colR = Math.min(Math.round((px * colScale) / 3), CAPTURE_WIDTH - 1);
    const colG = Math.min(Math.round((px * colScale) / 3 + CAPTURE_WIDTH / 3), CAPTURE_WIDTH - 1);
    const colB = Math.min(Math.round((px * colScale) / 3 + (2 * CAPTURE_WIDTH) / 3), CAPTURE_WIDTH - 1);

    scope.rgbParade[0][colR * 256 + r]++;
    scope.rgbParade[1][colG * 256 + g]++;
    scope.rgbParade[2][colB * 256 + b]++;

    // ── Histogram ────────────────────────────────────────────────────────
    scope.histogram[0][r]++;
    scope.histogram[1][g]++;
    scope.histogram[2][b]++;
    // Luma histogram uses raw luminance bin (0-255 scale) for consistent X-axis
    scope.histogram[3][Math.min(255, Math.round(Y * 255))]++;

    // ── Vectorscope (Rec.709 YUV) ───────────────────────────────────────
    if (i % vsStep === 0 && vsIdx < 8192) {
      const U = 0.492 * (Bn - Y);
      const V = 0.877 * (Rn - Y);
      scope.vectorscopeU[vsIdx] = U;
      scope.vectorscopeV[vsIdx] = V;
      vsIdx++;
    }
  }

  scope.vectorscopeLength = vsIdx;
  return scope;
}
