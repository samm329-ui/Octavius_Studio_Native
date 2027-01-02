import type { EditorCommand } from "../engine/engine-core";
import type { RevisionFence } from "./native-content-driver";

type Commands = readonly EditorCommand[];
interface SessionDeps {
  begin: () => Promise<string | null>;
  send: (commands: Commands, scopeId: string) => Promise<boolean | null>;
  finish: (scopeId: string, commit: boolean) => Promise<RevisionFence | null>;
  reconcile: (fence?: RevisionFence) => void;
  tick: () => void;
  active: (value: boolean) => void;
  report: (error: unknown) => void;
}
interface Pending {
  commands: Commands;
  resolve: (value: boolean | null) => void;
}
interface Session {
  ready?: Promise<string | null>;
  pending?: Pending;
  pumping?: Promise<void>;
  closing?: Promise<void>;
  cancelled: boolean;
  failed: boolean;
  key?: string;
  lastAccepted?: string;
  error?: unknown;
}

// Each slider has at most one native request in flight and one latest value
// waiting. The native scope owns the undo entry and guarded cancellation.
export function createTextSliderSessions(deps: SessionDeps) {
  let current: Session | undefined;
  let previous: Promise<void> = Promise.resolve();
  const keyFor = (commands: Commands) => JSON.stringify(commands.map((command) => {
    const p = (command as { payload?: Record<string, any> }).payload ?? {};
    return [command.type, p.clipId, p.edit?.kind, Object.keys(p.edit?.patch ?? p.transform ?? {}).sort()];
  }));
  const pump = (session: Session) => {
    if (session.pumping) return;
    const work = async () => {
      const scope = await session.ready;
      if (!scope) session.failed = true;
      while (session.pending) {
        const item = session.pending;
        session.pending = undefined;
        if (!scope || session.cancelled || session.failed) { item.resolve(false); continue; }
        try {
          const value = JSON.stringify(item.commands);
          if (value === session.lastAccepted) { item.resolve(true); continue; }
          const result = await deps.send(item.commands, scope);
          if (result !== true) session.failed = true;
          else { session.lastAccepted = value; deps.tick(); }
          item.resolve(result);
        } catch (error) {
          session.failed = true;
          session.error = error;
          item.resolve(false);
        }
      }
    };
    session.pumping = work().catch(error => {
      session.failed = true;
      session.pending?.resolve(false);
      session.pending = undefined;
      session.error = error;
    }).finally(() => {
      session.pumping = undefined;
      if (session.pending) pump(session);
    });
  };
  return {
    begin() {
      if (current && !current.closing) return;
      const session: Session = { cancelled: false, failed: false };
      current = session;
      deps.active(true);
    },
    offer(commands: Commands): Promise<boolean | null> | undefined {
      const session = current;
      if (!session || !commands.length) return undefined;
      const key = keyFor(commands);
      if (session.key && session.key !== key) return undefined;
      if (session.closing) return Promise.resolve(false);
      session.key = key;
      session.ready ??= previous.then(() => session.cancelled ? null : deps.begin())
        .catch(error => { session.error = error; return null; });
      return new Promise(resolve => {
        session.pending?.resolve(false);
        session.pending = { commands, resolve };
        pump(session);
      });
    },
    finish(cancel = false): Promise<void> {
      const session = current;
      if (!session) return previous;
      if (session.closing) return session.closing;
      session.cancelled = cancel;
      if (cancel) { session.pending?.resolve(false); session.pending = undefined; }
      session.closing = (async () => {
        while (session.pumping) await session.pumping;
        if (!session.ready) return;
        const scope = await session.ready;
        if (!scope) session.failed = true;
        if (session.failed && !session.cancelled) {
          deps.report(session.error ?? new Error("Native text adjustment was declined."));
        }
        if (scope) {
          try {
            const fence = await deps.finish(scope, !session.cancelled && !session.failed);
            deps.reconcile(fence ?? undefined);
          } catch (error) {
            // A foreign revision can prevent rollback. Refresh canonical state.
            deps.report(error);
            deps.reconcile();
          }
        }
      })().finally(() => {
        if (current === session) { current = undefined; deps.active(false); }
      });
      previous = session.closing;
      return session.closing;
    },
  };
}
