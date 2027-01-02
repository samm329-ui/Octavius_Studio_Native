import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { createNativeContentRouter, type ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";
import type { EditorCommand, Project } from "../src/features/editor/engine/engine-core";

/** Runs the production command router against an isolated Rust Store. */
export async function withNativeTestStore(
  run: (store: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
    project: () => Promise<Project>;
    dispatch: (command: EditorCommand) => Promise<void>;
    tryDispatch: (command: EditorCommand) => Promise<boolean>;
  }) => Promise<void>,
): Promise<void> {
  const executable = process.env.OCTAVIUS_STORE_PROBE;
  if (!executable) throw new Error("OCTAVIUS_STORE_PROBE is required");
  const child = spawn(executable, [], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
  let stderr = "";
  child.stderr.setEncoding("utf8").on("data", (chunk: string) => { stderr += chunk; });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let queue: Promise<unknown> = Promise.resolve();
  const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    const operation = queue.then(async () => {
      child.stdin.write(JSON.stringify({ command, args }) + "\n");
      const line = await lines.next();
      if (line.done) throw new Error(`Store probe exited: ${stderr}`);
      const response = JSON.parse(line.value) as { ok?: T; error?: unknown };
      if (response.error) {
        if (process.env.OCTAVIUS_PROBE_DEBUG) console.error("[store-probe]", command, response.error, JSON.stringify(args));
        throw response.error;
      }
      return response.ok as T;
    });
    queue = operation.catch(() => {});
    return operation;
  };
  const router = createNativeContentRouter(invoke);
  const tryDispatch = async (command: EditorCommand) =>
    (await router.batchCommands!([command], { transactionId: crypto.randomUUID() })) === true;
  try {
    await run({
      invoke,
      project: async () => {
        const envelope = await invoke<ProjectEnvelope>("octavius_project_envelope");
        return envelope.project as unknown as Project;
      },
      dispatch: async (command) => {
        if (!(await tryDispatch(command))) throw new Error(`Native command rejected: ${command.type}`);
      },
      tryDispatch,
    });
  } finally {
    if (child.exitCode === null && child.signalCode === null) {
      const exited = once(child, "exit");
      child.stdin.end();
      await exited;
    }
  }
}
