import assert from "node:assert/strict";
import test from "node:test";
import { ProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";

function deferred<T>() {
	let resolve!: (value: T) => void;
	const promise = new Promise<T>((done) => { resolve = done; });
	return { promise, resolve };
}

const turn = () => new Promise<void>((resolve) => setImmediate(resolve));

test("independent targets survive cancellation and same-target drafts supersede", () => {
	const coordinator = new ProjectionTransactions<string>({
		generation: () => 0, switching: () => false, read: async () => null,
		apply: () => {}, report: (error) => { throw error; },
	});
	const first = coordinator.begin("clip:a", 4, "timeline");
	const independent = coordinator.begin("clip:b", 4, "timeline");
	assert.equal(coordinator.touch(first), true);
	assert.equal(coordinator.isLatest(independent), true);
	const replacement = coordinator.begin("clip:a", 4, "timeline");
	assert.equal(coordinator.touch(first), false);
	coordinator.cancel(first);
	coordinator.settle(first);
	assert.equal(coordinator.isLatest(replacement), true);
	assert.equal(coordinator.isLatest(independent), true);
	coordinator.settle(replacement);
	coordinator.settle(independent);
});

test("ripple supersedes overlapping timeline drafts and late receipts cannot apply a project", () => {
	const coordinator = new ProjectionTransactions<string>({
		generation: () => 0, switching: () => false, read: async () => null,
		apply: () => {}, report: (error) => { throw error; },
	});
	const old = coordinator.begin("clip:a", 10, "timeline");
	const oldCommit = coordinator.prepareCommit(old)!;
	const ripple = coordinator.begin("clip:b", 10, "timeline", true);
	const next = coordinator.begin("clip:c", 10, "timeline");
	assert.equal(coordinator.isLatest(ripple), false);
	assert.equal(coordinator.isLatest(old), false);
	const nextCommit = coordinator.prepareCommit(next)!;
	coordinator.recordReceipt(next, nextCommit, 12, true);
	coordinator.recordReceipt(old, "wrong identity", 99, true);
	assert.equal(old.acceptedRevision, null);
	coordinator.recordReceipt(old, oldCommit, 11, true);
	assert.equal(next.acceptedRevision, 12);
	assert.equal(coordinator.isLatest(next), true);
	coordinator.settle(next);
	coordinator.settle(old);
	coordinator.settle(ripple);
});

test("overlapping gestures and stale receipts reconcile only after the latest settles", async () => {
	let native = "initial";
	let mirror = "draft";
	const reads: string[] = [];
	const coordinator = new ProjectionTransactions<string>({
		generation: () => 0, switching: () => false,
		read: async () => { reads.push(native); return native; },
		apply: (value, current) => { if (current()) mirror = value; },
		report: (error) => { throw error; },
	});
	const older = coordinator.begin("clip:a", 10);
	const newer = coordinator.begin("clip:a", 10);
	assert.notEqual(older.id, newer.id);
	assert.ok(newer.draftRevision > older.draftRevision);
	native = "newer accepted";
	coordinator.settle(newer);
	coordinator.request(); // older declined or was cancelled
	await turn();
	assert.deepEqual(reads, []);
	coordinator.settle(older);
	coordinator.settle(older); // duplicate receipt is harmless
	await turn();
	assert.equal(mirror, "newer accepted");
	assert.deepEqual(reads, ["newer accepted"]);
});

test("a draft started during a read prevents stale hydration and forces a fresh read", async () => {
	const first = deferred<string>();
	let calls = 0;
	let native = "old";
	const applied: string[] = [];
	const coordinator = new ProjectionTransactions<string>({
		generation: () => 0, switching: () => false,
		read: () => ++calls === 1 ? first.promise : Promise.resolve(native),
		apply: (value, current) => { if (current()) applied.push(value); },
		report: (error) => { throw error; },
	});
	coordinator.request();
	const draft = coordinator.begin("independent:clip");
	first.resolve("old");
	await turn();
	assert.deepEqual(applied, []);
	native = "undo/redo accepted";
	coordinator.settle(draft);
	await turn();
	assert.deepEqual(applied, ["undo/redo accepted"]);
});

test("project replacement discards old reads and late receipts", async () => {
	let generation = 0;
	const read = deferred<string>();
	const applied: string[] = [];
	const coordinator = new ProjectionTransactions<string>({
		generation: () => generation, switching: () => false,
		read: () => read.promise,
		apply: (value) => { applied.push(value); },
		report: (error) => { throw error; },
	});
	const old = coordinator.begin("text:old");
	coordinator.settle(old);
	coordinator.request();
	generation++;
	coordinator.request(old.projectGeneration);
	read.resolve("old project");
	await turn();
	assert.deepEqual(applied, []);
});

test("a delayed apply checks the draft revision again after loading", async () => {
	const loading = deferred<void>();
	const applied: string[] = [];
	const coordinator = new ProjectionTransactions<string>({
		generation: () => 0, switching: () => false,
		read: async () => "canonical",
		apply: async (value, current) => {
			await loading.promise;
			if (current()) applied.push(value);
		},
		report: (error) => { throw error; },
	});
	coordinator.request();
	await turn();
	const draft = coordinator.begin("clip:b");
	loading.resolve();
	await turn();
	assert.deepEqual(applied, []);
	coordinator.settle(draft);
	await turn();
	assert.deepEqual(applied, ["canonical"]);
});
