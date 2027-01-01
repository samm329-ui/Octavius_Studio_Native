/**
 * audio-data-loader.ts — shared decode path for the timeline's audio widgets
 * Browser-only spectrogram fallback. Desktop analysis runs in Rust.
 */

import { getAudioData, type AudioData } from "@remotion/media-utils";

class LruCache<V> {
  private readonly map = new Map<string, V>();
  constructor(private readonly max = 32) {}
  get(key: string): V | undefined {
    const hit = this.map.get(key);
    if (hit === undefined) return undefined;
    this.map.delete(key);
    this.map.set(key, hit);
    return hit;
  }
  set(key: string, value: V): void {
    if (this.map.has(key)) this.map.delete(key);
    while (this.map.size >= this.max) {
      const oldest = this.map.keys().next().value;
      if (oldest !== undefined) this.map.delete(oldest);
    }
    this.map.set(key, value);
  }
}

const cache = new LruCache<AudioData>(32);
const pending = new Map<string, Promise<AudioData | null>>();

async function loadWeb(src: string): Promise<AudioData | null> {
  const hit = cache.get(src);
  if (hit) return hit;
  if (pending.has(src)) return pending.get(src)!;
  const p = getAudioData(src)
    .then((data) => {
      cache.set(src, data);
      return data;
    })
    .catch(() => null)
    .finally(() => pending.delete(src));
  pending.set(src, p);
  return p;
}

/** Resolve the best decode path for a clip. Never throws. */
export async function loadClipAudioData(
  src: string,
): Promise<AudioData | null> {
  if (!src) return null;
  return loadWeb(src);
}
