# Edit-batch ownership — verification matrix

## Evidence levels

Source inspection and static checks are recorded in the [patch review](EDIT_BATCH_OWNERSHIP_PATCH_REVIEW.md). The scenarios below are proposed tests. No unit, integration or desktop runtime test was run for these candidates. Add tests only after authorization.

Use an isolated Store with project P, epoch E, revision R, audio revision A, undo stack U and redo stack D. Seed both stacks when testing failure, using an edit followed by undo. Capture project, both stack contents and depths, fence, audio revision, changed slices, notifications, cache invalidation calls and file hashes at each boundary. For native fenced rejection, the existing batch restores project and revision metadata. Legacy restoring cancel has different revision behavior.

For frontend tests record the full local project and both stacks before and after each controlled promise release. Use the existing injectable `createNativeContentRouter` and `createEditorBatchDispatcher` seams. Stub IPC with deferred promises as in [fenced-dispatch-contract.test.ts](../../apps/editor-ui/tests/fenced-dispatch-contract.test.ts). Use real `EngineStoreClass` instances for local history assertions. Mock the singleton only at the existing module boundary for the panel and tools. Run each scenario with no pending edits and with one unrelated edit released while the operation is paused.

## F1 and admission

| Initial state | Operation and injected condition | Native and frontend result | History, revision and receipt | Notification, cache, files and evidence |
| --- | --- | --- | --- | --- |
| P/E/R, U/D | Submit two valid commands with ID T and base E/R | Both native edits land. No local optimistic edit. | One native undo entry, redo cleared, one revision advance. Receipt committed, base E/R, result new fence. | One content publication as appropriate; record changed slices and cache invalidation. No file writes. Callback count 1. |
| Same committed T | Replay identical frozen commands and base | No second mutation. Return original receipt. | Stacks and fence unchanged. Callback count 1 for this invocation. | No new content event or cache rebuild. |
| Same T | Change payload or base, then submit or request bound status | Reject ID reuse. Never deliver old receipt for the changed request. | Project and stacks unchanged. No callback. | No event or file changes. |
| P/E/R | Command 1 succeeds, command 2 declines | Native restores P. Local remains P. | NoOp receipt, same fence and audio revision, U/D unchanged. | No content publication for rolled-back fenced batch. Callback count 1. |
| P/E/R | Advance revision before mailbox executes, or open a foreign legacy batch | Structured stateDiverged or batchInProgress. No mutation by T. | No receipt for T; no history change from T. Existing foreign state survives. | Callback count 0. Do not retry using a refreshed fence automatically. |
| P/E/R | Deliver committed reply, then make callback throw | One commit, one callback invocation. | One undo entry and original receipt. | No status lookup caused by callback exception. Record callback error. |
| P/E/R | Commit T, drop response, release bound status lookup | Recover matching committed receipt for T and base/payload. | One undo entry, one revision advance, callback count 1. | One content event, no duplicate invocation. |
| P/E/R | Time out before execution, or evict receipt or replace project before status lookup | Return unknown if no definitive native rejection or matching receipt. | No callback for unknown. Do not infer absence of commit from unknown lookup. | No automatic resend. Capture native state and event timeline. |
| Legacy A open | Submit fenced B then close A | B is rejected without joining A. | A retains its own history semantics. | Exercise both ordinary and single-fenced external paths separately before B1. |

## B2 Auto Cut

| Initial state | Controlled sequence | Native and frontend result | History, revision and receipt | Notification, cache, files and evidence |
| --- | --- | --- | --- | --- |
| Supported full-source 1:1 clip, U/D | Analyze, audition, submit valid cut, verify result fence and all pieces | Native creates expected pieces and links and moves permitted ripple clips. Frontend refreshes only if guard still holds. | One native entry, redo cleared. No TS entry. Committed receipt. A supplied-plan web helper has one local entry. The current browser analysis adapter is unsupported off-shell. | Check project change and audio revision, actual frame and sample positions. Source files unchanged. |
| Same | Pause measurement, change clip asset, trim, display, transform or metadata | Reject stale analysis before planning. | No cut history or receipt. Unrelated edit remains. | No cut event. Capture analysis input and current identity. |
| Same | Pause analysis or audition, replace project with same ID and new epoch | Reject by lifecycle binding or native fence. No stale cut. | New project history untouched by old operation. | Verify epoch, generation, queue ordering and notification owner. |
| Same | Pause between seeks, edit a linked clip, track, transition, keyframe, upload or ripple target | Reject before submission. | Preserve unrelated history and redo. No cut receipt. | Only seek notifications permitted. No file changes. |
| Same | Fail a seek or unmount/Escape during a wait | No later seek or cut after invalidation. | No cut entry or receipt. | Verify cancellation of panel work and no stale notification. |
| Same | Native rejects a command after earlier batch members; repeat with lost response and failed status lookup | No optimistic local cut. Known rejection or unknown is reported distinctly. | Rejection restores native P, R/A and U/D. Unknown may have committed and must not be replayed. No TS history entry. | Guarded refresh cannot overwrite a concurrent local edit. Record status lookup and project events. |
| Same | Commit, then advance native revision before readback | Report committedUnverified. | Original cut entry remains; later edit survives. | No automatic replay. Verify subsequent canonical refresh. |
| Same | Introduce an effect, keyframe, transition, matte, reverse, speed change, partial source or linked ripple target | Refuse unqualified cut. | No cut mutation, history or receipt. | Compare preserved asset, transform, metadata, keyframe and source data. |
| Web local P/U/D | Inject a decline after first local command or throw during dispatch | Reject the staged candidate before publication. Project remains P. | U/D unchanged, no native receipt. | Local rollback notification only. No files. Test end/undo/redo on success and a reentrant subscriber after publication. |

## B3 linked trim

| Initial state | Controlled sequence | Native and frontend result | History, revision and receipt | Notification, cache, files and evidence |
| --- | --- | --- | --- | --- |
| Video V and audio A linked, same display, distinct source trims | Resolve V, capture snapshot, trim with syncLinked true | Both display ranges match computed deltas. Only supplied primary source trim changes. Track, asset and link identities remain. | One native history entry and matching receipt; no TS entry. Undo/redo restores both. | Capture all group members, frame and audio at equivalent positions. Files unchanged. |
| Same | Resolve V, alter V before snapshot | Reject mismatched resolved target. | No trim entry or receipt. | No trim event. |
| Same | Pause after snapshot, relink/remove A or replace its asset | Fence rejects stale submission or current check rejects. | No trim entry; unrelated change survives. | Check native and frontend group membership. |
| Same | Commit, then advance revision or fail readback | committedUnverified, retryable false. | Commit remains in history. Do not submit again. | Tool result and agent transcript must retain status. |
| Same | Lose response and make bound lookup unavailable | unknown, retryable false. | Either commit or no commit is possible. No local history entry. | Inspect same transaction and current project before any new intent. |
| Web local | Decline companion after primary dispatch | Reject the staged group before publication. | U/D unchanged. | Assert no partial primary trim remains. |

## B6 and clipping rollback

| Initial state | Controlled sequence | Native and frontend result | History, revision and receipt | Notification, cache, files and evidence |
| --- | --- | --- | --- | --- |
| P/E/R/A, U/D, existing download | Hash fails before begin | Return error, no Store mutation. | R/A and U/D unchanged. No receipt. | No project event or cache invalidation. Input hash and file unchanged. |
| Same | Import fails before registration after begin | Cancel outer checkpoint, return error. | P restored, R and A each advance once on outer cancel. U/D unchanged. | Publish new revision and invalidate caches. Retain input. |
| Same | Inject failure after asset registration | Cancel outer checkpoint, remove partial project asset. | Same outer-cancel revision behavior. No history entry. | Publish rollback; existing download and shared files remain. |
| Same | Import succeeds, drop rejects target before its begin | Cancel outer checkpoint. | No clip or asset survives. U/D unchanged. | Publish rollback and invalidate. |
| Same | Drop mutates then fails with nested depth 2 | Inject at helper test seam after nested begin. Unwind nested then outer. | Restore P and U/D. Nested changed restore may add a revision before outer cancel. | Check depth returns to zero and event carries final revision. No file deletion. |
| Same | Helper closes its nested batch, then outer failure is injected | Cancel depth 1. | Restore P, no history entry. Outer cancel advances R/A. | Publish rollback, invalidate cache. |
| Same | Force unexpected outer close or cancellation progress failure | Report IMPORT_ROLLBACK_FAILED or invariant error. Stop cutover. | No guarantee of history repair after an improper outer close. Capture actual history and revision. | Invalidate cache, surface incident. Require owner quarantine and recovery before shipping. |
| Same | Successful import and drop | One asset and clip, no leaked batch. | One undo entry, redo cleared, revision advances on outer end. | Invalidate and publish. Original file retained. |
| Clipping import | First candidate succeeds, second fails or relationship validation fails | Restore the complete original project. | No partial history; account for cancellation revisions. | Publish rollback, invalidate relevant caches and preserve all source files. |

## Remaining gates

| Gate | Controlled sequence | Acceptance |
| --- | --- | --- |
| Project lifecycle and Save | Save A at R, edit to R+1, switch to B, complete A; repeat same-ID replacement and two writes to one path in reverse completion order. Crash during recovery overlap. | Save owner proves file content, dirty state, path, epoch, recovery and VCS metadata. Old completion cannot clean or overwrite newer state. Every hydration binds generation to native epoch. |
| Native direct writers | Pause each asynchronous import/probe, replace project, release worker. Exercise direct provenance writes, drop, clipboard, history and VCS paths. | Reject stale work under lock before mutation. Audit each entry against the [inventory](EDIT_BATCH_OWNERSHIP_FINAL_QUALIFICATION.md#native-mutation-inventory-and-admission). |
| Playback | Run play, seek, rate change, pause and residual-batch cancel with audio active. | Measure clock, native playhead, device sample and displayed frame at equivalent positions. No unexplained rewind or stall. |
| Preview | Drag effect, keyframe and mask, then Escape, unmount, cancel, overlap and switch. | Trace input, draft, native parameters, render execution, monitor/device output, commit and undo/redo on the same media, timestamp, dimensions, format, color space, scale and backend. |
| Task ownership | Pause after tool write, perform unrelated user edit, read in next tool, abort or switch. | Demonstrate read-after-write, chosen task undo/abort contract, preservation of unrelated edits and no legacy batch across await. |
| Generated IDs | Split linked clips, refer to a generated piece in the next command, repeat with duplicate descriptors and response loss. | Atomic command-indexed references or proven shared IDs. Exact replay returns the same mappings. Reject wrong kind and missing references without partial mutation. |

## Proposed executable tests

Place the following tests in the existing Rust test modules after authorization. They are not present in the checkout. The first belongs in `dispatch_fenced.rs` inside its tests module.

```rust
#[test]
fn batch_status_checks_base_and_payload() {
    use octavius_core::commands::set_project_name;
    let mut store = Store::new("original");
    let base = store.fence();
    let tx = Uuid::new_v4();
    let commands = vec![set_project_name("changed")];
    let receipt = store.dispatch_batch_fenced(tx, base, commands.clone()).unwrap();
    match store.batch_transaction_status(tx, base, &commands).unwrap() {
        ReceiptLookup::Found(found) => assert_eq!(found, receipt),
        other => panic!("unexpected lookup: {other:?}"),
    }
    assert!(matches!(store.batch_transaction_status(tx, base, &[set_project_name("other")]),
        Err(StoreError::IdReused)));
    assert!(matches!(store.batch_transaction_status(Uuid::new_v4(), base, &commands),
        Ok(ReceiptLookup::Unknown)));
    assert_eq!(store.project.name, "changed");
    assert_eq!(store.history.depth(), 1);
}
```

The second belongs in `timeline_ops/tests.rs` and uses its existing `seeded` and `drop_intent` fixtures. Add separate desktop integration faults around the import command to exercise the real outer cleanup path.

```rust
#[test]
fn browser_nested_drop_outer_cancel_restores() {
    let mut store = seeded();
    let before = store.snapshot();
    let undo = store.history.depth();
    let redo = store.history.redo_depth();
    let audio = store.audio_revision();
    store.begin_batch();
    let drop = commit_external_drop(&mut store, &drop_intent("video", 1000.0));
    assert!(drop.success);
    assert_eq!(store.batch_depth(), 1);
    store.cancel_batch(true);
    assert_eq!(store.project, before);
    assert_eq!(store.batch_depth(), 0);
    assert_eq!(store.history.depth(), undo);
    assert_eq!(store.history.redo_depth(), redo);
    assert_eq!(store.audio_revision(), audio + 1);
}
```

Add `apps/editor-ui/tests/edit-batch-ownership.test.ts` using the injected router. For each F1 row assert the exact IPC command, base, ID, payload and callback count. Use deferred promises to release a mailbox blocker before the request, and verify the originating fence is unchanged. In the response-loss case assert the status request includes the exact base and commands. For the B2/B3 rows exercise the actual exported helpers and tool execute functions against real Store fixtures, with controlled native responses and a scheduler for the 120 ms audition. Snapshot both history stacks through undo/redo behavior. A test-only adapter may expose stack depths. Do not replace reducer execution with a success stub.

After authorized implementation and addition of tests, run from the repository root

```powershell
cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-app --lib batch_status_checks_base_and_payload -- --test-threads=1
cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-app --lib browser_nested_drop_outer_cancel_restores -- --test-threads=1
cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-app --lib dispatch_fenced -- --test-threads=1
Push-Location apps/editor-ui
node --import tsx --test tests/edit-batch-ownership.test.ts
node --import tsx --test tests/fenced-dispatch-contract.test.ts tests/native-batch-contract.test.ts tests/project-switch-barrier.test.ts
pnpm exec tsc --noEmit --incremental false
Pop-Location
```

Build the supported desktop target with its owner-approved features after the source gates close. Record build configuration, exit status and logs. Run the actual monitor, playback, Save and recovery interleavings on supported hardware. Existing tests and static checks cannot substitute for this qualification.


## Proposed router test implementation

Place this in the new frontend test file after authorization. The test uses the real router with an injected native invocation. It does not prove Rust behavior or desktop IPC.

```typescript
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  createNativeContentRouter, NativeBatchNotCommitted,
  type NativeInvoke, type TransactionReceipt,
} from "../src/features/editor/bridge/native-content-driver";
import { setProjectName } from "../src/features/editor/engine/commands";

const base = { epoch: "epoch-a", revision: 7 };
const result = { epoch: "epoch-a", revision: 8 };
const id = "00000000-0000-4000-8000-000000000001";
const commands = [setProjectName("edited")];
function receipt(outcome: TransactionReceipt["outcome"]): TransactionReceipt {
  return { transaction: id, commandTag: "EDIT_GESTURE_BATCH",
    payloadDigest: 1, base, result: outcome === "committed" ? result : base, outcome };
}

for (const outcome of ["committed", "noOp", { rejected: { reason: "unsupported" } }] as const) {
  test("batch delivers one receipt: " + JSON.stringify(outcome), async () => {
    const r = receipt(outcome);
    let deliveries = 0;
    let seenReceipt: TransactionReceipt | undefined;
    const invoke: NativeInvoke = <T>(name: string, args?: Record<string, unknown>): Promise<T> => {
      assert.equal(name, "octavius_dispatch_batch_fenced");
      assert.deepEqual(args?.expectedFence, base);
      assert.equal(args?.transactionId, id);
      assert.deepEqual(args?.commands, commands);
      return Promise.resolve({ applied: outcome === "committed", fence: r.result, receipt: r } as T) as Promise<T>;
    };
    const router = createNativeContentRouter(invoke);
    const applied = await router.batchCommands!(commands, {
      transactionId: id, expectedFence: base,
      onReceipt: seen => { deliveries++; seenReceipt = seen; },
    });
    assert.equal(applied, outcome === "committed");
    assert.equal(deliveries, 1);
    assert.deepEqual(seenReceipt, r);
  });
}

test("lost reply uses bound status and never redelivers on callback error", async () => {
  const calls: string[] = [];
  const r = receipt("committed");
  let deliveries = 0;
  const invoke: NativeInvoke = <T>(name: string, args?: Record<string, unknown>): Promise<T> => {
    calls.push(name);
    if (name === "octavius_dispatch_batch_fenced") return Promise.reject<T>(new Error("timeout"));
    assert.equal(name, "octavius_transaction_status");
    assert.deepEqual(args, { transactionId: id, expectedFence: base, commands });
    return Promise.resolve({ found: r } as T) as Promise<T>;
  };
  const router = createNativeContentRouter(invoke);
  assert.equal(await router.batchCommands!(commands, {
    transactionId: id, expectedFence: base,
    onReceipt: () => { deliveries++; throw new Error("consumer failed"); },
  }), true);
  assert.equal(deliveries, 1);
  assert.deepEqual(calls, ["octavius_dispatch_batch_fenced", "octavius_transaction_status"]);
});

test("structured stale rejection has no callback", async () => {
  let deliveries = 0;
  const invoke: NativeInvoke = <T>(_name: string) =>
    Promise.reject({ code: "stateDiverged", message: "stale", retryable: true }) as Promise<T>;
  const router = createNativeContentRouter(invoke);
  await assert.rejects(router.batchCommands!(commands, {
    transactionId: id, expectedFence: base, onReceipt: () => { deliveries++; },
  }), NativeBatchNotCommitted);
  assert.equal(deliveries, 0);
});

test("unknown lookup never resubmits", async () => {
  const calls: string[] = [];
  let deliveries = 0;
  const invoke: NativeInvoke = <T>(name: string): Promise<T> => {
    calls.push(name);
    return name === "octavius_dispatch_batch_fenced"
      ? Promise.reject<T>(new Error("timeout")) : Promise.resolve("unknown" as T) as Promise<T>;
  };
  const router = createNativeContentRouter(invoke);
  await assert.rejects(router.batchCommands!(commands, {
    transactionId: id, expectedFence: base, onReceipt: () => { deliveries++; },
  }));
  assert.equal(deliveries, 0);
  assert.deepEqual(calls, ["octavius_dispatch_batch_fenced", "octavius_transaction_status"]);
});
```

Extend this test with the same-ID replay, changed-payload rejection, mailbox blocker and filtered-command rows above. For B2 and B3, use the actual tool execution and local Store, then inspect native history through the Rust fixture. Include the local future stack by undoing and redoing the seeded edit after each failure. A missing receipt must never be converted into a fresh submission.
