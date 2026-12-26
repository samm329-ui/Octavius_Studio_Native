/** One drawable column. Native peaks are min/max; the web fallback only has
 * a mean |amplitude|, which it promotes into a symmetric min/max pair. */
export interface WaveformBucket {
  min: number;
  max: number;
  peak: number;
  rms: number;
}

/** Fixed source-time granularity for progressively requested waveform tiles. */
export const WAVEFORM_TILE_SEC = 10;
export const MAX_SOURCE_TILES = 240;

/** One fixed source-time tile. Tiles always start on the absolute source grid,
 * so a split or trim keeps hitting the same entries instead of decoding the
 * two new clip windows. */
export interface WaveformTile {
  startSec: number;
  endSec: number;
  buckets: WaveformBucket[];
}

/**
 * Sample the requested clip window from fixed source tiles.
 *
 * `sourceStartSec` and `sourceDurationSec` describe the clip's window in the
 * MEDIA timebase (the trim window), not its displayed length. Playback rate is
 * already reflected in the displayed length; using that length here made a
 * ramped clip show only part of its source stretched to full width and made
 * the remainder blank. Reversed clips traverse the same source window from the
 * out point back to the in point.
 *
 * Deliberately returns an ABSOLUTE amplitude scale. Normalising each clip
 * window to its own maximum made a split rescale both halves and made the
 * waveform unreliable as an audio-integrity check.
 */
export function sampleWaveformTiles(
  tiles: WaveformTile[],
  sourceStartSec: number,
  sourceDurationSec: number,
  bucketCount: number,
  reversed = false,
): number[] {
  const amplitudes = new Array<number>(bucketCount).fill(0);
  if (sourceDurationSec <= 0 || bucketCount <= 0) return amplitudes;
  for (const tile of tiles) {
    const span = tile.endSec - tile.startSec;
    if (span <= 0 || tile.buckets.length === 0) continue;
    for (let i = 0; i < tile.buckets.length; i += 1) {
      const bucket = tile.buckets[i];
      const bucketTimeSec = tile.startSec + ((i + 0.5) / tile.buckets.length) * span;
      const sourceFraction = (bucketTimeSec - sourceStartSec) / sourceDurationSec;
      if (sourceFraction < 0 || sourceFraction >= 1) continue;
      const fraction = reversed ? 1 - sourceFraction : sourceFraction;
      const outputIndex = Math.min(
        bucketCount - 1,
        Math.max(0, Math.floor(fraction * bucketCount)),
      );
      const amplitude = Math.min(
        1,
        bucket.peak || Math.max(Math.abs(bucket.min), Math.abs(bucket.max)),
      );
      if (amplitude > amplitudes[outputIndex]) {
        amplitudes[outputIndex] = amplitude;
      }
    }
  }
  return amplitudes;
}
