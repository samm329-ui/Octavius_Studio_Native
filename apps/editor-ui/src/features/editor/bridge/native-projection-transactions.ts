import { getProjectSwitchGeneration, isProjectSwitchInProgress, subscribeProjectSwitch, subscribeProjectSwitchComplete } from "./project-switch";
import type { ProjectEnvelope, RevisionFence } from "./native-content-driver";

/** A local interaction identity. Native receipts remain authoritative. */
export interface ProjectionTransaction {
	readonly id: number;
	readonly target: string;
	readonly projectGeneration: number;
	readonly baseRevision: number | null;
	draftRevision: number;
	readonly scope?: string;
	readonly exclusive?: boolean;
	commitId: string | null;
	acceptedRevision: number | null;
	state: "draft" | "committing" | "accepted" | "declined" | "cancelled" | "superseded";
}

interface ProjectionDependencies<T> {
	read: () => Promise<T | null>;
	apply: (value: T, isCurrent: () => boolean) => Promise<void> | void;
	generation: () => number;
	switching: () => boolean;
	report: (error: unknown) => void;
	fence?: (value: T) => RevisionFence;
	readTimeoutMs?: number;
}

export type ProjectionStatus =
	| { status: "idle" }
	| { status: "pending"; committed?: RevisionFence; recovering?: boolean }
	| { status: "reconciled"; fence?: RevisionFence }
	| { status: "failed"; committed?: RevisionFence; reason: string };

/**
 * Reconciliation waits for all optimistic work to settle. A read or dynamic
 * import that races a newer draft can never replace that draft. Receipts never
 * supply a project to apply directly.
 */
export class ProjectionTransactions<T> {
	private sequence = 0;
	private draftRevision = 0;
	private active = new Map<number, ProjectionTransaction>();
	private latestByTarget = new Map<string, number>();
	private latestByScope = new Map<string, number>();
	private latestExclusive = new Map<string, number>();
	private requestedGeneration: number | null = null;
	private running = false;
	private requestVersion = 0;
	private requiredFence: RevisionFence | undefined;
	private status: ProjectionStatus = { status: "idle" };
	private recoveryRequired = false;
	private listeners = new Set<() => void>();

	getStatus = () => this.status;
	isEditingBlocked = () => this.recoveryRequired;
	subscribe = (listener: () => void) => {
		this.listeners.add(listener);
		return () => { this.listeners.delete(listener); };
	};
	private publish(status: ProjectionStatus) {
		this.status = status;
		for (const listener of this.listeners) listener();
	}
	private async readWithDeadline(): Promise<T | null> {
		let timer: ReturnType<typeof setTimeout> | undefined;
		try {
			return await Promise.race([
				this.deps.read(),
				new Promise<never>((_, reject) => {
					timer = setTimeout(() => reject(new Error("Native project projection timed out.")), this.deps.readTimeoutMs ?? 15_000);
				}),
			]);
		} finally { if (timer !== undefined) clearTimeout(timer); }
	}
	/** Retry only the projection read. No edit is dispatched. */
	retry() { this.request(); }
	/** Wait for the current projection only. A timeout never resubmits an edit. */
	waitForReconciled(timeoutMs = 20_000): Promise<boolean> {
		const generation = this.deps.generation();
		return new Promise(resolve => {
			const check = () => {
				if (generation !== this.deps.generation() || this.status.status === "failed" || this.status.status === "idle") finish(false);
				else if (this.status.status === "reconciled") finish(true);
			};
			const unsubscribe = this.subscribe(check);
			const timer = setTimeout(() => finish(false), timeoutMs);
			const finish = (value: boolean) => { clearTimeout(timer); unsubscribe(); resolve(value); };
			check();
		});
	}
	reset() {
		this.requestVersion++;
		this.requiredFence = undefined;
		this.recoveryRequired = false;
		this.requestedGeneration = null;
		this.active.clear();
		this.latestByTarget.clear();
		this.latestByScope.clear();
		this.latestExclusive.clear();
		this.publish({ status: "idle" });
	}

	beginProjectSwitch() {
		this.reset();
		this.recoveryRequired = true;
		this.publish({ status: "failed", reason: "Project switch has not completed." });
	}

	constructor(private readonly deps: ProjectionDependencies<T>) {}

	begin(target: string, baseRevision: number | null = null, scope?: string, exclusive = false): ProjectionTransaction {
		const transaction: ProjectionTransaction = {
			id: ++this.sequence, target, baseRevision,
			projectGeneration: this.deps.generation(),
			draftRevision: ++this.draftRevision, scope, exclusive,
			commitId: null, acceptedRevision: null, state: "draft",
		};
		this.active.set(transaction.id, transaction);
		this.latestByTarget.set(target, transaction.id);
		if (scope) {
			this.latestByScope.set(scope, transaction.id);
			if (exclusive) this.latestExclusive.set(scope, transaction.id);
		}
		return transaction;
	}

	prepareCommit(transaction: ProjectionTransaction): string | null {
		if (!this.isLatest(transaction)) {
			transaction.state = "superseded";
			return null;
		}
		transaction.commitId ??= crypto.randomUUID();
		transaction.state = "committing";
		return transaction.commitId;
	}

	touch(transaction: ProjectionTransaction): boolean {
		if (!this.isLatest(transaction) || transaction.state !== "draft") return false;
		transaction.draftRevision = ++this.draftRevision;
		return true;
	}

	recordReceipt(transaction: ProjectionTransaction, id: string, revision: number, accepted: boolean): void {
		if (transaction.commitId !== id) return;
		transaction.acceptedRevision = accepted ? revision : null;
		transaction.state = accepted ? "accepted" : "declined";
	}

	cancel(transaction: ProjectionTransaction): void {
		if (transaction.state === "draft") transaction.state = "cancelled";
	}

	/** A later interaction on the same entity supersedes an older draft. */
	isLatest(transaction: ProjectionTransaction): boolean {
		const scopeCurrent = !transaction.scope || (transaction.exclusive
			? this.latestByScope.get(transaction.scope) === transaction.id
			: (this.latestExclusive.get(transaction.scope) ?? 0) <= transaction.id);
		return scopeCurrent && transaction.projectGeneration === this.deps.generation() &&
			this.latestByTarget.get(transaction.target) === transaction.id &&
			this.active.get(transaction.id) === transaction;
	}

	settle(transaction: ProjectionTransaction): void {
		if (this.active.get(transaction.id) !== transaction) return;
		this.active.delete(transaction.id);
		if (![...this.active.values()].some((item) => item.target === transaction.target)) {
			this.latestByTarget.delete(transaction.target);
		}
		if (transaction.scope && ![...this.active.values()].some((item) => item.scope === transaction.scope)) {
			this.latestByScope.delete(transaction.scope);
			this.latestExclusive.delete(transaction.scope);
		}
		this.pump();
	}

	request(generation = this.deps.generation(), fence?: RevisionFence): void {
		if (generation !== this.deps.generation() || this.deps.switching()) return;
		if (fence && (!this.requiredFence || this.requiredFence.epoch !== fence.epoch ||
			fence.revision > this.requiredFence.revision)) this.requiredFence = { ...fence };
		this.requestVersion++;
		this.publish({ status: "pending", committed: this.requiredFence, recovering: this.recoveryRequired });
		this.requestedGeneration = generation;
		this.pump();
	}

	private pump(): void {
		if (this.running || this.active.size || this.requestedGeneration === null) return;
		const generation = this.requestedGeneration;
		this.requestedGeneration = null;
		if (generation !== this.deps.generation() || this.deps.switching()) return;
		const draft = this.draftRevision;
		const version = this.requestVersion;
		const required = this.requiredFence;
		const current = () => generation === this.deps.generation() &&
			!this.deps.switching() && draft === this.draftRevision && version === this.requestVersion && this.active.size === 0;
		this.running = true;
		void (async () => {
			try {
				const value = await this.readWithDeadline();
				if (value === null) throw new Error("Native project projection is unavailable.");
				const fence = this.deps.fence?.(value);
				if (current() && required && (!fence || fence.epoch !== required.epoch || fence.revision < required.revision))
					throw new Error("Native projection has not reached the committed revision.");
				if (current()) {
					await this.deps.apply(value, current);
					if (current()) {
						this.requiredFence = undefined;
						this.recoveryRequired = false;
						this.publish({ status: "reconciled", fence });
					}
				}
				if (!current() && generation === this.deps.generation() && !this.deps.switching()) {
					this.requestedGeneration = generation;
				}
			} catch (error) {
				if (current()) this.deps.report(error);
			if (current()) {
				this.recoveryRequired = true;
				this.publish({ status: "failed", committed: required,
					reason: error instanceof Error ? error.message : String(error) });
			}
				else if (generation === this.deps.generation() && !this.deps.switching()) this.requestedGeneration = generation;
			} finally {
				this.running = false;
				this.pump();
			}
		})();
	}
}

export function clipProjectionTarget(clip: { id: string; linkGroupId?: string | null }): string {
	return clip.linkGroupId ? `link:${clip.linkGroupId}` : `clip:${clip.id}`;
}

export const nativeProjectionTransactions = new ProjectionTransactions<ProjectEnvelope>({
	generation: getProjectSwitchGeneration,
	switching: isProjectSwitchInProgress,
	read: async () => {
		const { nativeContentRouter } = await import("./native-content-driver");
		// The mailbox barrier orders this read behind already queued native edits.
		const envelope = await nativeContentRouter.enqueuePersistence(
			() => nativeContentRouter.getProjectEnvelope?.() ?? Promise.resolve(null),
		);
		return envelope;
	},
	fence: envelope => envelope.fence,
	apply: async (envelope, current) => {
		const { reconcileNativeProjection } = await import("./native-authority-hydrate");
		if (current()) reconcileNativeProjection(envelope.project, current);
	},
	report: (error) => console.error("[native-projection] reconciliation failed", error),
});

subscribeProjectSwitch(() => nativeProjectionTransactions.beginProjectSwitch());
// A failed or interrupted switch may not have hydrated either store. Read
// native truth after the barrier drops before allowing edits to resume.
subscribeProjectSwitchComplete(() => {
	if (nativeProjectionTransactions.isEditingBlocked()) nativeProjectionTransactions.request();
});
