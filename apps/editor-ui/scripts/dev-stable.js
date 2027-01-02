#!/usr/bin/env node
/**
 * dev-stable.js — Hardened wrapper around `next dev`.
 *
 * Why this exists:
 *   - Next.js 16 defaults to Turbopack, which has known issues where an
 *     unhandled error inside the file watcher / HMR pipeline calls
 *     `process.exit(1)` and silently kills the dev server. This makes the
 *     dev server appear to "auto-close" at random times.
 *   - This wrapper:
 *       1. Disables Next.js telemetry to reduce noisy background work.
 *       2. Raises the Node.js heap size to avoid OOM kills on large projects.
 *       3. Auto-restarts the dev server if it crashes (the actual fix).
 *       4. Backs off if the server crashes too quickly in a row
 *          (5 quick crashes -> give up and show the real error).
 *       5. Forwards SIGINT / SIGTERM so Ctrl+C cleanly stops the child.
 *
 * Usage:
 *   node scripts/dev-stable.js         # uses webpack (most stable)
 *   node scripts/dev-stable.js turbo   # uses Turbopack (faster, less stable)
 */
"use strict";

const { spawn, execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const mode = (process.argv[2] || "webpack").toLowerCase();
const useTurbo = mode === "turbo" || mode === "turbopack";

// Settings that reduce the chance of a crash.
//   NEXT_TELEMETRY_DISABLED stops background telemetry POSTs that can race
//     with the dev server on slow networks.
//   NODE_OPTIONS heap cap: this host has ~8GB total with very little free
//     physical memory. A 4GB V8 cap let the dev server commit past available
//     RAM and die with "Committing semi space failed"; 1536MB makes V8 collect
//     earlier and keeps the dev server inside the machine's real headroom.
process.env.NEXT_TELEMETRY_DISABLED = "1";
process.env.NODE_OPTIONS = [
  process.env.NODE_OPTIONS,
  "--max-old-space-size=1536",
]
  .filter(Boolean)
  .join(" ");

// Crash-loop detection: if the server restarts too many times in 30s, we
// stop trying and surface the error so the user can read it.
// Stop quickly instead of cycling forever on an out-of-memory dev server.
const MAX_RESTARTS_IN_WINDOW = 2;
const RESTART_WINDOW_MS = 20_000;
const restartTimestamps = [];

let child = null;
let stopping = false;
let childStartedAt = 0;

const DEV_LOCK = path.join(__dirname, "..", ".next", "dev", "lock");

function isPidAlive(pid) {
  if (!Number.isFinite(pid) || pid <= 0) return false;
  try {
    if (process.platform === "win32") {
      const out = execFileSync(
        "tasklist",
        ["/FI", `PID eq ${pid}`, "/NH"],
        { encoding: "utf8", windowsHide: true, stdio: ["ignore", "pipe", "ignore"] },
      );
      return out.includes(String(pid));
    }
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

function lockPid() {
  try {
    const text = fs.readFileSync(DEV_LOCK, "utf8");
    const json = JSON.parse(text);
    if (Number.isFinite(json.pid)) return json.pid;
  } catch {
    // Older/plain lock formats: fall back to the first decimal in the file.
  }
  try {
    const match = fs.readFileSync(DEV_LOCK, "utf8").match(/\d+/);
    return match ? Number(match[0]) : null;
  } catch {
    return null;
  }
}

function clearStaleLock() {
  const pid = lockPid();
  if (pid !== null && !isPidAlive(pid)) {
    try {
      fs.unlinkSync(DEV_LOCK);
      console.log(`[dev-stable] removed stale Next.js dev lock (PID ${pid})`);
    } catch {}
  }
}

// An orphaned dev-stable survives when its parent (tauri dev / pnpm dev) is
// force-killed. Its child then holds port 3001 and .next/dev/lock, and every
// later `tauri dev` falls into the "another next dev server is already
// running" restart loop. Watch the parent and tear our child down with it.
function watchParent() {
  const parent = process.ppid;
  if (!parent || parent <= 1) return;
  const timer = setInterval(() => {
    if (stopping) {
      clearInterval(timer);
      return;
    }
    if (!isPidAlive(parent)) {
      console.log("[dev-stable] parent exited; stopping dev server to free the port/lock");
      shutdown("parent-exit");
      clearInterval(timer);
    }
  }, 2000);
  timer.unref();
}

function buildArgs() {
  // Keep the Next development server aligned with Tauri's devUrl.
  const args = ["dev", "--port", "3001"];
  if (useTurbo) {
    args.push("--turbopack");
  } else {
    args.push("--webpack");
  }
  return args;
}

function startChild() {
  clearStaleLock();
  const args = buildArgs();
  const cmd = path.join(__dirname, "..", "node_modules", "next", "dist", "bin", "next");
  console.log(`\n[dev-stable] starting: next ${args.join(" ")}\n`);

  childStartedAt = Date.now();
  child = spawn(process.execPath, [cmd, ...args], {
    stdio: "inherit",
    env: process.env,
    // detached:false on purpose: we want the child to share signals with us.
  });

  child.on("exit", (code, signal) => {
    child = null;
    // If the server exited almost immediately while another live Next dev
    // server owns the lock/port, do NOT restart: that is the restart loop.
    const existing = lockPid();
    if (Date.now() - childStartedAt < 3000 && existing !== null && isPidAlive(existing)) {
      console.log(
        `\n[dev-stable] an existing Next dev server is already running (PID ${existing}).\n` +
          `Not restarting. Stop it first if you want this session to own port 3001.\n`,
      );
      process.exit(0);
      return;
    }
    if (stopping) {
      console.log(`[dev-stable] child stopped (code=${code} signal=${signal})`);
      process.exit(code ?? 0);
      return;
    }

    const now = Date.now();
    restartTimestamps.push(now);
    // Drop timestamps outside the window.
    while (
      restartTimestamps.length > 0 &&
      now - restartTimestamps[0] > RESTART_WINDOW_MS
    ) {
      restartTimestamps.shift();
    }

    if (restartTimestamps.length > MAX_RESTARTS_IN_WINDOW) {
      console.error(
        `\n[dev-stable] Dev server crashed ${MAX_RESTARTS_IN_WINDOW} times within ${RESTART_WINDOW_MS / 1000}s.\n` +
          `Last exit code=${code} signal=${signal}.\n` +
          `This usually points to a real bug in the app or a Turbopack/Webpack\n` +
          `issue that auto-restart cannot recover from. Please share the\n` +
          `full error output above when reporting this issue.\n`
      );
      process.exit(code ?? 1);
      return;
    }

    // Quick backoff: 1s, 2s, 3s, ... capped at 5s.
    const delay = Math.min(5_000, 1_000 * restartTimestamps.length);
    console.warn(
      `[dev-stable] Dev server exited (code=${code} signal=${signal}). Restarting in ${delay}ms...`
    );
    setTimeout(() => {
      if (!stopping) startChild();
    }, delay);
  });

  child.on("error", (err) => {
    console.error("[dev-stable] failed to spawn child:", err);
  });
}

function shutdown(signal) {
  if (stopping) return;
  stopping = true;
  console.log(`\n[dev-stable] received ${signal}, shutting down children...`);
  if (child) {
    try { child.kill(signal); } catch {}
  }
  // Force-exit after 5s in case children are stuck.
  setTimeout(() => process.exit(0), 5_000).unref();
}

process.on("SIGINT", () => shutdown("SIGINT"));
process.on("SIGTERM", () => shutdown("SIGTERM"));
// On Windows, the parent might receive SIGHUP when the terminal closes.
process.on("SIGHUP", () => shutdown("SIGHUP"));

clearStaleLock();
watchParent();
startChild();
