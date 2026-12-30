#!/usr/bin/env node
/**
 * Expand the compact system-model DSL into data/system-model.json.
 *
 * DSL (one record per line, '#' comments):
 *   @meta key=value
 *   @region id | label | layer | color | description
 *   @node   id | label | region | kind | status | evidence(; separated) | detail
 *   @edge   from | to | type | status | evidence(; separated) | label
 */
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const src = readFileSync(join(here, "..", "data", "system-model.source.txt"), "utf8");

const meta = {};
const regions = [], nodes = [], edges = [];
const warnings = [];

for (const [ln, raw] of src.split(/\r?\n/).entries()) {
  const line = raw.trim();
  if (!line || line.startsWith("#")) continue;
  const parts = line.split("|").map((p) => p.trim());
  const directive = parts[0].split(/\s+/)[0];
  const rest = line.slice(directive.length).trim();
  if (directive === "@meta") {
    for (const pair of rest.split(/\s+/)) {
      const eq = pair.indexOf("=");
      if (eq > 0) meta[pair.slice(0, eq)] = pair.slice(eq + 1);
    }
  } else if (directive === "@region") {
    const f = rest.split("|").map((p) => p.trim());
    regions.push({ id: f[0], label: f[1], layer: Number(f[2] ?? 0), color: f[3] || "#4cc2ff", description: f[4] || "" });
  } else if (directive === "@node") {
    const f = rest.split("|").map((p) => p.trim());
    nodes.push({
      id: f[0], label: f[1], region: f[2], kind: f[3] || "",
      status: f[4] || "confirmed",
      evidence: f[5] ? f[5].split(";").map((s) => s.trim()).filter(Boolean) : [],
      detail: f[6] || "",
    });
  } else if (directive === "@edge") {
    const f = rest.split("|").map((p) => p.trim());
    edges.push({
      from: f[0], to: f[1], type: f[2] || "data", status: f[3] || "confirmed",
      evidence: f[4] ? f[4].split(";").map((s) => s.trim()).filter(Boolean) : [],
      label: f[5] || "",
    });
  } else {
    warnings.push(`line ${ln + 1}: unknown directive ${directive}`);
  }
}

const ids = new Set(nodes.map((n) => n.id));
for (const e of edges) {
  if (!ids.has(e.from)) warnings.push(`edge from unknown node: ${e.from}`);
  if (!ids.has(e.to)) warnings.push(`edge to unknown node: ${e.to}`);
}
const regionIds = new Set(regions.map((r) => r.id));
for (const n of nodes) if (!regionIds.has(n.region)) warnings.push(`node ${n.id} in unknown region ${n.region}`);

if (warnings.length) throw new Error(warnings.join("\n"));

const model = {
  meta: { title: "Octavius Studio - Master System Diagram", generatedAt: new Date().toISOString().slice(0, 10), ...meta },
  regions, nodes, edges,
};
writeFileSync(join(here, "..", "data", "system-model.json"), JSON.stringify(model, null, 1));
console.log(`system model: ${regions.length} regions, ${nodes.length} nodes, ${edges.length} edges`);
for (const w of warnings) console.warn("WARN", w);
