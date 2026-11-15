import { getTimelineTimeMs } from "../engine/clip-time";

export const frameToTimeString = (
  { frame }: { frame: number },
  { fps }: { fps: number }
): string => {
  // Calculate the total time in seconds
  const totalSeconds = frame / fps;

  // Calculate hours, minutes, seconds, and milliseconds
  const hours = Math.floor(totalSeconds / 3600);
  const remainingSeconds = totalSeconds % 3600;
  const minutes = Math.floor(remainingSeconds / 60);
  const seconds = Math.floor(remainingSeconds % 60);

  // Format the time string based on whether hours are zero or not
  if (hours > 0) {
    return `${hours}:${minutes.toString().padStart(2, "0")}:${seconds
      .toString()
      .padStart(2, "0")}`;
  }
  return `${minutes.toString().padStart(2, "0")}:${seconds
    .toString()
    .padStart(2, "0")}`;
};

const pad2 = (n: number): string => String(n).padStart(2, "0");

/**
 * Canonical timecode for the editor: HH:MM:SS:FF at the given sequence
 * frame rate. EVERY on-screen time display (Source, Program Monitor,
 * Timeline header, ruler) renders through this function so the notation
 * is identical everywhere.
 */
export const formatTimecode = (ms: number, fps: number): string => {
  const safeFps = fps > 0 && Number.isFinite(fps) ? fps : 30;
  const totalMs = Math.max(0, Math.floor(ms));
  const totalFrames = Math.floor((totalMs / 1000) * safeFps);
  const frame = totalFrames % Math.max(1, Math.round(safeFps));
  const totalSeconds = Math.floor(totalMs / 1000);
  const seconds = totalSeconds % 60;
  const minutes = Math.floor(totalSeconds / 60) % 60;
  const hours = Math.floor(totalSeconds / 3600);
  return `${pad2(hours)}:${pad2(minutes)}:${pad2(seconds)}:${pad2(frame)}`;
};

export const timeToString = ({ time }: { time: number }): string => {
  // Calculate the total time in seconds
  const totalSeconds = time / 1000;

  // Calculate hours, minutes, seconds, and milliseconds
  const hours = Math.floor(totalSeconds / 3600);
  const remainingSeconds = totalSeconds % 3600;
  const minutes = Math.floor(remainingSeconds / 60);
  const seconds = Math.floor(remainingSeconds % 60);

  // Format the time string based on whether hours are zero or not
  if (hours > 0) {
    return `${hours}:${minutes.toString().padStart(2, "0")}:${seconds
      .toString()
      .padStart(2, "0")}`;
  }
  return `${minutes.toString().padStart(2, "0")}:${seconds
    .toString()
    .padStart(2, "0")}`;
};

/**
 * Current playhead position in milliseconds.
 *
 * Phase 4: this used to scrape a `data-current-time` attribute off the
 * `#video-current-time` node — an attribute nothing ever wrote, so every
 * caller silently read 0. The engine playhead (mirrored from the native
 * clock) is the real authority; read it directly.
 */
export const getCurrentTime = (): number => {
  return getTimelineTimeMs();
};

