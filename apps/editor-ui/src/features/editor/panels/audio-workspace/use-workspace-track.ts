/**
 * use-workspace-track.ts — the Audio Workspace's single selection context.
 *
 * One resolver for everything that needs "which track / which audio clip is
 * the user working on right now": Core Console, Effect Rack, Mixer highlight,
 * Channel inspector, rack target resolution. It never invents an audio
 * target:
 *
 *   track   — explicit workspace pick (mixer strip / track header, pinned in
 *             audio-editor-store) comes first because the caller clears the
 *             pin the moment the engine selection changes. So in practice:
 *             timeline selection wins, explicit track pick wins over stale
 *             context, first audio track is the idle fallback.
 *   clip    — the single selected clip, but ONLY when it is an audio clip
 *             (type "audio" or hasAudio — linked audio of a video clip
 *             counts). A video-only selection is reported as videoOnly
 *             and never resolves to an audio-clip target.
 *   contextClip — the audio clip to act on: the selected audio clip, or
 *             (when nothing is selected) the first audio clip in the project.
 *             null when a video-only clip is selected — callers show their
 *             audio-target empty states instead of faking one.
 */

import { useEngineSelector } from "../../engine/engine-provider";
import {
  selectActiveClip,
  selectSelection,
  selectAllClips,
  selectOrderedTracks,
} from "../../engine/selectors";
import { resolveWorkspaceTrack } from "../../engine/audio-track-ops";
import {
  useAudioEditorSelectedTrackId,
} from "./audio-editor-store";
import type { Clip, Track } from "../../engine/engine-core";

export function isAudioClip(clip: Clip | null | undefined): boolean {
  if (!clip) return false;
  return (
    clip.type === "audio" ||
    !!(clip.details as { hasAudio?: boolean } | undefined)?.hasAudio
  );
}

export interface WorkspaceTrackContext {
  /** Resolved track (pinned → audio-clip's track → first audio). */
  track: Track | null;
  trackId: string | null;
  /** The single selected clip of any type (for display/readout purposes). */
  clip: Clip | null;
  /** The selected clip when it carries an audio channel; otherwise null. */
  audioClip: Clip | null;
  /** True when the user selected exactly one clip and it has no audio. */
  videoOnly: boolean;
  /** The clip the workspace operates on: the selected audio clip, or the
   *  first audio clip when nothing is selected. Null under a video-only
   *  selection (callers must not fall back to acting on hidden clips). */
  contextClip: Clip | null;
}

export function useWorkspaceTrack(): WorkspaceTrackContext {
  const state = useEngineSelector((s) => s);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);
  const rawActiveClip = useEngineSelector(selectActiveClip);
  const selectedTrackId = useAudioEditorSelectedTrackId();

  const clip =
    rawActiveClip ??
    (selection.length === 1
      ? allClips.find((c) => c.id === selection[0]) ?? null
      : null);

  const audioClip = isAudioClip(clip) ? clip : null;
  const videoOnly = !!clip && !audioClip;

  const contextClip =
    audioClip ?? (selection.length === 0 ? allClips.find(isAudioClip) ?? null : null);

  // Track resolution: pinned (explicit) → selected audio clip's track →
  // first audio track. A video-only clip does NOT contribute its (video)
  // track to the audio context.
  const track = resolveWorkspaceTrack(state, {
    trackId: selectedTrackId,
    clipTrackId: audioClip?.trackId ?? null,
  });

  return {
    track,
    trackId: track?.id ?? null,
    clip,
    audioClip,
    videoOnly,
    contextClip,
  };
}

/** Ordered audio tracks (sequence order). */
export function useOrderedAudioTracks(): Track[] {
  const tracks = useEngineSelector(selectOrderedTracks);
  return tracks.filter((t) => t.type === "audio" || t.group === "audio");
}
