/**
 * GATE 3A.2 — "one paste = ONE history entry" (shared contract, TS side).
 * Run with: node --import tsx --test tests/clipboard-batch-contract.test.ts
 *
 * WHY THIS FILE EXISTS
 * --------------------
 * `timeline.tsx::handlePaste` fans a clipboard of N clips out into N `addClip`
 * dispatches. It wraps them in `beginBatch()` / `endBatch("Paste clips")` so the
 * whole paste costs ONE undo step. That batching is load-bearing, not cosmetic:
 * `MAX_HISTORY = 10` in this store, so an unbatched paste of 10+ clips would
 * evict the ENTIRE undo stack in a single gesture. (Native caps at 120 — a
 * deliberate, recorded plan-over-TS upgrade — which is exactly why the entry
 * count is a *shared contract* rather than a local detail.)
 *
 * The ledger recorded this as "TS writes N entries, fix in both" — but the code
 * already batches on BOTH sides. So the premise was stale and the real gap was
 * that the contract was never PINNED. These tests pin it.
 *
 * HOW IT IS PINNED WITHOUT A DEPTH ACCESSOR
 * -----------------------------------------
 * `past`/`future` are private and only `canUndo`/`canRedo` are public. Rather
 * than add an accessor to the frozen engine, these tests use the *observable*
 * consequence, which is stronger anyway — it is the user-visible meaning of "one
 * entry":
 *
 *   marker edit → paste N clips → undo() ONCE
 *     · all N pasted clips gone  (so the paste wrote ≥ 1 entry)
 *     · the marker edit SURVIVES (so the paste wrote ≤ 1 entry)
 *
 * A paste that wrote 0 entries would have undone the marker instead; one that
 * wrote N would have left pasted clips behind. One assertion sequence therefore
 * distinguishes 0, 1, and N without touching private state.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { EngineStoreClass, createTrack } from "../src/features/editor/engine/engine-core";
import type { Clip } from "../src/features/editor/engine/engine-core";
import { addClip, addTrack } from "../src/features/editor/engine/commands";

const makeClip = (id: string, trackId: string): Clip =>
  ({
    id,
    type: "caption",
    trackId,
    name: "Caption",
    display: { from: 0, to: 2000 },
    trim: { from: 0, to: 2000 },
    transform: {
      x: 0,
      y: 0,
      scaleX: 1,
      scaleY: 1,
      rotate: 0,
      opacity: 1,
      flipX: false,
      flipY: false,
      anchorX: 0.5,
      anchorY: 0.5,
    },
    details: { text: "clip" },
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  }) as unknown as Clip;

/** A store with one track and one marker clip, so "did undo reach past the paste?" is observable. */
function seeded(): { store: EngineStoreClass; trackId: string; markerId: string } {
  const store = new EngineStoreClass();
  const track = createTrack("video");
  store.dispatch(addTrack(track));
  const markerId = "marker";
  store.dispatch(addClip(makeClip(markerId, track.id), track.id));
  return { store, trackId: track.id, markerId };
}

/** Mirror of `handlePaste`'s fan-out, minus the React wrapper. */
function pasteFanOut(store: EngineStoreClass, trackId: string, count: number): string[] {
  const ids: string[] = [];
  store.beginBatch();
  for (let i = 0; i < count; i += 1) {
    const id = `paste_${i}`;
    store.dispatch(addClip(makeClip(id, trackId), trackId));
    ids.push(id);
  }
  store.endBatch("Paste clips");
  return ids;
}

// ---------------------------------------------------------------------------

test("negative control: the SAME fan-out WITHOUT a batch writes N entries", () => {
  // This is what makes the tests above meaningful. If the assertions could not
  // tell a batched paste from an unbatched one, they would pass either way. Here
  // the identical fan-out runs unbatched, and the ONE-undo assertion must break
  // in the specific way that identifies N entries: only the last pasted clip
  // disappears, earlier ones survive, and the marker edit is never reached.
  const { store, trackId, markerId } = seeded();
  const pasted: string[] = [];
  for (let i = 0; i < 5; i += 1) {
    const id = `unbatched_${i}`;
    store.dispatch(addClip(makeClip(id, trackId), trackId));
    pasted.push(id);
  }

  store.undo();

  const survivors = pasted.filter((id) => store.getState().clips[id]);
  assert.equal(
    survivors.length,
    4,
    `unbatched: one undo should revert exactly one clip, leaving 4 (got ${survivors.length})`,
  );
  assert.ok(
    store.getState().clips[pasted[0]],
    "unbatched: the FIRST pasted clip must survive one undo — that is the contrast with the batched case",
  );
  assert.ok(store.getState().clips[markerId], "unbatched: undo never reaches the marker");
});

test("a paste of N clips costs exactly ONE history entry", () => {
  const { store, trackId, markerId } = seeded();
  const pasted = pasteFanOut(store, trackId, 5);

  assert.equal(pasted.length, 5, "precondition: the paste actually created 5 clips");
  assert.ok(store.canUndo, "precondition: the paste entered history");

  store.undo();

  // ≥ 1 entry: the whole paste is gone.
  for (const id of pasted) {
    assert.equal(store.getState().clips[id], undefined, `paste did not fully undo: ${id} survived`);
  }
  // ≤ 1 entry: undo stopped at the paste and did NOT reach the marker edit.
  assert.ok(
    store.getState().clips[markerId],
    "one undo reached past the paste — the paste wrote more than one history entry",
  );

  // And the marker edit is still the next thing undo takes.
  store.undo();
  assert.equal(store.getState().clips[markerId], undefined, "the marker edit should undo second");
});

test("a paste larger than MAX_HISTORY still costs ONE entry", () => {
  // MAX_HISTORY is 10. This is the case that makes batching load-bearing in the
  // web editor: unbatched, 12 clips would push 12 entries and evict the whole
  // undo stack. Batched, the stack survives intact.
  const { store, trackId, markerId } = seeded();
  const pasted = pasteFanOut(store, trackId, 12);

  store.undo();
  for (const id of pasted) {
    assert.equal(store.getState().clips[id], undefined, `paste did not fully undo: ${id}`);
  }
  assert.ok(
    store.getState().clips[markerId],
    "a 12-clip paste evicted earlier history — it was not batched into one entry",
  );
});

test("a paste of ONE clip also costs exactly one entry (no off-by-one at N=1)", () => {
  const { store, trackId, markerId } = seeded();
  const pasted = pasteFanOut(store, trackId, 1);
  store.undo();
  assert.equal(store.getState().clips[pasted[0]], undefined);
  assert.ok(store.getState().clips[markerId], "one undo must not reach past a single-clip paste");
});

test("nested batches collapse to ONE entry (a paste inside a gesture is absorbed)", () => {
  // The depth counter is what makes `paste_from_clipboard` safe to call from
  // inside another batch — e.g. a future paste-while-dragging path. If the inner
  // close pushed, the gesture would split into two undo steps.
  const { store, trackId, markerId } = seeded();
  const outerId = "outer_edit";

  store.beginBatch();
  store.dispatch(addClip(makeClip(outerId, trackId), trackId));
  const pasted = pasteFanOut(store, trackId, 3); // inner begin/end
  store.endBatch("Outer gesture");

  store.undo();
  assert.equal(store.getState().clips[outerId], undefined, "outer edit should undo");
  for (const id of pasted) {
    assert.equal(store.getState().clips[id], undefined, "the inner paste should undo with the outer edit");
  }
  assert.ok(store.getState().clips[markerId], "the collapsed pair must be ONE entry");
});

test("a batch that changes nothing pushes NO entry", () => {
  // Native returns early on an empty clipboard (`paste_empty_clipboard_is_noop`),
  // and TS returns before `beginBatch`. An empty batch must also be inert, or a
  // cancelled gesture would burn an undo step.
  const { store } = seeded();
  store.undo(); // drain the seed's entry
  store.undo();
  assert.equal(store.canUndo, false, "precondition: history drained");

  store.beginBatch();
  store.endBatch("Nothing happened");

  assert.equal(store.canUndo, false, "an unchanged batch must not create an undo entry");
});

test("cancelBatch pushes NO entry and rolls state back", () => {
  // Note the shape: this must NOT drain history by undoing first, because undo
  // also reverts the seed state — leaving nothing meaningful to roll back to, so
  // the test would pass on an empty→empty transition and prove nothing. Instead
  // it checks the two things separately: state is restored, and the *next* undo
  // still reaches the seed edit (i.e. the cancelled edit was never recorded).
  const { store, trackId, markerId } = seeded();
  assert.ok(store.getState().clips[markerId], "precondition: seed clip exists");

  store.beginBatch();
  const before = store.captureForBatch();
  store.dispatch(addClip(makeClip("cancelled", trackId), trackId));
  assert.ok(store.getState().clips["cancelled"], "precondition: the edit landed");
  store.cancelBatch(before);

  assert.equal(store.getState().clips["cancelled"], undefined, "cancelBatch must roll back");
  assert.ok(store.getState().clips[markerId], "rollback must restore the pre-batch state");

  // If cancelBatch had pushed an entry, this undo would revert the cancelled
  // edit (a no-op) and the marker would survive. It reaches the seed addClip.
  store.undo();
  assert.equal(
    store.getState().clips[markerId],
    undefined,
    "undo reached the seed edit, so cancelBatch pushed no entry",
  );
});

// ---------------------------------------------------------------------------
// Structural guard — the CALL SITE, not just the mechanism.
//
// The tests above prove `beginBatch`/`endBatch` produce one entry. They cannot
// prove `handlePaste` still USES it: dropping the batch from the component would
// leave every test above green while the web editor silently regressed. Since
// I.6 freezes `timeline.tsx`, the call site is guarded by reading it rather than
// by refactoring it (extracting the fan-out would be a 4th admitted web change).
//
// The scan is a pure function over source text so the guard itself is
// negatively testable: the frozen file is never modified to prove the guard
// fires, only mutated copies of its text are.
// ---------------------------------------------------------------------------

const HERE = dirname(fileURLToPath(import.meta.url));
const TIMELINE = join(HERE, "..", "src", "features", "editor", "timeline", "timeline.tsx");

function stripComments(text: string): string {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "))
    .replace(/(^|[^:])\/\/.*$/gm, "$1 ");
}

/** Verify command construction and the single local/native batch boundary. */
function assertPasteFanOutIsBatched(code: string): void {
  const start = code.indexOf("const handlePaste");
  const end = code.indexOf("const handleCut", start);
  if (start < 0 || end < 0) throw new Error("paste handler not found");
  const handler = code.slice(start, end);
  if (/engineStore\.dispatch\s*\(/.test(handler)) throw new Error("paste bypasses the facade");
  const add = handler.indexOf("addClip(");
  const push = handler.indexOf("nativeCmds.push(cmd)");
  const begin = handler.indexOf("engineStore.beginBatch()");
  const dispatch = handler.indexOf("dispatchEditorCommands(nativeCmds)");
  const close = handler.indexOf('engineStore.endBatch("Paste clips")');
  if (!(add >= 0 && push > add && begin > push && dispatch > begin && close > dispatch))
    throw new Error("paste must construct commands and dispatch them once inside the local batch");
  if ((handler.match(/dispatchEditorCommands\(/g) ?? []).length !== 1)
    throw new Error("paste must submit one native batch");
  if (!handler.includes("engineStore.cancelBatch(before)"))
    throw new Error("paste must restore the synchronous local batch on failure");
  if (/nativeContentRouter\.batch(?:Begin|Cancel|End)\(/.test(handler))
    throw new Error("paste must not use a shared native batch");
}

const REAL_TIMELINE = stripComments(readFileSync(TIMELINE, "utf8"));

test("paste submits one atomic native batch with a labelled local undo entry", () => {
  assertPasteFanOutIsBatched(REAL_TIMELINE);
});

test("paste guard detects escaped writes and missing boundaries", () => {
  for (const replacement of [
    'engineStore.dispatch(addClip(escapedClip, tid));\n    const handlePaste',
    'const handlePaste',
  ]) {
    const changed = REAL_TIMELINE.replace("const handlePaste", replacement);
    if (replacement.includes("dispatch")) {
      // Put the escaped write inside the handler, where the guard can inspect it.
      const inside = REAL_TIMELINE.replace("const handlePaste = useCallback(() => {",
        "const handlePaste = useCallback(() => {\n engineStore.dispatch(addClip(escapedClip, tid));");
      assert.throws(() => assertPasteFanOutIsBatched(inside), /bypasses the facade/);
    } else {
      const missing = changed.replace("dispatchEditorCommands(nativeCmds)", "undefined");
      assert.throws(() => assertPasteFanOutIsBatched(missing), /dispatch them once/);
    }
  }
});

test("a commented-out paste dispatch cannot satisfy the guard", () => {
  const commented = REAL_TIMELINE.replace("dispatchEditorCommands(nativeCmds)",
    "/* dispatchEditorCommands(nativeCmds) */ undefined");
  assert.throws(() => assertPasteFanOutIsBatched(stripComments(commented)), /dispatch them once/);
});

test("paste guard rejects missing local boundaries and shared native batches", () => {
  for (const [original, replacement, error] of [
    ["engineStore.beginBatch()", "undefined", /local batch/],
    ['engineStore.endBatch("Paste clips")', "undefined", /local batch/],
    ["engineStore.cancelBatch(before)", "undefined", /restore/],
    ["dispatchEditorCommands(nativeCmds)", "nativeContentRouter.batchBegin()", /local batch/],
  ] as const) {
    const changed = REAL_TIMELINE.replace(original, replacement);
    assert.notEqual(changed, REAL_TIMELINE);
    assert.throws(() => assertPasteFanOutIsBatched(changed), error);
  }
  const shared = REAL_TIMELINE.replace("engineStore.beginBatch()",
    "nativeContentRouter.batchBegin(); engineStore.beginBatch()");
  assert.throws(() => assertPasteFanOutIsBatched(shared), /shared native batch/);
});
