/**
 * audio-data-loader.ts — shared decode path for the timeline's audio widgets
 * (waveform, spectrogram). Resolves the native-shell path first (the
 * asset-protocol src may 403), falls back to the web src, LRU-cached.
 */

import { getAudioData, type AudioData } from "@remotion/media-utils";
import { isNativeShell } from "../bridge/native-event-bridge";
import { nativeWaveformClient } from "../bridge/native-waveform-client";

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

function base64ToBlob(base64: string, mimeType: string): Blob {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return new Blob([bytes.buffer as ArrayBuffer], { type: mimeType });
}

async function loadNative(nativePath: string): Promise<AudioData | null> {
  const key = `native:${nativePath}`;
  const hit = cache.get(key);
  if (hit) return hit;
  if (pending.has(key)) return pending.get(key)!;
  const p = nativeWaveformClient
    .readAudioBytes(nativePath)
    .then(async (view) => {
      if (!view) return null;
      const url = URL.createObjectURL(base64ToBlob(view.base64, view.mimeType));
      try {
        const data = await getAudioData(url);
        cache.set(key, data);
        return data;
      } finally {
        URL.revokeObjectURL(url);
      }
    })
    .catch(() => null)
    .finally(() => pending.delete(key));
  pending.set(key, p);
  return p;
}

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
  nativePath: string,
): Promise<AudioData | null> {
  if (nativePath && isNativeShell()) {
    const native = await loadNative(nativePath);
    if (native) return native;
  }
  if (!src) return null;
  return loadWeb(src);
}
