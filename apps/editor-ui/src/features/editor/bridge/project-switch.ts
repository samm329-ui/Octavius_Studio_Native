/**
 * bridge/project-switch.ts
 *
 * TL-D14 / B7.2: the project-switch barrier.
 *
 * A project switch (File Open, native New, agent-snapshot restore) replaces
 * BOTH stores. Two things must hold across it:
 *
 *   1. Commands already accepted by the native command mailbox run BEFORE the
 *      switch IPC. The switch is enqueued on the same FIFO mailbox
 *      (`enqueuePersistence`), so an in-flight command can never interleave
 *      with the store replacement.
 *   2. Commands built against the OUTGOING project must never mutate the
 *      INCOMING one. Between "native store replaced" and "TS store hydrated"
 *      the UI still shows the old project, so a dispatch in that window would
 *      carry old intents into the new project. While a switch runs,
 *      `isProjectSwitchInProgress()` is true and the dispatch facade refuses
 *      new editor commands (they are refused, not queued: the UI re-renders
 *      from the incoming project when the switch lands).
 *
 * Usage (the transition MUST include the TS hydration):
 *
 *   await runProjectSwitch(async () => {
 *     const loaded = await nativePersistenceClient.loadProject(token);
 *     if (loaded) await hydrateFromNativeProject(loaded.project);
 *   });
 *
 * Belt and braces: `hydrateFromNativeProject` calls `fenceProjectSwitch`,
 * which advances the mailbox epoch and cancels anything a direct router
 * caller (bypassing the facade) enqueued during the window. An open undo
 * batch is safe too: `Store::replace_project` resets the Rust batch depth, so
 * a later batchEnd is a guarded no-op.
 */

let switchDepth = 0;
let switchGeneration = 0;
const switchListeners = new Set<() => void>();
const switchCompleteListeners = new Set<() => void>();
export function subscribeProjectSwitchComplete(listener: () => void) {
	switchCompleteListeners.add(listener);
	return () => { switchCompleteListeners.delete(listener); };
}
export function subscribeProjectSwitch(listener: () => void) {
	switchListeners.add(listener);
	return () => { switchListeners.delete(listener); };
}

/** Distinguishes pending work created before and after a project replacement. */
export function getProjectSwitchGeneration(): number {
	return switchGeneration;
}

/** True from the start of a project switch until its TS hydration completes. */
export function isProjectSwitchInProgress(): boolean {
	return switchDepth > 0;
}

/**
 * Run one project-switch transition with the dispatch barrier up.
 * Re-entrant (depth-counted); the barrier always clears, even on failure.
 */
export async function runProjectSwitch<T>(transition: () => Promise<T>): Promise<T> {
	switchGeneration += 1;
	switchDepth += 1;
	for (const listener of switchListeners) listener();
	try {
		return await transition();
	} finally {
		switchDepth -= 1;
		if (switchDepth === 0) for (const listener of switchCompleteListeners) listener();
	}
}
