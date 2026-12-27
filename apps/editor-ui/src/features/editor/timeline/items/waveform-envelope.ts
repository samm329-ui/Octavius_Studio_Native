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
  /** Actual source-grid spacing, including a possibly short final bucket. */
  secondsPerBucket?: number;
  channelBuckets?: WaveformBucket[][];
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


/** Aggregate all source buckets overlapping each display column. Missing
 * tiles remain null so a loading gap is never drawn as measured silence. */
export function sampleWaveformEnvelopes(
  tiles: WaveformTile[],
  sourceStartSec: number,
  sourceDurationSec: number,
  bucketCount: number,
  reversed = false,
  channel?: number,
): Array<WaveformBucket | null> {
  if (bucketCount <= 0 || sourceDurationSec <= 0) return [];
  const result: Array<WaveformBucket | null> = Array(bucketCount).fill(null);
  const weights = new Float64Array(bucketCount);
  const step = sourceDurationSec / bucketCount;
  const sourceEnd = sourceStartSec + sourceDurationSec;
  for (const tile of tiles) {
    const buckets = channel === undefined ? tile.buckets : tile.channelBuckets?.[channel];
    if (!buckets?.length || tile.endSec <= tile.startSec) continue;
    const spacing = tile.secondsPerBucket ?? (tile.endSec - tile.startSec) / buckets.length;
    if (!(spacing > 0)) continue;
    for (let i = 0; i < buckets.length; i++) {
      const from = Math.max(sourceStartSec, tile.startSec + i * spacing);
      const to = Math.min(sourceEnd, tile.endSec, tile.startSec + (i + 1) * spacing);
      if (to <= from) continue;
      const first = Math.max(0, Math.floor((from - sourceStartSec) / step + 1e-8));
      const last = Math.min(bucketCount - 1, Math.ceil((to - sourceStartSec) / step - 1e-8) - 1);
      const bucket = buckets[i];
      for (let column = first; column <= last; column++) {
        const overlap = Math.min(to, sourceStartSec + (column + 1) * step)
          - Math.max(from, sourceStartSec + column * step);
        if (overlap <= 0) continue;
        const old = result[column];
        const weight = weights[column];
        result[column] = old ? {
          min: Math.min(old.min, bucket.min),
          max: Math.max(old.max, bucket.max),
          peak: Math.max(old.peak, bucket.peak),
          rms: Math.sqrt((old.rms ** 2 * weight + bucket.rms ** 2 * overlap) / (weight + overlap)),
        } : { ...bucket };
        weights[column] += overlap;
      }
    }
  }
  return reversed ? result.reverse() : result;
}

/** Build separate signed peak envelopes directly from decoded PCM. */
function* pcmWaveformTileSteps(
  channels: Float32Array[], rate: number, start: number, duration: number, count: number,
): Generator<void, WaveformTile | null, void> {
  if (!channels.length || rate <= 0 || duration <= 0 || count <= 0) return null;
  const startFrame = Math.max(0, Math.round(start * rate));
  const endFrame = Math.min(channels[0].length, Math.round((start + duration) * rate));
  if (endFrame <= startFrame) return null;
  const channelBuckets = channels.map(() => [] as WaveformBucket[]);
  const combined: WaveformBucket[] = [];
  const span = endFrame - startFrame;
  const n = Math.min(count, span);
  let work = 0;
  for (let i = 0; i < n; i++) {
    const from = startFrame + Math.floor(i * span / n);
    const to = startFrame + Math.floor((i + 1) * span / n);
    let allMin = Infinity, allMax = -Infinity, energy = 0, frames = 0;
    for (let channel = 0; channel < channels.length; channel++) {
      const samples = channels[channel];
      let min = Infinity, max = -Infinity, sum = 0, size = 0;
      for (let frame = from; frame < Math.min(to, samples.length); frame++) {
        if (++work >= 16384) { work = 0; yield; }
        const value = samples[frame];
        if (!Number.isFinite(value)) continue;
        min = Math.min(min, value); max = Math.max(max, value);
        sum += value * value; size++;
      }
      if (!size) { min = 0; max = 0; }
      channelBuckets[channel].push({ min, max, peak: Math.max(Math.abs(min), Math.abs(max)),
        rms: size ? Math.sqrt(sum / size) : 0 });
      allMin = Math.min(allMin, min); allMax = Math.max(allMax, max);
      energy += sum; frames += size;
    }
    combined.push({ min: allMin, max: allMax, peak: Math.max(Math.abs(allMin), Math.abs(allMax)),
      rms: frames ? Math.sqrt(energy / frames) : 0 });
  }
  return { startSec: startFrame / rate, endSec: endFrame / rate, buckets: combined, channelBuckets };
}

// The synchronous entry point remains useful for small offline callers.
export function pcmWaveformTile(
  channels: Float32Array[], rate: number, start: number, duration: number, count: number,
): WaveformTile | null {
  const steps = pcmWaveformTileSteps(channels, rate, start, duration, count);
  let step = steps.next();
  while (!step.done) step = steps.next();
  return step.value;
}

// Browser-source fallback yields regularly so decoding a long waveform cannot
// monopolize the editor's event loop after the audio data has loaded.
export async function pcmWaveformTileAsync(
  channels: Float32Array[], rate: number, start: number, duration: number, count: number,
  cancelled: () => boolean,
): Promise<WaveformTile | null> {
  const steps = pcmWaveformTileSteps(channels, rate, start, duration, count);
  let deadline = performance.now() + 8;
  for (;;) {
    if (cancelled()) return null;
    const step = steps.next();
    if (step.done) return step.value;
    if (performance.now() >= deadline) {
      await new Promise<void>((resolve) => setTimeout(resolve, 0));
      deadline = performance.now() + 8;
    }
  }
}
