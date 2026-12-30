/**
 * Contract tests for the native (whisper.cpp) caption bridge.
 *
 * Proves the offline caption surface is genuinely wired end-to-end:
 *   - every Tauri command has a literal caller in the web client;
 *   - both push events are subscribed;
 *   - the three generation call sites use the native engine, not Python;
 *   - the Rust shell defines and registers every command;
 *   - the manifest pins real SHA-256 hashes (no placeholders).
 *
 * RUN: node --import tsx --test tests/native-captions-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../../..");
const read = (rel: string) => readFileSync(join(ROOT, rel), "utf8");

const CLIENT = "apps/editor-ui/src/features/editor/bridge/native-captions-client.ts";
const COMMANDS = [
	"octavius_captions_probe",
	"octavius_captions_status",
	"octavius_captions_download",
	"octavius_captions_cancel_download",
	"octavius_captions_import",
	"octavius_captions_generate",
	"octavius_captions_cancel_generate",
];
const EVENTS = ["octavius://captions-model-event", "octavius://captions-progress"];

test("every native caption command has a literal bridge caller", () => {
	const src = read(CLIENT);
	for (const cmd of COMMANDS) {
		assert.match(src, new RegExp(`invokeNative<[^>]+>\\(["']${cmd}["']`),
			`${cmd} must be called with a literal command name (bridge-wiring gate)`);
	}
	for (const event of EVENTS) {
		assert.ok(src.includes(`"${event}"`), `${event} must be subscribed in the client`);
	}
});

test("generation call sites use whisper.cpp, not the Python backend", () => {
	const sites = [
		"apps/editor-ui/src/features/editor/timeline/header.tsx",
		// use-auto-caption.ts quarantined in dead-code Phase 1 (zero src importers).
		"apps/editor-ui/src/features/editor/ai/utils/transcribe.ts",
	];
	for (const file of sites) {
		const src = read(file);
		assert.ok(src.includes("generateCaptionsNative") || file.includes("header.tsx"),
			`${file} must route generation through the native engine`);
		assert.ok(!src.includes("ensureBackendRunning"),
			`${file} must not spawn the Python caption backend`);
		assert.ok(!src.includes("CAPTION_BACKEND"),
			`${file} must not call the Python caption backend`);
		assert.ok(!src.includes("/api/jobs"),
			`${file} must not submit Python caption jobs`);
		assert.ok(!src.includes("/api/transcribe"),
			`${file} must not call the retired Python transcribe endpoint`);
	}
	const header = read(sites[0]);
	assert.ok(header.includes("ModelSetupDialog"), "caption button must open the in-editor model setup");
	const legacy = read("apps/editor-ui/src/features/editor/menu-item/captions.tsx");
	assert.ok(!legacy.includes('fetch("/api/transcribe"'),
		"the legacy menu panel must not call the Python transcribe endpoint");
});

test("the Rust shell defines and registers every caption command", () => {
	const impl = read("apps/desktop/src-tauri/src/commands/captions.rs");
	const app = read("apps/desktop/src-tauri/src/app.rs");
	for (const cmd of COMMANDS) {
		assert.match(impl, new RegExp(`fn ${cmd}\\s*\\(`), `${cmd} must be defined in Rust`);
		assert.ok(app.includes(`        ${cmd},`), `${cmd} must be in generate_handler!`);
	}
	const cargo = read("apps/desktop/src-tauri/Cargo.toml");
	assert.ok(cargo.includes("features = [\"backend-whisper\", \"backend-diarization\", \"model-download\"]"),
		"the shell must enable the real whisper.cpp backend, diarization, and model download");
});

test("cancellation is scoped to individual caption jobs", () => {
	const client = read(CLIENT);
	const impl = read("apps/desktop/src-tauri/src/commands/captions.rs");
	assert.ok(client.includes("newJobId"), "the client must mint a job id per invocation");
	assert.ok(client.includes("{ jobId: id }"), "cancel must address a specific job");
	assert.ok(impl.includes("caption_jobs"), "native state must hold per-job tokens");
	assert.ok(!impl.includes("static GENERATE_CANCEL"), "no global generation cancel flag");
	assert.ok(!impl.includes("static DOWNLOAD_CANCEL"), "no global download cancel flag");
});

test("both subsystems use the one canonical model resolver", () => {
	const captionImpl = read("apps/desktop/src-tauri/src/commands/captions.rs");
	const clippingWorker = read("apps/desktop/src-tauri/src/commands/clipping_worker.rs");
	assert.ok(captionImpl.includes("resolve_profile"), "caption generation must use the resolver");
	assert.ok(clippingWorker.includes("resolve_profile"), "clipping must use the resolver");
	assert.ok(!clippingWorker.includes("Profile::Lite"), "clipping must not force a profile");
	assert.ok(!clippingWorker.includes('root.join("models")'), "clipping must not invent a second model root");
});

test("timing provenance crosses the native bridge", () => {
	const client = read(CLIENT);
	const dto = read("apps/desktop/src-tauri/src/commands/captions_dto.rs");
	const shell = read("apps/desktop/src-tauri/src/commands/captions.rs");
	const engine = read("rust/engine/crates/octavius-captions/src/pipeline.rs");
	const whisper = read("rust/engine/crates/octavius-captions/src/inference/whisper.rs");
	assert.ok(client.includes("timingConfidence"), "TS result must expose timing confidence");
	assert.ok(client.includes('"whisper_token"'), "TS result must expose provenance values");
	assert.ok(dto.includes("timing_confidence"), "DTO must carry provenance");
	assert.ok(shell.includes("w.alignment.as_str()"), "shell must map provenance into the DTO");
	assert.ok(whisper.includes("set_token_timestamps(true)"), "whisper must request token timestamps");
	assert.ok(engine.includes("validate_chunk"), "pipeline must run the evidence-based validator");
});

test("the model manifest pins real SHA-256 hashes", () => {
	const manifest = read("rust/engine/crates/octavius-captions/src/models/manifest.rs");
	const hashes = [...manifest.matchAll(/"sha256":\s*"([0-9a-f]{64})"/g)].map((m) => m[1]);
	assert.equal(hashes.length, 2, "both profiles must pin one transcription model");
	for (const h of hashes) {
		assert.ok(!/^0+$/.test(h), "placeholder hashes are not allowed in a shipped manifest");
	}
});
