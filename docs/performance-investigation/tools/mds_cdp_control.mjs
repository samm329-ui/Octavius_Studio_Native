// Control the EXISTING Octavius MDS session through the WebView2 debugging
// port opened by docs/70_ULTIMATE_STRESS_TEST/tools/launch_tauri.bat.
// This file does not collect, buffer, analyze, or write diagnostics itself.
//
// Usage:
//   node docs/performance-investigation/tools/mds_cdp_control.mjs start
//   node docs/performance-investigation/tools/mds_cdp_control.mjs mark label "detail"
//   node docs/performance-investigation/tools/mds_cdp_control.mjs snapshot "reason"
//   node docs/performance-investigation/tools/mds_cdp_control.mjs status
//   node docs/performance-investigation/tools/mds_cdp_control.mjs stop
//
// Environment:
//   OCTAVIUS_CDP_BASE   default http://127.0.0.1:9222
//   OCTAVIUS_MDS_ROOT   default <repo>/docs/performance-investigation/mds-runtime-gate
//   OCTAVIUS_MDS_SCENARIO default audio-runtime-gate

import process from "node:process";
import path from "node:path";

const cdpBase = process.env.OCTAVIUS_CDP_BASE ?? "http://127.0.0.1:9222";
const mode = process.argv[2] ?? "status";
const rest = process.argv.slice(3);
const mdsRoot =
	process.env.OCTAVIUS_MDS_ROOT ??
	path.resolve("docs/performance-investigation/mds-runtime-gate");
const scenarioId = process.env.OCTAVIUS_MDS_SCENARIO ?? "audio-runtime-gate";

const targets = await fetch(`${cdpBase}/json`).then(async (response) => {
	if (!response.ok) throw new Error(`CDP target list failed: ${response.status}`);
	return response.json();
});
const page = targets.find(
	(target) =>
		target.type === "page" &&
		typeof target.webSocketDebuggerUrl === "string" &&
		!String(target.url).startsWith("devtools://"),
);
if (!page) throw new Error(`No WebView2 page target found at ${cdpBase}/json`);

const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
	socket.addEventListener("open", resolve, { once: true });
	socket.addEventListener("error", () => reject(new Error("CDP WebSocket failed")), {
		once: true,
	});
});
let nextId = 0;
const pending = new Map();
socket.addEventListener("message", (event) => {
	const message = JSON.parse(event.data);
	const waiter = pending.get(message.id);
	if (!waiter) return;
	pending.delete(message.id);
	if (message.error) waiter.reject(new Error(JSON.stringify(message.error)));
	else waiter.resolve(message.result);
});
function send(method, params) {
	const id = ++nextId;
	socket.send(JSON.stringify({ id, method, params }));
	return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}
async function invoke(command, args) {
	const expression = `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`;
	const result = await send("Runtime.evaluate", {
		expression,
		awaitPromise: true,
		returnByValue: true,
	});
	if (result.exceptionDetails) {
		throw new Error(
			result.exceptionDetails.exception?.description ??
				result.exceptionDetails.text ??
				"Tauri invocation failed",
		);
	}
	return result.result?.value;
}

let result;
if (mode === "start") {
	result = await invoke("octavius_mds_start", {
		outputRoot: mdsRoot,
		profile: process.env.OCTAVIUS_MDS_PROFILE ?? "active",
		scenarioId,
		autoIdleThrottle: false,
		captureVisualState: true,
	});
} else if (mode === "mark") {
	result = await invoke("octavius_mds_mark", {
		label: rest[0] ?? "manual-marker",
		detail: rest.slice(1).join(" ") || undefined,
	});
} else if (mode === "snapshot") {
	result = await invoke("octavius_mds_snapshot", {
		reason: rest[0] ?? "manual-snapshot",
	});
} else if (mode === "status") {
	result = await invoke("octavius_mds_status", {});
} else if (mode === "stop") {
	result = await invoke("octavius_mds_stop", {});
} else {
	throw new Error(`Unknown mode: ${mode}`);
}
console.log(JSON.stringify(result, null, 2));
socket.close();
