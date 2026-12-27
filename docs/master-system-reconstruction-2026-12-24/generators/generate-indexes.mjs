#!/usr/bin/env node
/**
 * Derive the machine-readable deliverables from the master model:
 *  - traceability-index.json : node/edge id -> evidence
 *  - coverage-matrix.json    : source areas -> regions -> explicit evidence
 *  - technology-map.json     : technology node -> integration sites
 */
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const data = (f) => JSON.parse(readFileSync(join(here, "..", "data", f), "utf8"));
const model = data("system-model.json");
const inventory = data("file-inventory.json");

const regionById = new Map(model.regions.map((r) => [r.id, r]));

// ---- traceability index -------------------------------------------------
const traceability = {
  generatedAt: model.meta.generatedAt,
  head: model.meta.head,
  nodes: {},
  edges: {},
};
for (const n of model.nodes) {
  traceability.nodes[n.id] = {
    label: n.label,
    region: n.region,
    kind: n.kind,
    status: n.status,
    evidence: n.evidence,
    detail: n.detail,
  };
}
model.edges.forEach((e, i) => {
  traceability.edges[`${e.from}->${e.to}#${i}`] = {
    from: e.from,
    to: e.to,
    type: e.type,
    status: e.status,
    evidence: e.evidence,
    label: e.label,
  };
});

// ---- coverage matrix ----------------------------------------------------
const CODE_EXT = /\.(rs|ts|tsx|js|mjs|cjs|jsx|py|cpp|h|hpp|cc|css|wgsl|slint)$/;
const areaRegions = {
  "apps/editor-ui": ["ui-shell", "ui-panels", "ui-timeline", "ui-player", "fe-state", "fe-bridge", "fe-ai"],
  "apps/desktop": ["ipc", "sh-runtime", "sh-preview", "sh-delivery", "sh-preview-cache", "sh-browser", "sh-ai-gateway", "me-providers", "me-ingest"],
  "rust/engine": ["eng-core", "eng-app", "eng-format", "eng-media", "eng-preview-cache", "pb-engine", "pb-audio", "ai-captions", "ai-clipping", "vcs"],
  "rust/export": ["ev-core", "rd-cpu", "gpu-exec", "rg-graph", "ex-runtime", "ex-audio", "ex-encode", "ex-preflight", "rs-oamr", "rs-caches", "ai-mask", "me-decode"],
  "rust/vendor": ["tech-ext"],
  connector: ["connector"],
  native: ["sh-browser"],
  scripts: ["build-tooling"],
  tools: ["build-tooling"],
  verify: ["build-tooling"],
  specs: ["build-tooling"],
  packaging: ["build-tooling"],
};

const evidencePaths = new Set();
for (const n of model.nodes) for (const e of n.evidence) evidencePaths.add(e.split("#")[0].split(":")[0]);
for (const e of model.edges) for (const x of e.evidence) evidencePaths.add(x.split("#")[0].split(":")[0]);
const evidenceList = [...evidencePaths];

const areaOf = (p) => {
  const norm = p.replaceAll("\\", "/");
  for (const a of Object.keys(areaRegions)) if (norm === a || norm.startsWith(a + "/")) return a;
  return norm.split("/")[0];
};

const coverage = {
  generatedAt: model.meta.generatedAt,
  universe: {
    sourceFiles: inventory.totalFiles,
    sourceLines: inventory.totalLines,
    note: "Source-code extensions from data/file-inventory.json; JSON fixtures and recorded test outputs are data, not implementation.",
  },
  areas: {},
};
const byArea = {};
for (const f of inventory.files) {
  if (!CODE_EXT.test(f.path)) continue;
  const a = areaOf(f.path);
  byArea[a] = byArea[a] ?? { files: 0, lines: 0 };
  byArea[a].files++;
  byArea[a].lines += f.lines;
}
for (const [area, stats] of Object.entries(byArea)) {
  const regions = areaRegions[area] ?? [];
  const cited = evidenceList.filter((p) => {
    const n = p.replaceAll("\\", "/");
    return n === area || n.startsWith(area + "/");
  });
  coverage.areas[area] = {
    sourceFiles: stats.files,
    sourceLines: stats.lines,
    regions,
    explicitlyCitedFiles: cited.length,
    citedSamples: cited.slice(0, 8),
    verdict:
      regions.length > 0
        ? cited.length > 0
          ? "mapped: area assigned to regions and at least one file cited as direct evidence"
          : "grouped: area assigned to regions, no file individually cited"
        : "unmapped",
  };
}

// ---- technology map -----------------------------------------------------
const tech = { generatedAt: model.meta.generatedAt, technologies: [] };
for (const n of model.nodes.filter((n) => n.region === "tech-ext")) {
  const out = model.edges.filter((e) => e.from === n.id);
  const inc = model.edges.filter((e) => e.to === n.id);
  tech.technologies.push({
    id: n.id,
    name: n.label,
    status: n.status,
    evidence: n.evidence,
    detail: n.detail,
    usedBy: [...new Set([...inc.map((e) => e.from), ...out.map((e) => e.to)])],
  });
}
tech.declaredButUnused = tech.technologies.filter((t) => t.status === "declared-unused").map((t) => ({ name: t.name, evidence: t.evidence }));

writeFileSync(join(here, "..", "data", "traceability-index.json"), JSON.stringify(traceability, null, 1));
writeFileSync(join(here, "..", "data", "coverage-matrix.json"), JSON.stringify(coverage, null, 1));
writeFileSync(join(here, "..", "data", "technology-map.json"), JSON.stringify(tech, null, 1));

console.log("traceability:", Object.keys(traceability.nodes).length, "nodes,", Object.keys(traceability.edges).length, "edges");
console.log("coverage areas:", Object.keys(coverage.areas).length, "->", Object.entries(coverage.areas).map(([a, s]) => `${a}:${s.verdict.split(":")[0]}`).join(" "));
console.log("technologies:", tech.technologies.length, "declared-unused:", tech.declaredButUnused.length);
