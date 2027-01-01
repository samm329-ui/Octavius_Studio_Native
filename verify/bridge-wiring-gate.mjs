#!/usr/bin/env node
/**
 * Bridge-wiring gate — ledger §10.5 / Appendix F.6 / GATE 1.1.
 *
 * WHY THIS EXISTS
 * ---------------
 * Appendix F.6 verified that `apps/editor-ui/src` contains **zero** consumers of
 * `invoke("octavius_*")` / `@tauri-apps/*` / `octavius://…` while 61 commands are
 * registered in `apps/desktop/src-tauri/src/lib.rs`. The native API is therefore
 * unwired, and the risk is not "the UI calls something broken today" — it is that
 * a future edit wires ONE command by hand and the ledger's single-writer rule
 * (I.1) silently acquires a second writer.
 *
 * So this gate is a TRIPWIRE, not a coverage report:
 *   1. Any `octavius_*` invocation from the web UI must appear in
 *      `verify/bridge-wiring-allowlist.json`, with a reason + ledger anchor.
 *   2. The allow-list must only name commands that actually exist and are
 *      registered (no stale entries).
 *   3. The allow-list must not name commands the shell does not register.
 *   4. Tauri **core plugin** commands (`plugin:<plugin>|<command>`, e.g.
 *      `plugin:event|listen`) are a distinct category: they are supplied by
 *      Tauri, so they are allow-listable but can never be "registered" by the
 *      shell. They are still gated — see `CORE_PLUGIN_RE`.
 *   5. An allow-list entry that no UI file references is also stale.
 *   6. Every allow-list entry must be PROVABLE: it must carry a reason + ledger
 *      anchor, and name a contract test that exists and actually references the
 *      surface. See `checkEntryProvability` — this is the half of I.10.2
 *      ("each with contract tests + CI grep gate") that used to be taken on
 *      trust while only the grep half was enforced.
 * A new wiring surface therefore cannot land without an explicit, reviewable
 * allow-list entry — which is the "one surface per change" discipline of I.10.2.
 *
 * It also carries the ledger §11 recount hook (Appendix G.1): the counts that
 * were previously re-run by hand in PowerShell.
 *
 * USAGE
 *   node verify/bridge-wiring-gate.mjs            # human report, exit 1 on failure
 *   node verify/bridge-wiring-gate.mjs --json     # machine-readable
 *   node verify/bridge-wiring-gate.mjs --recount  # counts only
 */

import { readFileSync, readdirSync, statSync, existsSync } from 'node:fs';
import { join, dirname, relative, resolve, extname } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(process.env.OCTAVIUS_ROOT ?? join(HERE, '..'));

// Env overrides exist so the gate can be NEGATIVE-TESTED against a scratch
// fixture (see verify/bridge-wiring-gate.test.mjs) without ever writing a
// probe file into the frozen web editor.
const SHELL_LIB = process.env.OCTAVIUS_SHELL_LIB ?? join(ROOT, 'apps/desktop/src-tauri/src/app.rs');
const CORE_COMMANDS =
  process.env.OCTAVIUS_CORE_COMMANDS ??
  join(ROOT, 'rust/engine/crates/octavius-core/src/commands.rs');
const UI_SRC = process.env.OCTAVIUS_UI_SRC ?? join(ROOT, 'apps/editor-ui/src');
const ALLOWLIST = process.env.OCTAVIUS_ALLOWLIST ?? join(HERE, 'bridge-wiring-allowlist.json');

const UI_EXT = new Set(['.ts', '.tsx', '.js', '.jsx', '.mjs']);
const SKIP_DIRS = new Set(['node_modules', '.next', 'dist', 'build', '.turbo', 'coverage']);

// ---------------------------------------------------------------------------
// Shell parsing
// ---------------------------------------------------------------------------

/** Every `fn octavius_*` defined in the shell: lib.rs itself PLUS the shell
 * source modules it re-exports commands from (e.g. preview_render/commands.rs,
 * whose fns surface in generate_handler! through a `use … ::{ … }` import in
 * lib.rs). A definition counts wherever it lives inside the shell crate —
 * the invariant stays "registered ⇒ defined SOMEWHERE in the shell", which is
 * strictly stronger than before, never weaker. */
function readAllDefinedCommands(src, srcDir) {
  const out = new Set();
  for (const m of src.matchAll(/\bfn\s+(octavius_[A-Za-z0-9_]+)\s*[(<]/g)) out.add(m[1]);
  for (const rel of readdirSync(srcDir, { recursive: true })) {
    const file = join(srcDir, rel);
    if (extname(file) !== '.rs' || file === src) continue;
    const moduleSrc = readFileSync(file, 'utf8');
    for (const m of moduleSrc.matchAll(/\bfn\s+(octavius_[A-Za-z0-9_]+)\s*[(<]/g)) out.add(m[1]);
  }
  return out;
}

/** The `tauri::generate_handler![ … ]` registration list. */
function readRegisteredCommands(src) {
  const start = src.indexOf('tauri::generate_handler![');
  if (start === -1) throw new Error('generate_handler![ … ] not found in app.rs');
  const open = src.indexOf('[', start);
  // The shell now declares the handler list inside a macro_rules! body, with
  // `#[cfg(...)]` attributes between entries. Find the bracket that actually
  // closes the handler list by depth, never the `]` of an attribute.
  let depth = 0;
  let close = -1;
  for (let i = open; i < src.length; i += 1) {
    if (src[i] === '[') depth += 1;
    else if (src[i] === ']') {
      depth -= 1;
      if (depth === 0) {
        close = i;
        break;
      }
    }
  }
  if (close === -1) throw new Error('unterminated generate_handler![ … ]');
  // Attributes are not commands; strip them so the first entry is not lost.
  const body = src.slice(open + 1, close).replace(/#\[[\s\S]*?\]/g, ' ');
  const out = new Set();
  for (const m of body.matchAll(/(octavius_[A-Za-z0-9_]+)/g)) out.add(m[1]);
  return out;
}

/**
 * Count `EditorCommand` enum variants, brace-depth aware.
 *
 * Appendix G.1 documents the trap: a naive `Name{`-only regex undercounts
 * (10 instead of 83) because variants are written `Name {` with a space and
 * `Name(` tuple-style. Walking brace depth and counting depth-1 separators is
 * immune to both spellings and to commas nested inside struct payloads.
 */
function countEditorCommandVariants(src) {
  const marker = 'pub enum EditorCommand {';
  const start = src.indexOf(marker);
  if (start === -1) throw new Error('`pub enum EditorCommand {` not found');
  let i = src.indexOf('{', start) + 1;
  let depth = 0;
  let count = 0;
  let seenTokenAtDepth1 = false;
  for (; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === '{') depth += 1;
    else if (ch === '}') {
      if (depth === 0) {
        if (seenTokenAtDepth1) count += 1; // last variant has no trailing comma
        break;
      }
      depth -= 1;
    } else if (ch === ',' && depth === 0) {
      if (seenTokenAtDepth1) count += 1;
      seenTokenAtDepth1 = false;
    } else if (depth === 0 && /[A-Za-z_]/.test(ch) && !seenTokenAtDepth1) {
      // Skip attributes (`#[serde(...)]`) and doc comments.
      const lineStart = src.lastIndexOf('\n', i) + 1;
      const line = src.slice(lineStart, src.indexOf('\n', i));
      if (!line.trimStart().startsWith('//') && !line.trimStart().startsWith('#')) {
        seenTokenAtDepth1 = true;
      }
    }
  }
  return count;
}

// ---------------------------------------------------------------------------
// UI scanning
// ---------------------------------------------------------------------------

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIRS.has(entry)) continue;
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) walk(full, out);
    else if (UI_EXT.has(entry.slice(entry.lastIndexOf('.')))) out.push(full);
  }
  return out;
}

// Matches `invoke(…)`, `invoke<T>(…)` and the project's own `invokeNative(…)`
// wrapper. The wrapper is matched explicitly because the UI reaches native
// commands through it — without this alternative, a call written as
// `invokeNative("octavius_x")` is invisible to the tripwire.
//
// `invokeNative` is listed rather than a general `invoke\w*` on purpose: a
// broader pattern would flag unrelated helpers that happen to take a string.
// **If a new wrapper name is introduced, add it here and to the negative tests.**
const INVOKE_RE = /invoke(?:Native)?\s*(?:<[^>]*>)?\s*\(\s*['"`]([A-Za-z0-9_:.|-]+)['"`]/g;
const TAURI_IMPORT_RE = /from\s+['"](@tauri-apps\/[^'"]+)['"]/g;
const OCTAVIUS_URL_RE = /['"`](octavius:\/\/[A-Za-z0-9_./-]*)['"`]/g;

/**
 * Tauri core-plugin commands have the form `plugin:<plugin>|<command>` — e.g.
 * `plugin:event|listen` (tauri/src/event/plugin.rs registers the core `event`
 * plugin's `listen`/`unlisten`/`emit`/`emit_to`).
 *
 * These are supplied by Tauri itself, so they can never appear in the shell's
 * `generate_handler![]`. Before this was modelled, a UI that called one produced
 * the misleading failure "the shell does not register it", and there was no way
 * to allow-list it at all (the stale-entry check rejected any key that was
 * neither `@tauri-apps/*`, `octavius://*` nor a registered `octavius_*`
 * command). A legitimate wired surface was therefore un-representable.
 *
 * They are NOT exempt: calling a plugin command is still a wired surface and
 * still needs an explicit, reviewable allow-list entry (I.10.2). Only the
 * "must be registered by the shell" check does not apply.
 *
 * NOTE: the `|` matters. `plugin:event` without it is malformed and is reported
 * as such rather than being silently truncated to a valid-looking plugin name.
 */
const CORE_PLUGIN_RE = /^plugin:[A-Za-z0-9_-]+\|[A-Za-z0-9_-]+$/;

/**
 * Strip comments so the scan counts CODE, not prose.
 *
 * The tripwire's job is "no *unwired* UI invocation". A mention inside a doc
 * comment is not an invocation — but every surface module documents its own
 * event name, so `octavius://x` and `invoke("x")` appear in comments constantly.
 * Counting them inflated the F.6 caller recount and made it move when someone
 * edited a comment (observed: adding one doc comment to a new consumer module
 * pushed the metric 19 → 20 while wiring nothing).
 *
 * Commented-out code is deliberately NOT treated as wired: it is not wired, so
 * it must not need an allow-list entry. If the only reference to an entry is
 * commented out, the stale-entry check correctly asks for its removal.
 *
 * Newlines are preserved (block comments are blanked character-for-character)
 * so the line numbers the gate prints in failures stay accurate.
 */
function stripComments(text) {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))
    .replace(/(^|[^:])\/\/.*$/gm, '$1 ');
}

function scanUi() {
  const invokes = [];
  const tauriImports = [];
  const urlScheme = [];
  for (const file of walk(UI_SRC)) {
    const text = stripComments(readFileSync(file, 'utf8'));
    const rel = relative(ROOT, file).replace(/\\/g, '/');
    for (const m of text.matchAll(INVOKE_RE)) {
      invokes.push({ file: rel, command: m[1], line: lineOf(text, m.index) });
    }
    // Frame acknowledgements invoke the native command through this adapter.
    for (const m of text.matchAll(/acknowledgeFrame\s*(?:<[^>]*>)?\s*\(\s*[^,]+,\s*['"`]((?:octavius_)[A-Za-z0-9_]+)['"`]/g)) {
      invokes.push({ file: rel, command: m[1], line: lineOf(text, m.index) });
    }
    for (const m of text.matchAll(TAURI_IMPORT_RE)) {
      tauriImports.push({ file: rel, module: m[1], line: lineOf(text, m.index) });
    }
    for (const m of text.matchAll(OCTAVIUS_URL_RE)) {
      urlScheme.push({ file: rel, url: m[1], line: lineOf(text, m.index) });
    }
  }
  return { invokes, tauriImports, urlScheme };
}

function lineOf(text, index) {
  let line = 1;
  for (let i = 0; i < index && i < text.length; i += 1) if (text[i] === '\n') line += 1;
  return line;
}

// ---------------------------------------------------------------------------
// Allow-list provability (GATE 1.6 / 1.7)
// ---------------------------------------------------------------------------

/**
 * The contract-test requirement, made machine-enforced.
 *
 * I.10.2 says every wired surface lands "with contract tests (App. H.11 wiring
 * set) + CI grep gate". Before this rule the gate enforced the *grep* half and
 * took the *test* half on trust: an entry could name any file — or no file at
 * all — and still pass. An assertion, not an enforcement.
 *
 * So an entry must now be PROVABLE:
 *   - `reason` and `ledger` are present and non-empty. The gate's own failure
 *     text already asks for "a reason + ledger anchor"; an entry without one is
 *     unreviewable, which defeats the point of a reviewable allow-list.
 *   - `contractTest` names a file that exists.
 *   - that file is a TEST file, not the module under test. Pointing the entry at
 *     the implementation would sail through a naive "does it mention the
 *     command?" check while proving nothing — a module always mentions its own
 *     command. The test-file shape is what makes the claim falsifiable.
 *   - the file references the surface key as a **quoted string literal**, in
 *     code (comments stripped, for the same reason `scanUi` strips them: a doc
 *     comment is prose, and prose is not proof).
 *
 * The quoted-literal form is deliberate rather than a bare `includes()`: it is
 * what a contract test actually does
 * (`assert.equal(calls[0].command, "octavius_render_frame")`), and unlike a
 * substring search it cannot be satisfied by a longer name that merely starts
 * with the key (`octavius_ping_extra` must not satisfy `octavius_ping`).
 */
const TEST_FILE_RE = /\.(test|spec)\.(ts|tsx|js|jsx|mjs)$/;

function escapeRegExp(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function quotedLiteralRe(key) {
  return new RegExp(`["'\`]${escapeRegExp(key)}["'\`]`);
}

function checkEntryProvability(key, entry) {
  const problems = [];
  const blank = (field) =>
    !entry || typeof entry[field] !== 'string' || entry[field].trim() === '';

  if (blank('reason')) problems.push('has no "reason" (an entry must be reviewable)');
  if (blank('ledger')) problems.push('has no "ledger" anchor');

  if (blank('contractTest')) {
    problems.push(
      'has no "contractTest" (I.10.2: every surface lands with contract tests)',
    );
    return problems;
  }

  const rel = entry.contractTest.replace(/\\/g, '/');
  if (rel.startsWith('/') || /^[A-Za-z]:/.test(rel) || rel.split('/').includes('..')) {
    problems.push(
      `names contractTest "${rel}", which resolves outside the repo — a contract test ` +
        `must be one of this project's own tests`,
    );
    return problems;
  }
  if (!TEST_FILE_RE.test(rel)) {
    problems.push(
      `names "${rel}" as its contractTest, which is not a test file ` +
        `(expected *.test.* / *.spec.*) — pointing at the module under test proves nothing`,
    );
    return problems;
  }

  const abs = resolve(ROOT, rel);
  if (!existsSync(abs)) {
    problems.push(`names contractTest "${rel}" but that file does not exist`);
    return problems;
  }

  if (!quotedLiteralRe(key).test(stripComments(readFileSync(abs, 'utf8')))) {
    problems.push(
      `names contractTest "${rel}" but that file never references "${key}" in code ` +
        `(a mention inside a comment does not count)`,
    );
  }
  return problems;
}

// ---------------------------------------------------------------------------
// Gate
// ---------------------------------------------------------------------------

function allowlistLabel() {
  return relative(ROOT, ALLOWLIST).replace(/\\/g, '/') || ALLOWLIST;
}

function loadAllowlist() {
  if (!existsSync(ALLOWLIST)) {
    return { version: 0, note: 'missing', wired: {} };
  }
  return JSON.parse(readFileSync(ALLOWLIST, 'utf8'));
}

function run() {
  const src = readFileSync(SHELL_LIB, 'utf8');
  const coreSrc = readFileSync(CORE_COMMANDS, 'utf8');
  const defined = readAllDefinedCommands(src, dirname(SHELL_LIB));
  const registered = readRegisteredCommands(src);
  const variants = countEditorCommandVariants(coreSrc);
  const ui = scanUi();
  const allow = loadAllowlist();
  const wiredKeys = new Set(Object.keys(allow.wired ?? {}));

  const failures = [];
  const warnings = [];

  // 1. Every handler entry must resolve to a defined fn.
  for (const name of registered) {
    if (!defined.has(name)) {
      failures.push(`registered but not defined: ${name} (generate_handler lists it, lib.rs has no fn)`);
    }
  }
  for (const name of defined) {
    if (!registered.has(name)) {
      warnings.push(`defined but not registered: ${name} (dead endpoint — wire it or delete it)`);
    }
  }

  // 2. No UI invocation of an unwired command.
  for (const hit of ui.invokes) {
    if (CORE_PLUGIN_RE.test(hit.command)) {
      // Tauri core plugin command: allow-listable, but never "registered".
      if (!wiredKeys.has(hit.command)) {
        failures.push(
          `${hit.file}:${hit.line} calls Tauri core plugin command "${hit.command}" but it is ` +
            `NOT in the wired-surface allowlist (${allowlistLabel()}) — add an entry with a ` +
            `reason + ledger anchor before wiring a surface (I.10.2).`,
        );
      }
      continue;
    }
    if (hit.command.startsWith('plugin:')) {
      failures.push(
        `${hit.file}:${hit.line} invokes "${hit.command}", which is not a valid Tauri plugin ` +
          `command — expected the form "plugin:<plugin>|<command>" (e.g. "plugin:event|listen").`,
      );
      continue;
    }
    if (!registered.has(hit.command)) {
      failures.push(
        `${hit.file}:${hit.line} invokes "${hit.command}" which the shell does not register`,
      );
    } else if (!wiredKeys.has(hit.command)) {
      failures.push(
        `${hit.file}:${hit.line} invokes "${hit.command}" but it is NOT in the ` +
          `wired-surface allowlist (${allowlistLabel()}) — add an entry with a reason + ` +
          `ledger anchor before wiring a surface (I.10.2: one surface per change).`,
      );
    }
  }

  // 3. Tauri imports and octavius:// usage are wiring too — same discipline.
  for (const hit of ui.tauriImports) {
    if (!wiredKeys.has(hit.module)) {
      failures.push(
        `${hit.file}:${hit.line} imports "${hit.module}" — add an allow-list entry ` +
          `before pulling a Tauri plugin into the UI (I.1 single-writer).`,
      );
    }
  }
  for (const hit of ui.urlScheme) {
    if (!wiredKeys.has(hit.url)) {
      failures.push(
        `${hit.file}:${hit.line} uses event "${hit.url}" — add an allow-list entry first.`,
      );
    }
  }

  // 4. Stale allow-list entries (drift in the other direction).
  for (const key of wiredKeys) {
    if (key.startsWith('@tauri-apps/') || key.startsWith('octavius://')) continue;
    if (CORE_PLUGIN_RE.test(key)) continue; // supplied by Tauri, not the shell
    if (!registered.has(key)) {
      failures.push(
        `allow-list names "${key}" but the shell does not register it (stale entry — remove it)`,
      );
    }
  }

  // 5. Unused allow-list entries. The tripwire must rot in neither direction: an
  // entry nothing references is a surface that was removed or never landed, and
  // leaving it in place would silently pre-authorize a future call.
  const referenced = new Set([
    ...ui.invokes.map((h) => h.command),
    ...ui.tauriImports.map((h) => h.module),
    ...ui.urlScheme.map((h) => h.url),
  ]);
  for (const key of wiredKeys) {
    if (!referenced.has(key)) {
      failures.push(
        `allow-list names "${key}" but no UI file references it ` +
          `(stale entry — remove it, or wire the surface it was reserved for)`,
      );
    }
  }

  // 6. Every allow-list entry must be provable — reason + ledger + a contract
  // test that exists and actually references the surface (GATE 1.6 / 1.7).
  // This is what stops an entry from being "wired and tested" by assertion.
  for (const [key, entry] of Object.entries(allow.wired ?? {})) {
    for (const problem of checkEntryProvability(key, entry)) {
      failures.push(`allow-list entry "${key}" ${problem}`);
    }
  }

  // 7. Bridge-caller recount (Appendix F.6).
  const bridgeCallers = ui.invokes.length + ui.tauriImports.length + ui.urlScheme.length;

  return {
    ok: failures.length === 0,
    failures,
    warnings,
    counts: {
      editorCommandVariants: variants,
      tauriCommandsDefined: defined.size,
      tauriCommandsRegistered: registered.size,
      bridgeCallers,
      allowlistedSurfaces: wiredKeys.size,
    },
  };
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

const args = process.argv.slice(2);
const asJson = args.includes('--json');
const recountOnly = args.includes('--recount');

let result;
try {
  result = run();
} catch (err) {
  console.error(`bridge-wiring-gate: ${err.message}`);
  process.exit(2);
}

if (asJson) {
  console.log(JSON.stringify(result, null, 2));
} else {
  const c = result.counts;
  console.log('bridge-wiring gate — ledger §10.5 / App. F.6 / GATE 1.1');
  console.log('-----------------------------------------------------');
  console.log(`EditorCommand variants      : ${c.editorCommandVariants}`);
  console.log(`Tauri commands defined      : ${c.tauriCommandsDefined}`);
  console.log(`Tauri commands registered   : ${c.tauriCommandsRegistered}`);
  console.log(`UI bridge callers           : ${c.bridgeCallers}`);
  console.log(`Allow-listed wired surfaces : ${c.allowlistedSurfaces}`);
  console.log('-----------------------------------------------------');
  if (result.warnings.length) {
    console.log(`\n${result.warnings.length} warning(s):`);
    for (const w of result.warnings) console.log(`  ! ${w}`);
  }
  if (result.ok) {
    console.log(
      recountOnly
        ? '\nOK (recount)'
        : '\nPASS — no unwired UI invocations; the tripwire is armed.',
    );
  } else {
    console.log(`\nFAIL — ${result.failures.length} problem(s):`);
    for (const f of result.failures) console.log(`  x ${f}`);
  }
}

process.exit(result.ok ? 0 : 1);
