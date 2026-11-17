/**
 * curve-lut.ts
 * ─────────────────────────────────────────────────────────────
 * Lookup Table Generator for Color Curves
 * 
 * Generates 512-sample LUT from control points using
 * Monotone Cubic Hermite (PCHIP) interpolation.
 * 
 * Output: Float32Array ready for GPU upload as RGBA16F texture
 */

import type { Point } from './monotone-cubic';
import {
  generateLUT,
  validatePoints,
  createThreePointKernel,
  insertKernel,
  prepareCircularCurve,
  type CurveConfig
} from './monotone-cubic';

/**
 * LUT configuration
 */
export interface LUTConfig {
  size: number;           // 512 default
  isCircular: boolean;   // For hue curves
  internalFormat?: number;  // WebGL internal format
  format?: number;        // WebGL format
  type?: number;         // WebGL data type
}

/**
 * Default LUT configuration
 */
export const DEFAULT_LUT_CONFIG: LUTConfig = {
  size: 512,
  isCircular: false,
  internalFormat: 0x8814, // RGBA16F
  format: 0x1908,         // RGBA
  type: 0x1406           // HALF_FLOAT_OES
};

/**
 * Convert normalized control points to internal format
 * 
 * UI points: {x: 0-255, y: 0-255}
 * Internal:  {x: 0-1, y: 0-1}
 */
export function normalizeUIPoints(
  uiPoints: { x: number; y: number }[]
): Point[] {
  return uiPoints.map(p => ({
    x: Math.max(0, Math.min(255, p.x)) / 255,
    y: Math.max(0, Math.min(255, p.y)) / 255
  }));
}

/**
 * Convert internal points to UI format
 * 
 * Internal: {x: 0-1, y: 0-1}
 * UI:     {x: 0-255, y: 0-255}
 */
export function denormalizeToUI(
  points: Point[]
): { x: number; y: number }[] {
  return points.map(p => ({
    x: Math.round(p.x * 255),
    y: Math.round(p.y * 255)
  }));
}

/**
 * Generate LUT from UI control points
 * 
 * @param uiPoints - Points in UI format (0-255)
 * @param config - LUT configuration
 * @returns Float32Array of size config.size
 */
export function generateLUTFromUI(
  uiPoints: { x: number; y: number }[],
  config: Partial<LUTConfig> = {}
): Float32Array {
  const fullConfig: LUTConfig = {
    ...DEFAULT_LUT_CONFIG,
    ...config
  };
  
  // Convert and validate points
  const points = validatePoints(normalizeUIPoints(uiPoints));
  
  // Inject endpoints for non-circular curves
  let workingPoints = points;
  
  if (!fullConfig.isCircular) {
    const hasZero = points.some(p => Math.abs(p.x) < 0.001);
    const hasOne = points.some(p => Math.abs(p.x - 1) < 0.001);
    
    if (!hasZero) {
      workingPoints = [{ x: 0, y: 1 }, ...points];
    }
    if (!hasOne) {
      workingPoints = [...workingPoints, { x: 1, y: 1 }];
    }
    
    workingPoints.sort((a, b) => a.x - b.x);
  } else {
    workingPoints = prepareCircularCurve(points);
  }
  
  // Generate LUT using PCHIP
  return generateLUT(workingPoints, fullConfig.size);
}

/**
 * Create a complete curve LUT with all 5 HSL curves
 */
export interface CurveLUTs {
  hueVsSat: Float32Array;
  hueVsHue: Float32Array;
  hueVsLuma: Float32Array;
  lumaVsSat: Float32Array;
  satVsSat: Float32Array;
}

/**
 * Generate all curve LUTs from Lumetri params
 */
export function generateAllCurveLUTs(
  params: {
    hueVsSat?: { points: { x: number; y: number }[] };
    hueVsHue?: { points: { x: number; y: number }[] };
    hueVsLuma?: { points: { x: number; y: number }[] };
    lumaVsSat?: { points: { x: number; y: number }[] };
    satVsSat?: { points: { x: number; y: number }[] };
  },
  config: Partial<LUTConfig> = {}
): CurveLUTs {
  const baseConfig = { ...DEFAULT_LUT_CONFIG, ...config };
  
  return {
    hueVsSat: generateLUTFromUI(
      params.hueVsSat?.points ?? [],
      { ...baseConfig, isCircular: true }
    ),
    hueVsHue: generateLUTFromUI(
      params.hueVsHue?.points ?? [],
      { ...baseConfig, isCircular: true }
    ),
    hueVsLuma: generateLUTFromUI(
      params.hueVsLuma?.points ?? [],
      { ...baseConfig, isCircular: true }
    ),
    lumaVsSat: generateLUTFromUI(
      params.lumaVsSat?.points ?? [],
      { ...baseConfig, isCircular: false }
    ),
    satVsSat: generateLUTFromUI(
      params.satVsSat?.points ?? [],
      { ...baseConfig, isCircular: false }
    )
  };
}

/**
 * Merge picker kernel with existing curve
 * 
 * @param existing - Current points
 * @param centerY - Click position (0-255 normalized to 0-1)
 * @param width - Kernel width (default 0.125 = ~32 in 255 space)
 * @param centerValue - Center point value (default 0.5 = 128)
 */
export function addPickerToCurve(
  existing: { x: number; y: number }[],
  centerY: number,
  width: number = 0.125,
  centerValue: number = 0.5
): { x: number; y: number }[] {
  const normalized = normalizeUIPoints(existing);
  const kernel = createThreePointKernel(
    centerY / 255,
    width,
    centerValue
  );
  const merged = insertKernel(normalized, kernel);
  
  return denormalizeToUI(merged);
}


/**
 * Create 1D texture data from LUT
 * Uses 2D texture with height=1 for WebGL compatibility
 * 
 * @param lut - Float32Array of size N
 * @returns Float32Array for 1xN texture
 */
export function createCurveTextureData(
  lut: Float32Array,
  targetSize: number = 512
): Float32Array {
  const data = new Float32Array(targetSize * 4);
  
  for (let i = 0; i < targetSize; i++) {
    // Sample LUT at regular intervals
    const lutIndex = Math.floor(i * lut.length / targetSize);
    const value = lut[Math.min(lutIndex, lut.length - 1)];
    
    data[i * 4 + 0] = value;   // R: gain
    data[i * 4 + 1] = 0;      // G
    data[i * 4 + 2] = 0;      // B
    data[i * 4 + 3] = 1;     // A
  }
  
  return data;
}

/**
 * Validate LUT for WebGL
 * - Check for NaN
 * - Check for reasonable range
 * - Clamp extreme values
 */
export function validateLUT(lut: Float32Array): Float32Array {
  const validated = new Float32Array(lut.length);
  
  for (let i = 0; i < lut.length; i++) {
    let v = lut[i];
    
    // Handle NaN
    if (isNaN(v)) {
      v = 1; // Default to identity
    }
    
    // Clamp extreme values (prevent wild saturation)
    v = Math.max(0, Math.min(2, v));
    
    validated[i] = v;
  }
  
  return validated;
}

/**
 * Create default identity LUT
 */
export function createIdentityLUT(size: number = 512): Float32Array {
  const lut = new Float32Array(size);
  
  for (let i = 0; i < size; i++) {
    lut[i] = 1;
  }
  
  return lut;
}

/**
 * Compare two LUTs for change detection
 * Used to avoid unnecessary GPU updates
 */
export function lutsEqual(
  a: Float32Array,
  b: Float32Array,
  epsilon: number = 0.0001
): boolean {
  if (a.length !== b.length) return false;
  
  for (let i = 0; i < a.length; i++) {
    if (Math.abs(a[i] - b[i]) > epsilon) {
      return false;
    }
  }
  
  return true;
}