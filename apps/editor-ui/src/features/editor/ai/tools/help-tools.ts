import { tool, zodSchema } from "ai";
import { z } from "zod";
import { requiresApproval } from "./approval-policy";

/**
 * Editor teaching layer — lets the agent answer "what is X / how do I Y /
 * where do I find Z" in crisp beginner language, grounded in THIS editor's
 * real surface (panels, menus, tools) instead of generic NLE lore.
 */

interface Topic {
  id: string;
  keywords: string[];
  what: string;
  how: string[];
  where: string;
  tools?: string[];
}

const TOPICS: Topic[] = [
  {
    id: "tracks",
    keywords: ["track", "v1", "v2", "a1", "s1", "layer", "lane"],
    what: "Tracks are horizontal layers that stack content over time. V tracks hold video, A tracks hold audio, S tracks hold subtitles/captions, T tracks hold text. Higher V tracks play ON TOP of lower ones — that's how you overlay logos or picture-in-picture.",
    how: [
      "Ask me: 'add a video track', 'add two audio tracks', 'delete V2', 'move V1 above V2'.",
      "You can also right-click the timeline or use Sequence > Add Track.",
    ],
    where: "Left edge of the timeline — each row is a track with mute (M), lock, and hide controls.",
    tools: ["add_track", "add_tracks", "insert_track", "reorder_track", "delete_track", "update_track"],
  },
  {
    id: "clips",
    keywords: ["clip", "trim", "cut", "split", "move", "delete", "ripple"],
    what: "A clip is a piece of media (video/audio/image/text) placed on a track at a time range. Trimming shortens what part of the source shows; splitting cuts one clip into two at the playhead; ripple delete removes a clip AND closes the gap.",
    how: [
      "Ask me: 'split this clip at 10s', 'trim the last clip to 5 seconds', 'delete the clip on V1 after the playhead and close the gap', 'move the interview clip to the start'.",
      "Manual: drag clip edges to trim, scissors icon (or Ctrl+B) to split.",
    ],
    where: "Timeline — clips are the colored blocks on tracks.",
    tools: ["split_clip", "trim_clip", "move_clip", "delete_clip", "ripple_delete", "duplicate_clip"],
  },
  {
    id: "effects",
    keywords: ["effect", "filter", "blur", "brightness", "contrast", "saturation", "sharpen", "vignette", "tint", "sepia"],
    what: "Effects change how a clip LOOKS: blur, brightness/contrast, color tweaks, sharpen, stylize looks. They stack on a clip's effect list and can be edited, toggled, reordered, or removed at any time (non-destructive).",
    how: [
      "Ask me: 'blur the background clip', 'make the last clip black and white', 'add sharpening to V1 clips', 'list effects' to see all 18.",
      "Manual: drag an effect card from the Effects panel onto a clip, or right-click > apply.",
    ],
    where: "Effects panel (left side tabs) — grouped by category. Applied effects appear in Effect Controls when the clip is selected.",
    tools: ["apply_effect", "update_effect", "remove_effect", "get_available_effects"],
  },
  {
    id: "transitions",
    keywords: ["transition", "fade", "dissolve", "wipe", "slide", "crossfade"],
    what: "Transitions blend the END of one clip into the START of the next (dissolve, wipe, slide...) — or fade from/to black at a clip's edges. There are 104 kinds. They live between two adjacent clips on the same track.",
    how: [
      "Ask me: 'add a cross dissolve between clip 1 and 2', 'fade to black at the end', 'make the transition 1 second long', 'list transitions' to browse all.",
      "Manual: drag a transition from the Transitions panel between two clips.",
    ],
    where: "Transitions panel. Applied transitions are editable in Effect Controls / the transition browser.",
    tools: ["apply_transition", "update_transition", "remove_transition", "list_transitions"],
  },
  {
    id: "captions",
    keywords: ["caption", "subtitle", "transcribe", "srt", "captions", "words"],
    what: "Captions are timed text on the S track, one clip per caption group. You can generate them automatically from a video's speech, or write them manually. Each word can be styled individually (color, highlight).",
    how: [
      "Ask me: 'generate captions for this video', 'add a caption saying Hello World from 5s to 8s', 'make the caption text bigger', 'change caption color to yellow'.",
      "Manual: Auto Caption button above the timeline, or edit in the Subtitle panel.",
    ],
    where: "Subtitle panel (right side) for editing; S track on the timeline for timing.",
    tools: ["transcribe_media", "add_caption", "update_caption"],
  },
  {
    id: "text",
    keywords: ["text", "title", "font", "headline", "lower third"],
    what: "Text clips are titles/headings placed on T tracks — fully styleable: font, size, color, weight, spacing, gradient, background box, stroke, shadow, glow, and animations.",
    how: [
      "Ask me: 'add a title saying SALE 50% for 3 seconds', 'make the title red and bigger', 'use a bold font for the headline'.",
      "Manual: Graphics & Titles menu or the T track; edit in the text properties panel.",
    ],
    where: "T tracks on the timeline; Text panel for styling.",
    tools: ["add_text", "update_text"],
  },
  {
    id: "color-grading",
    keywords: ["color", "grading", "lumetri", "temperature", "exposure", "wheels", "curves", "lutc", "cinematic look"],
    what: "Color grading adjusts the mood/look of footage: temperature (warm/cool), exposure, contrast, color wheels (shadows/midtones/highlights tinting), saturation. This editor has a full DaVinci-style Color workspace.",
    how: [
      "Ask me: 'make this clip warmer', 'give it a cinematic teal-orange look', 'lift the shadows', 'reset the grade on this clip'.",
      "Manual: Window > Workspace > Color (full workspace with scopes and wheels).",
    ],
    where: "Color workspace (Window menu) or ask me — I apply the same Lumetri grading engine.",
    tools: ["apply_color_grading", "update_color_grading", "reset_color_grading", "toggle_color_grading", "get_color_grading"],
  },
  {
    id: "keyframes",
    keywords: ["keyframe", "animation", "animate", "ramp", "fade in", "zoom in over time", "motion"],
    what: "Keyframes animate ANY property over time: set a value at time A, another at time B, and the editor interpolates between them. That's how you do a slow zoom-in, a fade, or a volume ramp.",
    how: [
      "Ask me: 'slowly zoom in on this clip from 100% to 130% over 5 seconds', 'fade the volume out at the end', 'animate opacity from 0 to 1 in the first second'.",
      "Manual: Effect Controls panel — diamond buttons next to animatable properties.",
    ],
    where: "Keyframe panel / Effect Controls diamonds.",
    tools: ["set_keyframe", "remove_keyframe", "get_keyframes", "clear_clip_keyframes"],
  },
  {
    id: "markers",
    keywords: ["marker", "bookmark", "note", "flag"],
    what: "Markers are colored bookmarks on the timeline ruler — they don't change media, they just mark moments (beats, fixes needed, chapter starts).",
    how: [
      "Ask me: 'add a marker here called beat drop', 'jump to the next marker', 'list markers', 'clear all markers'.",
      "Manual: M key or Markers menu.",
    ],
    where: "Timeline ruler.",
    tools: ["add_marker", "update_marker", "remove_marker", "list_markers", "goto_next_marker", "goto_previous_marker"],
  },
  {
    id: "media",
    keywords: ["media", "import", "upload", "file", "folder", "asset", "project panel"],
    what: "The media bin holds everything you import: videos, audio, images — organized into folders. From there clips are dragged onto the timeline (or ask me to place them).",
    how: [
      "Ask me: 'import my files' (a picker opens), 'move the MP4s into a Videos folder', 'add the interview file to the timeline at 0'.",
      "Manual: drag files in, or Ctrl+I.",
    ],
    where: "Project panel (top left).",
    tools: ["import_media", "add_to_timeline", "create_folder", "move_media_to_folder", "rename_asset", "remove_media"],
  },
  {
    id: "audio",
    keywords: ["audio", "volume", "mute", "fade out audio", "silence", "loud", "quiet"],
    what: "Audio lives on A tracks. You can adjust a clip's volume (0-200%), fade in/out, mute tracks, extract audio from video, and auto-remove silent parts.",
    how: [
      "Ask me: 'set the volume of the last clip to 150%', 'remove the silent parts of this clip', 'mute A1', 'analyze silence'.",
      "Manual: Effect Controls > volume; Auto Cut Silence via right-click.",
    ],
    where: "A tracks + Effect Controls.",
    tools: ["update_clip_properties", "analyze_silence", "remove_silence", "update_track", "link_clips", "unlink_clips"],
  },
  {
    id: "export",
    keywords: ["export", "render", "save video", "mp4", "premiere", "resolve"],
    what: "Export turns your timeline into a finished MP4 — or into a Premiere Pro / DaVinci Resolve package if you want to continue editing elsewhere.",
    how: [
      "Ask me: 'export the video', 'send this project to Premiere Pro'.",
      "Manual: File > Export > Media, or File > Export > Octavius to Premiere/Resolve.",
    ],
    where: "File menu > Export.",
    tools: ["export_video", "export_connector_package"],
  },
  {
    id: "undo",
    keywords: ["undo", "redo", "mistake", "revert", "history"],
    what: "Every edit you or I make is undoable. Nothing is ever lost until you export.",
    how: ["Ask me: 'undo', 'redo', or press Ctrl+Z / Ctrl+Shift+Z yourself."],
    where: "Edit menu.",
    tools: ["undo", "redo"],
  },
  {
    id: "selection",
    keywords: ["select", "selection", "all clips", "selected"],
    what: "Selections let you act on many clips at once. You can select everything, one track's clips, or reference clips in natural language ('the last three clips on V1').",
    how: ["Ask me: 'select all clips on V1', 'deselect', or just describe what to act on — I resolve it."],
    where: "Timeline.",
    tools: ["select_clip", "select_all", "select_track"],
  },
];

function findTopics(query: string): Topic[] {
  const q = query.toLowerCase();
  const scored = TOPICS.map((t) => {
    let score = 0;
    for (const kw of t.keywords) {
      if (q.includes(kw)) score += kw.length;
    }
    return { t, score };
  }).filter((x) => x.score > 0);
  scored.sort((a, b) => b.score - a.score);
  return scored.slice(0, 3).map((x) => x.t);
}

export function buildHelpTools() {
  return {
    explain_editor: tool({
      description:
        "Teaching tool for beginners: explain what an editing concept IS, HOW to use it (both by chatting with the agent and manually), and WHERE to find it in the UI. Use this whenever the user asks 'what is X', 'how do I use Y', 'where is Z', or seems unsure what the editor can do. Topics: tracks, clips, effects, transitions, captions, text, color-grading, keyframes, markers, media, audio, export, undo, selection. ALSO use proactively: when the user asks what you can do, summarize your capabilities.",
      inputSchema: zodSchema(
        z.object({
          topic: z.string().min(1).describe("The concept to explain, e.g. 'keyframes' or 'transitions'. Free text; matched against the topic index."),
        }),
      ),
      needsApproval: requiresApproval("explain_editor"),
      execute: async ({ topic }) => {
        const matches = findTopics(topic);
        if (!matches.length) {
          return {
            ok: true,
            found: false,
            guidance:
              `No dedicated topic matched "${topic}". Available topics: ${TOPICS.map((t) => t.id).join(", ")}. ` +
              "If the user asked about a specific object in their project, use get_project_summary or search_clips instead, then answer conversationally.",
          };
        }
        return {
          ok: true,
          found: true,
          topics: matches.map((t) => ({
            id: t.id,
            what: t.what,
            howToUse: t.how,
            whereInUi: t.where,
            agentCommands: t.tools ?? [],
          })),
          styleHint:
            "Present this to the user in 3-6 short lines max: what it is, one concrete example command they can say to you, where it lives in the UI. Plain language, no jargon without explanation.",
        };
      },
    }),
  };
}
