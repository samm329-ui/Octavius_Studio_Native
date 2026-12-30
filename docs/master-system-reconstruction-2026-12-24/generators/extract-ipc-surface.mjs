import { fileURLToPath } from "node:url";
/**
 * Extract the complete registered Tauri command surface from app.rs and
 * locate each command's definition. Produces data/ipc-surface.json.
 */
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const SRC = join(ROOT, "apps/desktop/src-tauri/src");
const appRs = readFileSync(join(SRC, "app.rs"), "utf8");

// The handler list lives between generate_handler![ and the closing ].
const start = appRs.indexOf("generate_handler![");
const body = appRs.slice(start, appRs.indexOf("]", appRs.indexOf("octavius_clock_probe")) > 0 ? appRs.length : appRs.length);
const registered = [...body.matchAll(/^\s*(octavius_[a-z0-9_]+),/gm)].map((m) => m[1]);
const unique = [...new Set(registered)];
const duplicates = registered.filter((n, i) => registered.indexOf(n) !== i);

// Walk source files and index `fn <name>` definitions.
const files = [];
(function walk(dir) {
  for (const entry of readdirSync(dir)) {
    const p = join(dir, entry);
    const st = statSync(p);
    if (st.isDirectory()) walk(p);
    else if (entry.endsWith(".rs")) files.push(p);
  }
})(SRC);

const defs = new Map();
for (const file of files) {
  const text = readFileSync(file, "utf8");
  for (const m of text.matchAll(/(?:pub(?:\([a-z]+\))?\s+)?(?:async\s+)?fn\s+(octavius_[a-z0-9_]+)/g)) {
    if (!defs.has(m[1])) defs.set(m[1], []);
    defs.get(m[1]).push(relative(ROOT, file).replaceAll("\\", "/"));
  }
}

const commands = unique.map((name) => {
  const prefix = name.split("_").slice(1, 2)[0] || "";
  return {
    name,
    group: groupFor(name),
    definedIn: defs.get(name) ?? [],
    registered: true,
  };
});

function groupFor(name) {
  const n = name;
  if (n.startsWith("octavius_vcs_")) return "vcs";
  if (n.startsWith("octavius_browser_") || n.startsWith("octavius_research_") || n.startsWith("octavius_web_search") || n.startsWith("octavius_media_search") || n.startsWith("octavius_media_fetch")) return "browser-research";
  if (n.startsWith("octavius_ai_")) return "ai-gateway";
  if (n.startsWith("octavius_audio_")) return "audio";
  if (n.startsWith("octavius_preview_")) return "preview";
  if (n.startsWith("octavius_source_")) return "source-monitor";
  if (n.startsWith("octavius_playback_")) return "playback";
  if (n.startsWith("octavius_export_")) return "export";
  if (n.startsWith("octavius_captions_")) return "captions";
  if (n.startsWith("octavius_clipping_")) return "clipping";
  if (n.startsWith("octavius_mask_") || n.startsWith("octavius_matte_")) return "mask-matte";
  if (n.startsWith("octavius_keyframe_") || n.startsWith("octavius_mask_add") || n.startsWith("octavius_mask_update") || n.startsWith("octavius_mask_remove") || n.startsWith("octavius_shape_add")) return "dispatch-history";
  if (n.startsWith("octavius_project_") || n.startsWith("octavius_new_project") || n.startsWith("octavius_get_project") || n.startsWith("octavius_store_revision")) return "project";
  if (n.startsWith("octavius_import") || n.startsWith("octavius_ingest") || n.startsWith("octavius_probe") || n.startsWith("octavius_pick") || n.startsWith("octavius_assets") || n.startsWith("octavius_extract_audio") || n.startsWith("octavius_drop_media") || n.startsWith("octavius_get_media") || n.startsWith("octavius_media_slot") || n.startsWith("octavius_timeline_metrics") || n.startsWith("octavius_record_timeline") || n.startsWith("octavius_cancel_import")) return "media";
  if (n.startsWith("octavius_dispatch") || n.startsWith("octavius_batch") || n.startsWith("octavius_clipboard") || n.startsWith("octavius_effect_") || n.startsWith("octavius_undo") || n.startsWith("octavius_redo") || n.startsWith("octavius_transaction")) return "dispatch-history";
  if (n.startsWith("octavius_snap") || n.startsWith("octavius_track_")) return "snap-track";
  if (n.startsWith("octavius_cache_")) return "cache";
  if (n.startsWith("octavius_preview_render")) return "preview-render-cache";
  if (n.startsWith("octavius_preview_surface")) return "preview-surface";
  return "system-other";
}

const groups = {};
for (const c of commands) {
  groups[c.group] = groups[c.group] ?? [];
  groups[c.group].push(c.name);
}

const missing = commands.filter((c) => c.definedIn.length === 0).map((c) => c.name);
writeFileSync(
  join(ROOT, "docs/master-system-reconstruction-2026-12-24/data/ipc-surface.json"),
  JSON.stringify(
    { generatedAt: new Date().toISOString(), registeredCount: unique.length, duplicateRegistrations: [...new Set(duplicates)], groups, commands, missingDefinitions: missing },
    null,
    1,
  ),
);
console.log("registered unique:", unique.length, "dups:", duplicates.length, "groups:", Object.keys(groups).length, "missing defs:", missing.length);
for (const [g, list] of Object.entries(groups)) console.log(g, list.length);
