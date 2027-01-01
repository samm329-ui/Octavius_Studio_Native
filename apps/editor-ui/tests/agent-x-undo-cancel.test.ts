import assert from "node:assert/strict";
import { test } from "node:test";
import { __resetAgentRunForTests, beginRun, cancelRun, getRunTelemetry, isCurrentRun } from "../src/features/editor/ai/runtime/agent-run";

test("INVARIANT K: Stop ends the run and blocks every downstream gate", () => {
	__resetAgentRunForTests();
	const { generation } = beginRun();
	assert.equal(isCurrentRun(generation), true);
	cancelRun("user-stop");
	// No further provider call: telemetry is null, the documented "do not
	// transmit" signal for prepareStep and the vision drain.
	assert.equal(getRunTelemetry(), null);
	assert.equal(isCurrentRun(generation), false, "no further tool execution");
	__resetAgentRunForTests();
});
