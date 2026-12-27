import { test } from "node:test";
import assert from "node:assert/strict";
import { withAgentTaskEnvelope, getActiveAgentTask } from "../src/features/editor/ai/runtime/agent-tasks";

test("unqualified agent operations cannot open or mutate a task batch", async () => {
  let calls = 0;
  const execute = async () => { calls++; return { ok: true }; };
  const wrapped = withAgentTaskEnvelope({
    remove_silence: { execute }, trim_clip: { execute },
  } as never) as unknown as Record<string, { execute: () => Promise<{ ok: boolean; verified: boolean }> }>;
  for (const name of ["remove_silence", "trim_clip"]) {
    const result = await wrapped[name].execute();
    assert.equal(result.ok, false);
    assert.equal(result.verified, false);
  }
  assert.equal(calls, 0);
  assert.equal(getActiveAgentTask(), null);
});
