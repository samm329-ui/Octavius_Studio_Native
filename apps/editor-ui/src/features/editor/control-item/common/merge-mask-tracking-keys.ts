/** Merge generated keys while retaining manual corrections at coincident times. */
export function mergeMaskTrackingKeys<T extends { time: number; source?: string }>(keys: T[]): T[] {
  const sorted = [...keys].sort((a, b) => a.time - b.time);
  const merged: T[] = [];
  for (const key of sorted) {
    const previous = merged[merged.length - 1];
    if (!previous || Math.abs(key.time - previous.time) > 1e-6) {
      merged.push(key);
    } else if (previous.source === "tracking" && key.source !== "tracking") {
      merged[merged.length - 1] = key;
    }
  }
  return merged;
}
