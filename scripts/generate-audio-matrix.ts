// Generates docs/system_INFO/AUDIO_IMPLEMENTATION_MATRIX.md from the two
// sources of truth: the TS effect registry (data/audio-effects) and the
// native rack's supported/live-safe kind lists (rust/export/crates/audio).
import { readFileSync, writeFileSync } from "node:fs";
import { AUDIO_EFFECTS, isAudioEffectChainable } from "../apps/editor-ui/src/features/editor/data/audio-effects";

// Source paths are repo-root relative; normalize cwd so the script works from
// apps/editor-ui or the repo root.
const repoRoot = process.cwd().endsWith("apps\\editor-ui") || process.cwd().endsWith("apps/editor-ui")
	? process.cwd() + "/../.."
	: process.cwd();
const fromRoot = (rel: string) => repoRoot.replace(/\\/g, "/") + "/" + rel;

const builder = readFileSync(fromRoot("rust/export/crates/audio/src/rack/builder.rs"), "utf8");

function extractKinds(fnName: string): string[] {
	const start = builder.indexOf(`fn ${fnName}`);
	if (start < 0) throw new Error(`${fnName} not found`);
	const next = builder.indexOf("\n}", start);
	const body = builder.slice(start, next);
	return [...body.matchAll(/"([a-z0-9-]+)"/g)].map((m) => m[1]);
}

const supported = extractKinds("is_supported_kind");
const liveSafe = extractKinds("is_live_safe_kind");

const graphModule = readFileSync(fromRoot("apps/editor-ui/src/features/editor/panels/components/effect-visualization.ts"), "utf8");
const hasGraph = (kind: string) => graphModule.includes(`"${kind}"`);

let md = `# Audio Effect Implementation Matrix

Generated ${new Date().toISOString().slice(0, 10)} by scripts/generate-audio-matrix.ts — do not edit by hand; rerun the script.

Sources:
- TS registry: \`apps/editor-ui/src/features/editor/data/audio-effects\` (${AUDIO_EFFECTS.length} defs)
- Native rack: \`rust/export/crates/audio/src/rack/builder.rs\` (\`is_supported_kind\` = ${supported.length}, \`is_live_safe_kind\` = ${liveSafe.length})
- Card graphs: \`apps/editor-ui/src/features/editor/panels/components/effect-visualization.ts\`

| Effect | kind | Category | Impl | Status | Phase | Chainable | Native rack | Live (128f) | Card graph |
|---|---|---|---|---|---|---|---|---|---|
`;

for (const def of AUDIO_EFFECTS) {
	const chainable = isAudioEffectChainable(def.kind);
	md +=
		`| ${def.name} | \`${def.kind}\` | ${def.category} | ${def.implementation} | ${def.status} | ${def.phase} ` +
		`| ${chainable ? "yes" : "NO"} | ${supported.includes(def.kind) ? "yes" : "MISSING"} ` +
		`| ${liveSafe.includes(def.kind) ? "yes" : "whole-buffer"} | ${hasGraph(def.kind) ? "yes" : "—"} |\n`;
}

const chainableMissing = AUDIO_EFFECTS
	.filter((d) => isAudioEffectChainable(d.kind) && !supported.includes(d.kind))
	.map((d) => d.kind);
const nativeOnly = supported.filter((k) => !AUDIO_EFFECTS.some((d) => d.kind === k));

md += `\n## Findings\n\n`;
md += `- Production-chainable TS defs missing from the native rack: **${chainableMissing.length ? chainableMissing.join(", ") : "none"}**\n`;
md += `- Native-supported kinds with no TS def: **${nativeOnly.length ? nativeOnly.join(", ") : "none"}**\n`;
md += `- Analysis tools (\`loudness-meter\`, \`spectrum-analyzer\`) and \`time-stretch\` are intentionally not chain-inserts (analysis panels / clip transform) — excluded from the rack by design.\n`;
md += `- Per-stage signal-level verification lives in \`rust/export/crates/audio/tests/rack_pipeline_test.rs\`; determinism/export verification in the preflight export-capability parity tests.\n`;

writeFileSync(fromRoot("docs/system_INFO/AUDIO_IMPLEMENTATION_MATRIX.md"), md);
console.log("written docs/system_INFO/AUDIO_IMPLEMENTATION_MATRIX.md");
console.log("chainable missing from native:", chainableMissing);
console.log("native-only:", nativeOnly);
