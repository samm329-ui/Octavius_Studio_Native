/**
 * clip-time.test.ts — the keyframe creation boundary (GATE 3B.1).
 *
 * Audit authority: `N0_N13_FIDELITY_AUDIT.json`, N11
 * "Keyframe timestamp domain (clip-local vs timeline)" — severity **BLOCKER**:
 *
 * > Keyframes created from the native UI are timestamped in timeline ms instead
 * > of clip-local ms. This is the single most damaging N11 defect because it
 * > silently misplaces every user-created keyframe on any clip that does not
 * > start at 0.
 *
 * Required fix (verbatim): "Convert at the boundary: pass
 * `max(0, playhead_ms - clip.display.from)` into keyframe-add (mirroring
 * clip-time.ts:39-44) ... **Add a test that adds a keyframe to a clip with
 * display.from > 0 and asserts the stored time.**"
 *
 * Required test evidence (verbatim): "apps/desktop/tests/keyframe_panel.rs passes
 * a time value directly into the controller API, **bypassing the Slint call
 * site**, so the defect is invisible to the suite."
 *
 * That last line is the reason this file exists in this shape. The audit's
 * defect was invisible because the test skipped the call site. So this suite
 * tests the boundary *and* guards the call sites, rather than asserting the
 * helper in isolation.
 *
 * WHY THIS IS A CONTRACT, NOT A WEB BUG
 * -------------------------------------
 * `clip-time.ts` is the frozen reference's conversion point and the native
 * architecture reuses that same UI, so the conversion is the *shared* contract:
 * the UI emits clip-local ms and the native reducer stores it verbatim. Both
 * halves are pinned — this file for the producing side, and
 * `octavius-core/src/reducer.rs::keyframe_add_stores_the_clip_local_time_verbatim`
 * for the storing side. Neither half alone can catch a double conversion.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { engineStore } from "../src/features/editor/engine/engine-core";
import type { Clip } from "../src/features/editor/engine/engine-core";
import { setPlayhead } from "../src/features/editor/engine/commands";
import { getClipLocalTimeMs, getTimelineTimeMs } from "../src/features/editor/engine/clip-time";

const HERE = dirname(fileURLToPath(import.meta.url));

// ─── Fixtures ────────────────────────────────────────────────────────────────
//
// `clip-time.ts` reads the `engineStore` SINGLETON (not an injected store), so
// these tests must drive the singleton. Unique clip ids keep them
// order-independent within this file; node:test gives each file its own process,
// so there is no cross-file pollution.

let seq = 0;

/** Place a video clip starting at `from` ms. Returns the clip id. */
function seedClip(from: number, durationMs = 10_000): string {
  const id = `ct-clip-${(seq += 1)}`;
  const trackId = Object.keys(engineStore.getState().tracks)[0];
  assert.ok(trackId, "precondition: the empty project has at least one track");
  const clip: Clip = {
    id,
    type: "video",
    trackId,
    name: id,
    display: { from, to: from + durationMs },
    trim: { from: 0, to: durationMs },
    transform: {
      x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0,
      opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
    },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
  const project = engineStore.getState();
  engineStore.replaceProjection({ ...project, clips: { ...project.clips, [id]: clip } });
  return id;
}

/**
 * Point the timeline at a frame. Phase 3: the player element is unmounted,
 * so the store playhead (the native clock's mirror) is the time source.
 * The default sequence fps is 30.
 */
function setFrame(frame: number): void {
  engineStore.dispatch(setPlayhead((frame / 30) * 1000));
}

// ─── The conversion itself ───────────────────────────────────────────────────

test("getTimelineTimeMs derives timeline ms from the player frame at the sequence fps", () => {
  setFrame(45); // 45 / 30fps * 1000
  assert.equal(getTimelineTimeMs(), 1500);
});

test("getClipLocalTimeMs subtracts the clip start — the audit's required assertion", () => {
  // The audit's exact requirement: a clip with display.from > 0 must store the
  // clip-local time, not the timeline time. Playhead 1500 on a clip at 1000.
  setFrame(45); // 1500ms
  const clipId = seedClip(1000);
  assert.equal(
    getClipLocalTimeMs(clipId),
    500,
    "1500ms playhead on a clip starting at 1000ms must yield 500ms clip-local",
  );
});

test("negative control: the same playhead on a clip at 0 yields the timeline value", () => {
  // Without this the assertion above could pass on a helper that returned a
  // constant. The conversion must depend on the clip, not on the playhead alone.
  setFrame(45); // 1500ms
  const atZero = seedClip(0);
  assert.equal(getClipLocalTimeMs(atZero), 1500, "a clip at 0 has no offset to subtract");
});

test("two clips under the same playhead produce different clip-local times", () => {
  // The user-visible meaning of the whole item: keyframes on different clips
  // must not share a timestamp domain.
  setFrame(60); // 2000ms
  const a = seedClip(0);
  const b = seedClip(1500);
  assert.equal(getClipLocalTimeMs(a), 2000);
  assert.equal(getClipLocalTimeMs(b), 500);
});

test("a playhead before the clip start floors at 0 (Math.max, not a negative)", () => {
  setFrame(45); // 1500ms
  const later = seedClip(3000);
  assert.equal(
    getClipLocalTimeMs(later),
    0,
    "TS is Math.max(0, ...) — a negative keyframe time is not a valid domain value",
  );
});

test("an unknown clip id degrades to the timeline value (and the doc comment is wrong)", () => {
  // DISCREPANCY FOUND HERE, recorded not fixed: `clip-time.ts`'s doc comment says
  // "Returns 0 for unknown clips", but the code falls back to `clipStart = 0`
  // and therefore returns the *timeline* value. The comment is false; the
  // behaviour is what it is.
  //
  // This is pinned rather than corrected because (a) the case is unreachable —
  // a keyframe can only be created on a clip the user has selected, so `clipId`
  // is always real — and (b) editing a comment in frozen code is a web change
  // that needs an I.6 admission entry. What matters for the migration is that
  // BOTH sides agree, and they do: Rust's `keyframe_ops::clip_start_ms` also
  // falls back to 0, so `clip_local_time_ms(timeline, 0) == timeline`.
  setFrame(45); // 1500ms
  assert.equal(
    getClipLocalTimeMs("no-such-clip"),
    1500,
    "an unknown clip subtracts nothing, so the timeline value passes through — NOT 0 as the comment claims",
  );
});

test("a zero playhead yields 0 rather than throwing", () => {
  // Phase 3: there is no player element to be missing — the helper reads the
  // store playhead, which is always defined. Zero in, zero out.
  engineStore.dispatch(setPlayhead(0));
  assert.equal(getTimelineTimeMs(), 0);
  const clipId = seedClip(1000);
  assert.equal(getClipLocalTimeMs(clipId), 0);
});

// ---------------------------------------------------------------------------
// The call sites, pinned without editing them.
//
// The audit's own test evidence says the defect was invisible because the test
// "bypass[ed] the ... call site". A helper-level test alone would repeat that
// mistake: it would stay green while a creation site passed the raw playhead.
//
// So each `addKeyframe(...)` call is scanned as source text, and its THIRD
// argument (the time) must be either a direct `getClipLocalTimeMs(...)` call or
// an identifier the file binds from it. The scan is a pure function over source
// text so it is negatively testable on mutated copies — the frozen UI files are
// never modified to prove their guard fires.
// ---------------------------------------------------------------------------

const PANELS = join(HERE, "..", "src", "features", "editor", "panels");
const CREATION_SITES = [
  join(PANELS, "components", "effect-keyframe-control.tsx"),
  join(PANELS, "components", "transform-section.tsx"),
  join(PANELS, "effect-controls-panel.tsx"),
] as const;

/** Strip comments so prose can never be read as a call (the audit's own trap). */
function stripComments(text: string): string {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "))
    .replace(/(^|[^:])\/\/.*$/gm, "$1 ");
}

/** Split `addKeyframe(...)`'s argument list on top-level commas. */
function keyframeAddArgs(stmt: string): string[] {
  const inner = stmt.slice("addKeyframe(".length);
  const args: string[] = [];
  let depth = 0;
  let cur = "";
  for (const ch of inner) {
    if (ch === "(" || ch === "[" || ch === "{") depth += 1;
    else if (ch === ")" || ch === "]" || ch === "}") {
      if (depth === 0) break;
      depth -= 1;
    }
    if (ch === "," && depth === 0) {
      args.push(cur);
      cur = "";
      continue;
    }
    cur += ch;
  }
  args.push(cur);
  return args;
}

/** Throws unless every `addKeyframe` time argument is clip-local. */
function assertKeyframeCreatesUseClipLocal(fileName: string, rawCode: string): void {
  const code = stripComments(rawCode);
  const calls = [...code.matchAll(/\baddKeyframe\(/g)];
  if (calls.length === 0) {
    throw new Error(
      `${fileName}: no addKeyframe call sites found — renamed or moved? update this guard`,
    );
  }
  // Identifiers the file binds from the clip-local helper (e.g. playheadLocalMs).
  const clipLocalVars = new Set(
    [...code.matchAll(/(?:const|let|var)\s+(\w+)\s*=\s*getClipLocalTimeMs\(/g)].map((m) => m[1]),
  );
  for (const call of calls) {
    const start = call.index ?? 0;
    const semi = code.indexOf(";", start);
    const stmt = code.slice(start, semi === -1 ? code.length : semi);
    const time = (keyframeAddArgs(stmt)[2] ?? "").trim();
    const isDirect = time.includes("getClipLocalTimeMs(");
    const isBound = clipLocalVars.has(time);
    if (!isDirect && !isBound) {
      throw new Error(
        `${fileName}: an addKeyframe time argument is "${time}", which is not clip-local — ` +
          `the keyframe would be stamped in timeline ms (the 3B.1 BLOCKER)`,
      );
    }
  }
}

const REAL_SITES = CREATION_SITES.map((file) => ({
  file,
  name: file.slice(file.lastIndexOf("\\") + 1),
  code: readFileSync(file, "utf8"),
}));

test("every keyframe creation site passes a clip-local time (audit N11 call-site guard)", () => {
  for (const { name, code } of REAL_SITES) {
    assertKeyframeCreatesUseClipLocal(name, code);
  }
});

test("the call-site guard FIRES when a creation site passes a raw playhead", () => {
  // Negative control. Without it a guard that never throws is indistinguishable
  // from creation sites that genuinely convert.
  const { name, code } = REAL_SITES[0];
  const mutated = code.replace(/getClipLocalTimeMs\(/g, "rawPlayheadMs(");
  assert.notEqual(mutated, code, "precondition: the mutation actually changed the source");
  assert.throws(
    () => assertKeyframeCreatesUseClipLocal(name, mutated),
    /not clip-local/,
    "a creation site whose time is no longer the helper's result must be caught",
  );
});

test("the call-site guard FIRES when the clip-local binding is dropped", () => {
  // The other shape: the file computes `playheadLocalMs` from the helper, then
  // uses it. If that binding is changed to a raw playhead, the guard must fail
  // even though `getClipLocalTimeMs` is still imported.
  const { name, code } = REAL_SITES[1];
  const mutated = code.replace(
    /(const\s+playheadLocalMs\s*=\s*)getClipLocalTimeMs\([^)]*\)/,
    "$1engineStore.getState().playheadMs",
  );
  assert.notEqual(mutated, code, "precondition: the mutation actually changed the source");
  assert.throws(
    () => assertKeyframeCreatesUseClipLocal(name, mutated),
    /not clip-local/,
    "an unbound (non-clip-local) time identifier must be caught",
  );
});

test("a commented-out creation site is not a creation site (comments are stripped)", () => {
  // Prose is not a call. If comments were NOT stripped, the commented line below
  // would be scanned as a call whose time argument is the helper — the guard
  // would find a "valid" call site and pass, even though the file creates no
  // keyframe at all. So this case discriminates on comment stripping.
  const synthetic = [
    "function f() {",
    "  // addKeyframe(clipId, property, getClipLocalTimeMs(clipId), value)",
    "  doSomethingElse(clipId);",
    "}",
  ].join("\n");
  assert.throws(
    () => assertKeyframeCreatesUseClipLocal("synthetic.tsx", synthetic),
    /no addKeyframe call sites found/,
    "a commented-out addKeyframe must not count as a creation site",
  );
});

test("the call-site guard FIRES when a creation site is removed entirely", () => {
  // A rename or deletion must fail loudly rather than silently guard nothing.
  const { name, code } = REAL_SITES[0];
  const mutated = code.replace(/\baddKeyframe\(/g, "addKeyframeRenamed(");
  assert.notEqual(mutated, code, "precondition: the mutation actually changed the source");
  assert.throws(
    () => assertKeyframeCreatesUseClipLocal(name, mutated),
    /no addKeyframe call sites found/,
  );
});
