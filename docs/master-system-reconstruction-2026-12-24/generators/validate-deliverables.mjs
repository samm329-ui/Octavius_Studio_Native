import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Script } from "node:vm";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const data = join(root, "data");
const read = (name) => JSON.parse(readFileSync(join(data, name), "utf8"));
const assert = (ok, message) => { if (!ok) throw new Error(message); };
for (const file of readdirSync(data).filter((f) => f.endsWith(".json"))) read(file);
const model = read("system-model.json");
for (const [name, items] of [["regions", model.regions], ["nodes", model.nodes]]) {
  assert(new Set(items.map((x) => x.id)).size === items.length, `Duplicate ${name} IDs`);
}
const regions = new Set(model.regions.map((x) => x.id));
const nodes = new Set(model.nodes.map((x) => x.id));
for (const node of model.nodes) assert(regions.has(node.region), `Unknown region: ${node.id}`);
for (const edge of model.edges) assert(nodes.has(edge.from) && nodes.has(edge.to), `Unknown endpoint: ${edge.from} -> ${edge.to}`);
const trace = read("traceability-index.json");
assert(Object.keys(trace.nodes).length === nodes.size, "Trace node count differs");
assert(Object.keys(trace.edges).length === model.edges.length, "Trace edge count differs");
const html = readFileSync(join(root, "MASTER_SYSTEM_DIAGRAM.html"), "utf8");
const match = html.match(/<script id="model" type="application\/json">([\s\S]*?)<\/script>/);
assert(match, "Missing embedded model");
assert(JSON.stringify(JSON.parse(match[1])) === JSON.stringify(model), "Embedded model differs");
const start = html.search(/<script>\r?\n\(\(\) =>/);
assert(start >= 0, "Missing renderer script");
new Script(html.slice(start + "<script>".length, html.lastIndexOf("</script>")), { filename: "diagram-renderer.js" });
console.log(`Validated JSON, ${regions.size} regions, ${nodes.size} nodes, ${model.edges.length} edges, trace counts and HTML renderer.`);
