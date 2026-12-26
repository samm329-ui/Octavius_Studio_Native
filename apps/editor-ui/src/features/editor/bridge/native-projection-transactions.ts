import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "./project-switch";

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
}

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

	request(generation = this.deps.generation()): void {
		if (generation !== this.deps.generation() || this.deps.switching()) return;
		this.requestedGeneration = generation;
		this.pump();
	}

	private pump(): void {
		if (this.running || this.active.size || this.requestedGeneration === null) return;
		const generation = this.requestedGeneration;
		this.requestedGeneration = null;
		if (generation !== this.deps.generation() || this.deps.switching()) return;
		const draft = this.draftRevision;
		const current = () => generation === this.deps.generation() &&
			!this.deps.switching() && draft === this.draftRevision && this.active.size === 0;
		this.running = true;
		void (async () => {
			try {
				const value = await this.deps.read();
				if (value !== null && current()) await this.deps.apply(value, current);
				if (!current() && generation === this.deps.generation() && !this.deps.switching()) {
					this.requestedGeneration = generation;
				}
			} catch (error) {
				this.deps.report(error);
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

export const nativeProjectionTransactions = new ProjectionTransactions<Record<string, unknown>>({
	generation: getProjectSwitchGeneration,
	switching: isProjectSwitchInProgress,
	read: async () => {
		const { nativeContentRouter } = await import("./native-content-driver");
		// The mailbox barrier orders this read behind already queued native edits.
		const envelope = await nativeContentRouter.enqueuePersistence(
			() => nativeContentRouter.getProjectEnvelope?.() ?? Promise.resolve(null),
		);
		return envelope?.project ?? null;
	},
	apply: async (project, current) => {
		const { reconcileNativeProjection } = await import("./native-authority-hydrate");
		if (current()) reconcileNativeProjection(project, current);
	},
	report: (error) => console.error("[native-projection] reconciliation failed", error),
});
