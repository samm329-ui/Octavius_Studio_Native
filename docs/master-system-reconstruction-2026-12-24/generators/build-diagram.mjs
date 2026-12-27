#!/usr/bin/env node
/**
 * Build the interactive master system diagram.
 *
 * Input : ../data/system-model.json  { meta, regions[], nodes[], edges[] }
 * Output: ../MASTER_SYSTEM_DIAGRAM.html (self-contained; data embedded)
 *
 * Layout is deterministic: regions are assigned to horizontal bands by their
 * `layer`, shelf-packed inside each band; nodes are gridded inside a region.
 * Edges are cubic Beziers over the computed anchor points.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const model = JSON.parse(readFileSync(join(here, "..", "data", "system-model.json"), "utf8"));

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>${escapeHtml(model.meta?.title ?? "Octavius Studio - Master System Diagram")}</title>
<style>
  :root{
    --bg:#0b0f14; --panel:#111821; --panel2:#0e141c; --ink:#e6edf3; --muted:#8b98a5;
    --line:#223041; --accent:#4cc2ff;
    --confirmed:#2ea043; --partial:#d29922; --dead:#6e7681; --fallback:#a371f7;
    --gated:#db6d28; --inferred:#1f6feb; --unverified:#8b949e; --declared:#484f58;
  }
  *{box-sizing:border-box}
  html,body{margin:0;height:100%;background:var(--bg);color:var(--ink);
    font:12px/1.45 "Segoe UI",system-ui,-apple-system,sans-serif;overflow:hidden}
  #app{display:grid;grid-template-columns:260px 1fr 340px;grid-template-rows:44px 1fr;height:100%}
  header{grid-column:1/4;display:flex;align-items:center;gap:14px;padding:0 14px;
    background:linear-gradient(180deg,#121a24,#0d131b);border-bottom:1px solid var(--line)}
  header h1{font-size:13px;font-weight:600;margin:0;letter-spacing:.02em}
  header .tag{color:var(--muted);font-size:11px}
  header .spacer{flex:1}
  header input[type=search]{background:#0a0f15;border:1px solid var(--line);color:var(--ink);
    padding:5px 9px;border-radius:6px;width:260px;outline:none}
  header input[type=search]:focus{border-color:var(--accent)}
  #tree{grid-row:2;overflow:auto;background:var(--panel2);border-right:1px solid var(--line);padding:8px}
  #stage{grid-row:2;position:relative;overflow:hidden;cursor:grab;background:
    radial-gradient(circle at 25% 10%,#101926 0,var(--bg) 55%)}
  #stage.dragging{cursor:grabbing}
  #canvas{position:absolute;left:0;top:0;transform-origin:0 0}
  #edges{position:absolute;left:0;top:0;overflow:visible;pointer-events:none}
  .region{position:absolute;border:1px solid var(--line);border-radius:10px;
    background:rgba(17,24,33,.72);box-shadow:0 8px 26px rgba(0,0,0,.35)}
  .region>.rhead{position:absolute;left:0;right:0;top:0;height:30px;display:flex;align-items:center;
    gap:8px;padding:0 10px;border-bottom:1px solid var(--line);border-radius:10px 10px 0 0;
    font-size:10.5px;font-weight:600;letter-spacing:.09em;text-transform:uppercase;color:#b9c6d3;
    cursor:pointer;user-select:none;background:rgba(10,15,21,.65)}
  .region>.rhead .dot{width:8px;height:8px;border-radius:50%}
  .region>.rhead .count{margin-left:auto;color:var(--muted);font-weight:400;letter-spacing:0}
  .region.collapsed>.rhead{border-radius:10px}
  .node{position:absolute;border:1px solid #2d3b4c;border-radius:7px;background:#121b25;
    padding:5px 8px;cursor:pointer;overflow:hidden;transition:border-color .12s,box-shadow .12s}
  .node:hover{border-color:var(--accent);box-shadow:0 0 0 1px var(--accent)}
  .node .nlabel{font-size:11px;font-weight:600;color:#dbe6f0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .node .nsub{font-size:9.5px;color:var(--muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .node .badge{position:absolute;right:4px;top:4px;width:6px;height:6px;border-radius:50%}
  .node.dim{opacity:.16}
  .node.focus{border-color:#fff;box-shadow:0 0 0 2px rgba(76,194,255,.75)}
  .node.unverified .nlabel{font-style:italic}
  #side{grid-row:2;overflow:auto;background:var(--panel);border-left:1px solid var(--line);padding:10px 12px}
  #side h2{font-size:11px;text-transform:uppercase;letter-spacing:.08em;color:var(--muted);margin:10px 0 6px}
  #side .kv{margin:0 0 5px}
  #side .k{color:var(--muted);font-size:10px;text-transform:uppercase;letter-spacing:.05em}
  #side .v{font-size:11.5px;word-break:break-word}
  #side code{font:10.5px/1.4 Consolas,monospace;background:#0a0f15;border:1px solid var(--line);
    padding:1px 4px;border-radius:4px;color:#9fd3ff}
  #side .ev{font:10.5px/1.5 Consolas,monospace;color:#9fd3ff;background:#0a0f15;border:1px solid var(--line);
    padding:4px 6px;border-radius:5px;margin:2px 0;word-break:break-all}
  #side a{color:var(--accent);text-decoration:none}
  .tree-region{margin:2px 0;padding:4px 6px;border-radius:5px;cursor:pointer;color:#c7d3df;font-weight:600}
  .tree-region:hover{background:#16202b}
  .tree-node{padding:2px 6px 2px 16px;border-radius:4px;cursor:pointer;color:#9fadba;font-size:11px;
    white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .tree-node:hover{background:#16202b;color:#e6edf3}
  #legend{position:absolute;left:10px;bottom:10px;background:rgba(10,15,21,.88);border:1px solid var(--line);
    border-radius:8px;padding:8px 10px;display:flex;flex-wrap:wrap;gap:6px 14px;max-width:calc(100% - 20px);
    font-size:10px;color:var(--muted);z-index:5}
  #legend .li{display:flex;align-items:center;gap:5px}
  #legend .sw{width:16px;height:0;border-top:2px solid}
  #legend .dot{width:7px;height:7px;border-radius:50%}
  #hud{position:absolute;right:10px;bottom:10px;display:flex;gap:6px;z-index:5}
  #hud button{background:#111821;border:1px solid var(--line);color:#c7d3df;border-radius:6px;
    padding:4px 8px;font-size:11px;cursor:pointer}
  #hud button:hover{border-color:var(--accent);color:#fff}
  #toast{position:absolute;left:50%;top:12px;transform:translateX(-50%);background:#111821;
    border:1px solid var(--line);border-radius:6px;padding:5px 10px;font-size:11px;color:#c7d3df;
    opacity:0;transition:opacity .2s;pointer-events:none;z-index:6}
  #toast.show{opacity:1}
</style>
</head>
<body>
<div id="app">
  <header>
    <h1>Octavius Studio &mdash; Master System Diagram</h1>
    <span class="tag">${escapeHtml(model.meta?.head ? "HEAD " + model.meta.head.slice(0, 10) : "")} ${escapeHtml(model.meta?.branch ?? "")} · ${escapeHtml(model.meta?.snapshot ?? "committed snapshot")}</span>
    <span class="spacer"></span>
    <input id="search" type="search" placeholder="Search nodes, regions, evidence..."/>
  </header>
  <nav id="tree"></nav>
  <main id="stage">
    <div id="canvas">
      <svg id="edges" xmlns="http://www.w3.org/2000/svg"></svg>
      <div id="nodes"></div>
    </div>
    <div id="legend"></div>
    <div id="hud">
      <button id="fit">Fit</button>
      <button id="zoomIn">+</button>
      <button id="zoomOut">&minus;</button>
      <button id="expandAll">Expand all</button>
      <button id="collapseAll">Collapse all</button>
    </div>
    <div id="toast"></div>
  </main>
  <aside id="side">
    <h2>Inspector</h2>
    <div id="sideBody" style="color:var(--muted)">Select a node or edge.</div>
    <h2>Edge types</h2>
    <div id="edgeTypes" style="font-size:10.5px;color:var(--muted)"></div>
  </aside>
</div>
<script id="model" type="application/json">${JSON.stringify(model).replace(/</g, "\\u003c")}</script>
<script>
(() => {
  "use strict";
  const MODEL = JSON.parse(document.getElementById("model").textContent);
  const REGIONS = MODEL.regions.map((r, i) => ({ ...r, index: i }));
  const NODES = MODEL.nodes.map((n, i) => ({ ...n, index: i }));
  const EDGES = MODEL.edges.map((e, i) => ({ ...e, index: i }));
  const regionById = new Map(REGIONS.map(r => [r.id, r]));
  const nodeById = new Map(NODES.map(n => [n.id, n]));

  // ---- layout constants -------------------------------------------------
  const NODE_W = 212, NODE_H = 46, CELL_X = NODE_W + 12, CELL_Y = NODE_H + 10;
  const REGION_PAD = 14, REGION_HEAD = 30, REGION_GAP = 26, BAND_GAP = 34, MARGIN = 40;
  const BAND_W = 3400;

  const STATUS_COLOR = {
    "confirmed": "#2ea043", "partial": "#d29922", "declared-unused": "#484f58",
    "dead": "#6e7681", "fallback": "#a371f7", "gated": "#db6d28",
    "inferred": "#1f6feb", "unverified": "#8b949e"
  };
  const EDGE_STYLE = {
    "ui":            { color: "#4cc2ff", dash: "",     label: "user interaction" },
    "control":       { color: "#79c0ff", dash: "6 4",  label: "control / command" },
    "data":          { color: "#8ddb8d", dash: "",     label: "data flow" },
    "state":         { color: "#d2a8ff", dash: "2 3",  label: "state sync" },
    "ipc":           { color: "#ffa657", dash: "8 4",  label: "IPC invoke/event" },
    "thread":        { color: "#f85149", dash: "4 3",  label: "thread / channel" },
    "media":         { color: "#56d4dd", dash: "",     label: "media frame" },
    "audio":         { color: "#e3b341", dash: "",     label: "audio signal" },
    "gpu":           { color: "#bc8cff", dash: "10 4", label: "GPU resource" },
    "resource":      { color: "#7ee787", dash: "1 3",  label: "resource ownership" },
    "cache":         { color: "#a5d6ff", dash: "3 3",  label: "cache read/write" },
    "persist":       { color: "#e6edf3", dash: "9 5",  label: "persistence" },
    "process":       { color: "#ff7b72", dash: "7 3",  label: "subprocess" },
    "network":       { color: "#ff9bce", dash: "5 3",  label: "network / provider" },
    "error":         { color: "#ff5555", dash: "2 2",  label: "error / failure" },
    "retry":         { color: "#ffb86c", dash: "12 3 2 3", label: "retry / fallback" },
    "feedback":      { color: "#f0f6fc", dash: "1 4",  label: "feedback loop" },
    "unverified":    { color: "#6e7681", dash: "1 5",  label: "unverified" }
  };

  // ---- layout -----------------------------------------------------------
  const layout = new Map();          // region id -> {x,y,w,h,cols,rows,collapsed}
  const nodePos = new Map();         // node id -> {x,y,w,h,region}
  const edgesSvg = document.getElementById("edges");
  const nodesRoot = document.getElementById("nodes");
  let worldW = 0, worldH = 0;

  function regionNodes(id) { return NODES.filter(n => n.region === id); }

  function computeLayout() {
    layout.clear(); nodePos.clear();
    const byLayer = new Map();
    for (const r of REGIONS) {
      const l = Number.isFinite(r.layer) ? r.layer : 0;
      if (!byLayer.has(l)) byLayer.set(l, []);
      byLayer.get(l).push(r);
    }
    const layers = [...byLayer.keys()].sort((a, b) => a - b);
    let y = MARGIN;
    for (const layer of layers) {
      const regs = byLayer.get(layer);
      let x = MARGIN, shelfH = 0;
      for (const r of regs) {
        const ns = regionNodes(r.id);
        const cols = Math.max(1, Math.min(r.maxCols || 4, Math.ceil(Math.sqrt(ns.length * 1.5)) || 1));
        const rows = Math.max(1, Math.ceil(ns.length / cols));
        const w = Math.max(r.minWidth || 0, REGION_PAD * 2 + cols * CELL_X - 12);
        const h = REGION_HEAD + REGION_PAD * 2 + rows * CELL_Y - 10 + (ns.length === 0 ? 10 : 0);
        if (x > MARGIN && x + w > BAND_W) { x = MARGIN; y += shelfH + BAND_GAP; shelfH = 0; }
        layout.set(r.id, { x, y, w, h, cols, rows, collapsed: false });
        ns.forEach((n, i) => {
          const c = i % cols, rr = Math.floor(i / cols);
          nodePos.set(n.id, {
            x: x + REGION_PAD + c * CELL_X,
            y: y + REGION_HEAD + REGION_PAD + rr * CELL_Y,
            w: NODE_W, h: NODE_H, region: r.id
          });
        });
        x += w + REGION_GAP;
        shelfH = Math.max(shelfH, h);
      }
      y += shelfH + BAND_GAP;
    }
    worldW = Math.max(BAND_W, ... [...layout.values()].map(l => l.x + l.w)) + MARGIN;
    worldH = y + MARGIN;
  }

  // ---- DOM build --------------------------------------------------------
  function build() {
    nodesRoot.innerHTML = "";
    for (const r of REGIONS) {
      const L = layout.get(r.id);
      const el = document.createElement("div");
      el.className = "region";
      el.dataset.region = r.id;
      el.style.cssText = \`left:\${L.x}px;top:\${L.y}px;width:\${L.w}px;height:\${L.h}px\`;
      const head = document.createElement("div");
      head.className = "rhead";
      head.innerHTML = \`<span class="dot" style="background:\${r.color || "#4cc2ff"}"></span>
        <span>\${esc(r.label)}</span><span class="count">\${regionNodes(r.id).length}</span>\`;
      head.addEventListener("click", () => toggleRegion(r.id));
      el.appendChild(head);
      for (const n of regionNodes(r.id)) {
        const P = nodePos.get(n.id);
        const nd = document.createElement("div");
        nd.className = "node " + (n.status || "unverified");
        nd.dataset.node = n.id;
        nd.style.cssText = \`left:\${P.x - L.x}px;top:\${P.y - L.y}px;width:\${P.w}px;height:\${P.h}px\`;
        nd.innerHTML = \`<div class="nlabel">\${esc(n.label)}</div>
          <div class="nsub">\${esc(n.kind || "")}</div>
          <span class="badge" style="background:\${STATUS_COLOR[n.status] || "#8b949e"}"></span>\`;
        nd.addEventListener("click", (ev) => { ev.stopPropagation(); selectNode(n.id); });
        el.appendChild(nd);
      }
      el.addEventListener("click", () => selectRegion(r.id));
      nodesRoot.appendChild(el);
    }
    document.getElementById("canvas").style.width = worldW + "px";
    document.getElementById("canvas").style.height = worldH + "px";
    drawEdges();
    buildTree();
    renderLegend();
    renderEdgeTypes();
    fit();
  }

  function toggleRegion(id) {
    const L = layout.get(id); const el = document.querySelector(\`[data-region="\${cssEsc(id)}"]\`);
    L.collapsed = !L.collapsed;
    el.classList.toggle("collapsed", L.collapsed);
    el.style.height = L.collapsed ? "30px" : L.h + "px";
    el.querySelectorAll(".node").forEach(n => n.style.display = L.collapsed ? "none" : "");
    drawEdges();
  }

  // ---- edges ------------------------------------------------------------
  function anchors(e) {
    const a = nodePos.get(e.from), b = nodePos.get(e.to);
    if (!a || !b) return null;
    const ax = a.x + a.w / 2, ay = a.y + a.h;
    const bx = b.x + b.w / 2, by = b.y;
    if (Math.abs(ax - bx) < 4 && Math.abs(ay - by) < 4) return null;
    // if target is above source, exit from the top instead
    const flip = by < ay;
    const from = { x: ax, y: flip ? a.y : ay };
    const to = { x: bx, y: flip ? b.y + b.h : by };
    const dy = Math.max(24, Math.min(120, Math.abs(to.y - from.y) * 0.35));
    const c1 = { x: from.x, y: from.y + (flip ? -dy : dy) };
    const c2 = { x: to.x, y: to.y + (flip ? dy : -dy) };
    return { from, to, c1, c2 };
  }

  let selected = null;  // {kind:'node'|'edge'|'region', id}

  function drawEdges() {
    const NS = "http://www.w3.org/2000/svg";
    edgesSvg.innerHTML = "";
    edgesSvg.setAttribute("width", worldW); edgesSvg.setAttribute("height", worldH);
    const defs = document.createElementNS(NS, "defs");
    for (const [type, st] of Object.entries(EDGE_STYLE)) {
      const m = document.createElementNS(NS, "marker");
      m.setAttribute("id", "arr-" + type); m.setAttribute("viewBox", "0 0 10 10");
      m.setAttribute("refX", "9"); m.setAttribute("refY", "5");
      m.setAttribute("markerWidth", "7"); m.setAttribute("markerHeight", "7");
      m.setAttribute("orient", "auto-start-reverse");
      const p = document.createElementNS(NS, "path");
      p.setAttribute("d", "M 0 0 L 10 5 L 0 10 z"); p.setAttribute("fill", st.color);
      m.appendChild(p); defs.appendChild(m);
    }
    edgesSvg.appendChild(defs);
    const frag = document.createDocumentFragment();
    for (const e of EDGES) {
      const a = anchors(e);
      if (!a) continue;
      const st = EDGE_STYLE[e.type] || EDGE_STYLE.unverified;
      const p = document.createElementNS(NS, "path");
      p.setAttribute("d", \`M\${a.from.x},\${a.from.y} C\${a.c1.x},\${a.c1.y} \${a.c2.x},\${a.c2.y} \${a.to.x},\${a.to.y}\`);
      p.setAttribute("fill", "none");
      p.setAttribute("stroke", st.color);
      p.setAttribute("stroke-width", selected && selected.kind === "node" && (e.from === selected.id || e.to === selected.id) ? "2.2" : "1.1");
      p.setAttribute("opacity", selected && selected.kind === "node" && !(e.from === selected.id || e.to === selected.id) ? "0.08" : "0.62");
      if (st.dash) p.setAttribute("stroke-dasharray", st.dash);
      p.setAttribute("marker-end", \`url(#arr-\${EDGE_STYLE[e.type] ? e.type : "unverified"})\`);
      p.dataset.edge = e.index;
      p.style.pointerEvents = "stroke";
      p.addEventListener("click", (ev) => { ev.stopPropagation(); selectEdge(e.index); });
      frag.appendChild(p);
    }
    edgesSvg.appendChild(frag);
  }

  // ---- selection / inspector -------------------------------------------
  function selectNode(id) {
    selected = { kind: "node", id };
    highlight();
    const n = nodeById.get(id);
    if (!n) return;
    const ins = EDGES.filter(e => e.to === id), outs = EDGES.filter(e => e.from === id);
    side.innerHTML = \`
      <div class="kv"><div class="k">Node</div><div class="v"><b>\${esc(n.label)}</b></div></div>
      <div class="kv"><div class="k">Region</div><div class="v">\${esc(regionById.get(n.region)?.label || n.region)}</div></div>
      <div class="kv"><div class="k">Kind</div><div class="v">\${esc(n.kind || "")}</div></div>
      <div class="kv"><div class="k">Status</div><div class="v" style="color:\${STATUS_COLOR[n.status] || "#8b949e"}">\${esc(n.status || "unverified")}</div></div>
      \${n.detail ? \`<div class="kv"><div class="k">Detail</div><div class="v">\${esc(n.detail)}</div></div>\` : ""}
      <div class="kv"><div class="k">Evidence</div><div class="v">\${(n.evidence || []).map(e => \`<div class="ev">\${esc(e)}</div>\`).join("") || '<span style="color:var(--muted)">none recorded</span>'}</div></div>
      <div class="kv"><div class="k">Incoming (\${ins.length})</div><div class="v">\${ins.slice(0, 40).map(e => \`<div class="ev" style="cursor:pointer" data-goto="\${esc(e.from)}">\${esc(nodeById.get(e.from)?.label || e.from)} <span style="color:var(--muted)">[\${esc(e.type)}]</span></div>\`).join("") || "&mdash;"}</div></div>
      <div class="kv"><div class="k">Outgoing (\${outs.length})</div><div class="v">\${outs.slice(0, 40).map(e => \`<div class="ev" style="cursor:pointer" data-goto="\${esc(e.to)}">\${esc(nodeById.get(e.to)?.label || e.to)} <span style="color:var(--muted)">[\${esc(e.type)}]</span></div>\`).join("") || "&mdash;"}</div></div>\`;
    side.querySelectorAll("[data-goto]").forEach(el => el.addEventListener("click", () => {
      const target = el.getAttribute("data-goto"); selectNode(target); centerOn(target);
    }));
  }

  function selectEdge(i) {
    selected = { kind: "edge", id: i };
    highlight();
    const e = EDGES[i];
    side.innerHTML = \`
      <div class="kv"><div class="k">Edge</div><div class="v"><b>\${esc(nodeById.get(e.from)?.label || e.from)}</b> &rarr; <b>\${esc(nodeById.get(e.to)?.label || e.to)}</b></div></div>
      <div class="kv"><div class="k">Type</div><div class="v" style="color:\${(EDGE_STYLE[e.type]||EDGE_STYLE.unverified).color}">\${esc(e.type)}</div></div>
      <div class="kv"><div class="k">Status</div><div class="v">\${esc(e.status || "confirmed")}</div></div>
      \${e.label ? \`<div class="kv"><div class="k">Label</div><div class="v">\${esc(e.label)}</div></div>\` : ""}
      <div class="kv"><div class="k">Evidence</div><div class="v">\${(e.evidence || []).map(x => \`<div class="ev">\${esc(x)}</div>\`).join("") || "&mdash;"}</div></div>\`;
  }

  function selectRegion(id) {
    selected = { kind: "region", id };
    highlight();
    const r = regionById.get(id); const ns = regionNodes(id);
    side.innerHTML = \`
      <div class="kv"><div class="k">Region</div><div class="v"><b>\${esc(r.label)}</b></div></div>
      \${r.description ? \`<div class="kv"><div class="k">Scope</div><div class="v">\${esc(r.description)}</div></div>\` : ""}
      <div class="kv"><div class="k">Nodes</div><div class="v">\${ns.length}</div></div>
      <div class="kv"><div class="k">Members</div><div class="v">\${ns.map(n => \`<div class="ev" style="cursor:pointer" data-goto="\${esc(n.id)}">\${esc(n.label)}</div>\`).join("")}</div></div>\`;
    side.querySelectorAll("[data-goto]").forEach(el => el.addEventListener("click", () => {
      const target = el.getAttribute("data-goto"); selectNode(target); centerOn(target);
    }));
  }

  function highlight() {
    document.querySelectorAll(".node").forEach(el => {
      const id = el.dataset.node;
      const connected = selected && selected.kind === "node" && EDGES.some(e => (e.from === selected.id && e.to === id) || (e.to === selected.id && e.from === id));
      el.classList.toggle("focus", !!selected && selected.kind === "node" && id === selected.id);
      el.classList.toggle("dim", !!selected && selected.kind === "node" && id !== selected.id && !connected);
    });
    drawEdges();
  }

  // ---- tree / search ----------------------------------------------------
  function buildTree() {
    tree.innerHTML = "";
    for (const r of REGIONS) {
      const d = document.createElement("div");
      d.className = "tree-region";
      d.innerHTML = \`<span style="color:\${r.color || "#4cc2ff"}">&#9632;</span> \${esc(r.label)} <span style="color:var(--muted);font-weight:400">\${regionNodes(r.id).length}</span>\`;
      d.addEventListener("click", () => { selectRegion(r.id); zoomToRegion(r.id); });
      tree.appendChild(d);
      for (const n of regionNodes(r.id)) {
        const nd = document.createElement("div");
        nd.className = "tree-node"; nd.textContent = n.label;
        nd.dataset.node = n.id;
        nd.addEventListener("click", () => { selectNode(n.id); centerOn(n.id); });
        tree.appendChild(nd);
      }
    }
  }

  const search = document.getElementById("search");
  search.addEventListener("input", () => {
    const q = search.value.trim().toLowerCase();
    document.querySelectorAll(".tree-node").forEach(el => {
      el.style.display = !q || el.textContent.toLowerCase().includes(q) ? "" : "none";
    });
    document.querySelectorAll(".node").forEach(el => {
      const n = nodeById.get(el.dataset.node);
      const hit = !q || (n.label + " " + (n.kind || "") + " " + (n.evidence || []).join(" ")).toLowerCase().includes(q);
      el.style.opacity = hit ? "" : "0.12";
    });
  });

  // ---- pan / zoom -------------------------------------------------------
  const stage = document.getElementById("stage");
  const canvas = document.getElementById("canvas");
  let view = { x: 40, y: 20, k: 0.55 };
  function applyView() { canvas.style.transform = \`translate(\${view.x}px,\${view.y}px) scale(\${view.k})\`; }
  function fit() {
    const pad = 30;
    const k = Math.min((stage.clientWidth - pad * 2) / worldW, (stage.clientHeight - pad * 2) / worldH, 1);
    view = { x: pad, y: pad, k: Math.max(0.04, k) };
    applyView();
  }
  function zoomAt(cx, cy, factor) {
    const k2 = Math.max(0.03, Math.min(3, view.k * factor));
    const wx = (cx - view.x) / view.k, wy = (cy - view.y) / view.k;
    view = { k: k2, x: cx - wx * k2, y: cy - wy * k2 };
    applyView();
  }
  function zoomToRegion(id) {
    const L = layout.get(id); if (!L) return;
    const k = Math.min(stage.clientWidth / (L.w + 80), stage.clientHeight / (L.h + 80), 1.2);
    view = { k: Math.max(k, 0.08), x: stage.clientWidth / 2 - (L.x + L.w / 2) * k, y: stage.clientHeight / 2 - (L.y + L.h / 2) * k };
    applyView();
  }
  function centerOn(nodeId) {
    const P = nodePos.get(nodeId); if (!P) return;
    const k = Math.max(view.k, 0.5);
    view = { k, x: stage.clientWidth / 2 - (P.x + P.w / 2) * k, y: stage.clientHeight / 2 - (P.y + P.h / 2) * k };
    applyView();
  }
  let drag = null;
  stage.addEventListener("pointerdown", (e) => {
    if (e.target.closest(".node") || e.target.closest(".region > .rhead")) return;
    drag = { x: e.clientX, y: e.clientY, vx: view.x, vy: view.y };
    stage.classList.add("dragging"); stage.setPointerCapture(e.pointerId);
  });
  stage.addEventListener("pointermove", (e) => {
    if (!drag) return;
    view = { ...view, x: drag.vx + (e.clientX - drag.x), y: drag.vy + (e.clientY - drag.y) };
    applyView();
  });
  stage.addEventListener("pointerup", () => { drag = null; stage.classList.remove("dragging"); });
  stage.addEventListener("wheel", (e) => {
    e.preventDefault();
    const rect = stage.getBoundingClientRect();
    zoomAt(e.clientX - rect.left, e.clientY - rect.top, e.deltaY < 0 ? 1.12 : 1 / 1.12);
  }, { passive: false });
  document.getElementById("fit").addEventListener("click", fit);
  document.getElementById("zoomIn").addEventListener("click", () => zoomAt(stage.clientWidth / 2, stage.clientHeight / 2, 1.25));
  document.getElementById("zoomOut").addEventListener("click", () => zoomAt(stage.clientWidth / 2, stage.clientHeight / 2, 0.8));
  document.getElementById("expandAll").addEventListener("click", () => REGIONS.forEach(r => { if (layout.get(r.id).collapsed) toggleRegion(r.id); }));
  document.getElementById("collapseAll").addEventListener("click", () => REGIONS.forEach(r => { if (!layout.get(r.id).collapsed) toggleRegion(r.id); }));

  // ---- legend -----------------------------------------------------------
  function renderLegend() {
    const el = document.getElementById("legend");
    el.innerHTML = Object.entries(STATUS_COLOR).map(([k, c]) =>
      \`<span class="li"><span class="dot" style="background:\${c}"></span>\${k}</span>\`).join("");
  }
  function renderEdgeTypes() {
    document.getElementById("edgeTypes").innerHTML = Object.entries(EDGE_STYLE).map(([k, s]) =>
      \`<div style="display:flex;align-items:center;gap:6px;margin:3px 0">
         <svg width="26" height="6"><line x1="0" y1="3" x2="26" y2="3" stroke="\${s.color}" stroke-width="2" \${s.dash ? \`stroke-dasharray="\${s.dash}"\` : ""}/></svg>
         <span>\${k} &mdash; \${s.label}</span></div>\`).join("");
  }

  // ---- helpers ----------------------------------------------------------
  const side = document.getElementById("sideBody");
  const tree = document.getElementById("tree");
  function esc(s) { return String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c])); }
  function cssEsc(s) { return String(s).replace(/["\\\\]/g, "\\\\$&"); }

  computeLayout();
  build();

  // keyboard: escape clears selection
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      selected = null; highlight();
      side.innerHTML = '<span style="color:var(--muted)">Select a node or edge.</span>';
    }
  });
})();
</script>
</body>
</html>`;

function escapeHtml(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

writeFileSync(join(here, "..", "MASTER_SYSTEM_DIAGRAM.html"), html);
console.log(`wrote MASTER_SYSTEM_DIAGRAM.html (${(html.length / 1024).toFixed(1)} KiB, ${model.nodes?.length ?? 0} nodes, ${model.edges?.length ?? 0} edges, ${model.regions?.length ?? 0} regions)`);
