# Export queue submission and retry

**Confirmed** `apps/editor-ui/src/features/editor/export-workspace/job-tracking.ts:52-66` stores locally queued settings and a timestamp. It does not store a project snapshot or identity. `use-export-workspace.ts:285-311` creates the entry without native submission, then starts it using the current `launchExport` closure. Native submission freezes the project at `commands/export.rs:1077-1081`.

This matches the source's explicitly deferred settings queue. The UI says “render with these settings” at `queue-panel.tsx:74`. It leaves project identity implicit. If the project changes between Queue and Start, the native job uses the project current at Start. Whether that matches the intended product contract needs a product decision. The existing native snapshot guarantee begins at submission.

**Defective** `startQueued` removes the local entry before awaiting `launchExport`. `launchExport` at lines 246-273 catches submission failure and sets an error without restoring the entry. A failed or missing job ID therefore leaves no queued item to retry. The Start control at `queue-panel.tsx:61-65` invokes this path.

## Mounted verification

The [mounted run](export-queue-mounted.log) uses the production workspace hook,
BottomBar and QueuePanel in headless Edge with a controllable native invoke
adapter. Queue then Start removes the entry while the request is pending.
Both a rejected request and a null job ID leave zero queued entries and show
the corresponding error. The submitted configuration matches the queued one.
The first incorrect boundary is local queue removal before acceptance.

Two calls to the same captured `startQueued` callback before React renders
again submit twice. The mock accepts two distinct IDs. This demonstrates
reentrant callback behavior, including the risk of duplicate jobs. It does
not establish that two ordinary pointer clicks can reach the same closure or
that the native exporter accepts duplicate work. Native submission, frozen
project identity, actual output and desktop presentation remain untested here.

Run `node docs/native-professional-qualification-2026-12-26/verify-export-queue-mounted.cjs`
from the repository root on the recorded Windows host.

**Recommendation** Retain the entry until native submission succeeds, or restore the same entry on failure. Prevent duplicate starts while submission is pending. Make the queued project policy explicit in the UI and attach a project identity if the product chooses to reject cross-project starts. Preserve the native snapshot boundary once the job is accepted.

Exercise rejected invoke, null job ID, double Start, cancellation and project replacement. Verify that a failed submission preserves settings and retry identity, and that a successfully accepted job remains associated with its frozen project.
