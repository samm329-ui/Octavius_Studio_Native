# Animation panels qualification

This is the initial source audit of Keyframes, Curve and Transitions. It covers the current working tree and does not establish desktop or export qualification. The audit uses implementation callers and handlers as evidence. Test files are listed as candidates for verification and were not executed for this audit.

- [Architecture and panel behavior](architecture.md)
- [Connection matrix](connection-matrix.md)
- [Control inventory](panel-inventory.md)
- [Risks and verification](qualification.md)
- [Connection qualification and graph](CONNECTION_QUALIFICATION.md)
- [Detailed connection register](connection-register.md)
- [Command and event payloads](connection-wire-contracts.md)
- [Breaking-point register](connection-failures.md)
- [Executed connection evidence](connection-evidence.md)

Baseline observed on branch `production-readiness`, HEAD `eae75f6bd`. The working tree contains extensive pre-existing changes. Results describe the files as read and may change as other work proceeds. Timeline and native Preview implementation are outside this audit's modification scope.

The audit has been reconciled with the [native-only Preview status](../PREVIEW/PREVIEW_NATIVE_ONLY_STATUS.md) and the current committed audio-parameter route. The older connection-map reports may describe superseded presentation behavior. The [qualification findings](qualification.md) distinguish the Rust sampler discrepancy from a proven rendering defect.

The newer connection pass records focused automated results in [connection evidence](connection-evidence.md). The original audit's test list remains a historical candidate list.
