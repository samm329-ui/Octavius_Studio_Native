#!/usr/bin/env node
/**
 * upload-store-facade-gate.mjs — Target A permanent guard (Lock 1).
 *
 * Root cause of the black native preview: `addFileToTimeline` (and the
 * audio-split / paired-track paths it calls) dispatched `ADD_TRACK` /
 * `ADD_CLIP` straight to `engineStore`, bypassing the ONE dispatch facade
 * (Lock 1). The native reducer therefore never received the lane or the clip,
 * so Rust had nothing to render and every execution-proof surface read
 * `unreached`. A second, independent defect (the `AddTrack` wire shape) then
 * made even a correctly-routed lane reject — but the bypass is the one that
 * let the bug live undetected, and it is the one this gate pins.
 *
 * The fix routes those commands through `dispatchEditorCommands` /
 * `dispatchEditorCommand` (the facade), which applies locally first and mirrors
 * to Rust in the correct order inside one undo batch. This gate is the
 * tripwire that stops the bypass from silently returning:
 *
 *   1. `store/upload-store.ts` must NOT contain a bare
 *      `engineStore.dispatch(addTrack(` or `engineStore.dispatch(addClip(`
 *      on the timeline path. Re-introducing either is exactly the regression.
 *   2. The file MUST import and use the facade (`dispatchEditorCommand` /
 *      `dispatchEditorCommands`) for those commands, so the gesture still
 *      crosses the native boundary.
 *
 * Note: `engineStore.dispatch(...)` is still correct for media-library
 * commands (uploads, folders, assets, modal) — those are a separate routing
 * category and are deliberately NOT covered here.
 *
 * USAGE
 *   node verify/upload-store-facade-gate.mjs          # human report, exit 1 on fail
 *   node verify/upload-store-facade-gate.mjs --json
 */

import { readFileSync, existsSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(process.env.OCTAVIUS_ROOT ?? join(HERE, '..'));

// Every file that creates timeline content must route through the facade.
// `store/upload-store.ts` is the original Target A surface; the AI motion
// tools are the same bypass class (Phase 2): a TS-local motion-graphic clip
// is invisible to the native store, so Rust has nothing to render, undo,
// save or reopen.
// NOTE (2026-11-13): the motion-graphics tools module was removed entirely
// (feature was not necessary product surface — see KEYFRAME_PRESETS_GRAPHS_IMPLEMENTATION_REPORT).
const TARGETS = [
  {
    path:
      process.env.OCTAVIUS_UPLOAD_STORE ??
      join(ROOT, 'apps/editor-ui/src/store/upload-store.ts'),
    // Bare dispatches that mean "the lane/clip bypassed the facade". The
    // facade's local leg already performs the store dispatch, so a bare call
    // here is a double-apply AND a native no-op.
    forbidden: [
      /\bengineStore\.dispatch\(\s*addTrack\s*\(/,
      /\bengineStore\.dispatch\(\s*addClip\s*\(/,
    ],
    blame:
      'disperses a lane/clip command straight to engineStore ' +
      '(bare `engineStore.dispatch(addTrack/addClip(...))`) — this bypasses the ' +
      'ONE dispatch facade (Lock 1) and is the black-native-preview regression. ' +
      'Route it through dispatchEditorCommands instead.',
  },
];

// The facade must be present and used for the timeline commands.
const FACADE_IMPORT_RE =
  /dispatchEditorCommand(?:s)?\b/;

function run() {
  const failures = [];

  for (const target of TARGETS) {
    if (!existsSync(target.path)) {
      failures.push(`${target.path} not found`);
      continue;
    }
    const text = readFileSync(target.path, 'utf8');
    const rel = relativeSafe(ROOT, target.path);

    for (const re of target.forbidden) {
      const m = text.match(re);
      if (m) {
        const line = lineOf(text, m.index);
        failures.push(`${rel}:${line} ${target.blame}`);
      }
    }

    if (!FACADE_IMPORT_RE.test(text)) {
      failures.push(
        `${rel} does not reference the dispatch facade (dispatchEditorCommand(s)) — ` +
          `the timeline path must mirror lane/clip creation to Rust.`,
      );
    }
  }

  return {
    ok: failures.length === 0,
    failures,
    counts: { forbiddenMatches: 0 },
  };
}

function relativeSafe(root, file) {
  return file.replace(root, '').replace(/^[\\/]/, '').replace(/\\/g, '/');
}

function lineOf(text, index) {
  let line = 1;
  for (let i = 0; i < index && i < text.length; i += 1) if (text[i] === '\n') line += 1;
  return line;
}

const asJson = process.argv.includes('--json');
const result = run();
if (asJson) {
  console.log(JSON.stringify(result, null, 2));
} else {
  console.log('upload-store facade gate — Target A / Lock 1 tripwire');
  console.log('---------------------------------------------------------');
  if (result.ok) {
    console.log('PASS — the timeline path routes lane/clip through the facade.');
  } else {
    console.log(`FAIL — ${result.failures.length} problem(s):`);
    for (const f of result.failures) console.log(`  x ${f}`);
  }
}
process.exit(result.ok ? 0 : 1);
