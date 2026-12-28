#!/usr/bin/env node
/**
 * Engine workspace & vendored-dependency gate (Execution Order 01 invariants).
 *
 * WHY THIS EXISTS
 * ---------------
 * Execution Order 01 removed the unused vendored Transit DAW (31 `transit-*`
 * crates + `craft-docpath`) from the engine workspace and the Tauri shell, and
 * relocated the vendored cpal 0.16.0 fork byte-identically to `rust/vendor/cpal`.
 * The invariants that keep that cleanup from silently regressing are:
 *
 *   1. The engine workspace no longer lists the removed vendor members.
 *   2. Neither the engine nor the shell manifest declares a `transit-*` /
 *      `craft-docpath` dependency.
 *   3. Neither lockfile resolves a retired package; both still resolve `cpal`
 *      at version 0.16.0.
 *   4. Both `[patch.crates-io] cpal` tables point at the same relocated fork
 *      (`rust/vendor/cpal`), which exists and still declares cpal 0.16.0.
 *   5. The cpal fork tree is byte-for-byte the pinned snapshot: the gate hashes
 *      every file (sorted POSIX relative path + NUL + bytes + NUL). Upgrading or
 *      editing the fork must be a reviewed change to this gate, not a silent one.
 *   6. The `octavius-playback` audio-device interface is intact (optional cpal
 *      workspace dependency, `audio-device = ["cpal"]`, shell enables it).
 *   7. The four retained Transit attribution/licence records still exist and
 *      `TRANSIT-ATTRIBUTION.md` still matches the editor attribution baseline.
 *
 * This is a static gate: no cargo build, no network. It runs on every push/PR
 * alongside `cargo metadata --locked` / `cargo tree --locked` in the workflow.
 *
 * USAGE
 *   node scripts/ci/vendored-deps-gate.mjs             # check the repo
 *   node scripts/ci/vendored-deps-gate.mjs --self-test # negative + positive fixtures
 */

import { createHash } from 'node:crypto';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const DEFAULT_ROOT = resolve(HERE, '..', '..');

export const CPAL_TREE_SHA256 =
  // Includes the WASAPI queued-frame timestamp correction in 32ff96448.
  'a3899cedcf6e01e2af099a0aa46a7637bb00da0eff61d488995c24b5896c808b';
export const CPAL_FILE_COUNT = 89;
export const ENGINE_CPAL_PATCH = '../vendor/cpal';
export const SHELL_CPAL_PATCH = '../../../rust/vendor/cpal';
const RETIRED_PACKAGE = /^(transit-[a-z0-9-]+|craft-docpath)$/;

const ATTRIBUTION_RECORDS = [
  'rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md',
  'rust/engine/vendor/transit/TRANSIT-NOTICE.md',
  'rust/engine/vendor/transit/TRANSIT-LICENSE-MIT',
  'rust/engine/vendor/transit/TRANSIT-LICENSE-APACHE',
];

function sha256(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

function posix(p) {
  return p.split(sep).join('/');
}

function walkFiles(dir, base = dir) {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const abs = join(dir, name);
    if (statSync(abs).isDirectory()) out.push(...walkFiles(abs, base));
    else out.push(posix(relative(base, abs)));
  }
  return out;
}

/** Canonical digest over every file in a directory tree. */
export function treeDigest(dir) {
  if (!existsSync(dir)) return null;
  const files = walkFiles(dir).sort();
  const hash = createHash('sha256');
  for (const rel of files) {
    hash.update(rel);
    hash.update(Buffer.from([0]));
    hash.update(readFileSync(join(dir, rel)));
    hash.update(Buffer.from([0]));
  }
  return { digest: hash.digest('hex'), files: files.length };
}

function tomlSection(text, header) {
  const escaped = header.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const re = new RegExp(`^\\s*\\[${escaped}\\]\\s*$`, 'm');
  const m = re.exec(text);
  if (!m) return null;
  const rest = text.slice(m.index + m[0].length);
  const next = /^\s*\[/m.exec(rest);
  return next ? rest.slice(0, next.index) : rest;
}

function tomlArraySection(text, key) {
  const m = new RegExp(`^\\s*${key}\\s*=\\s*\\[`, 'm').exec(text);
  if (!m) return null;
  const start = m.index + m[0].length;
  const end = text.indexOf(']', start);
  return end < 0 ? null : text.slice(start, end);
}

function lockPackages(text) {
  const out = new Map();
  const blocks = text.split('[[package]]').slice(1);
  for (const block of blocks) {
    const name = /^\s*name\s*=\s*"([^"]+)"/m.exec(block);
    const version = /^\s*version\s*=\s*"([^"]+)"/m.exec(block);
    if (name && version) out.set(name[1], version[1]);
  }
  return out;
}

/**
 * @param {string} root repository root
 * @param {{cpalDigest?: string, cpalFileCount?: number}} [opts]
 * @returns {{ok: boolean, errors: string[], checks: string[]}}
 */
export function runGate(root, opts = {}) {
  const expectedDigest = opts.cpalDigest ?? CPAL_TREE_SHA256;
  const expectedFiles = opts.cpalFileCount ?? CPAL_FILE_COUNT;
  const errors = [];
  const checks = [];
  const fail = (msg) => errors.push(msg);
  const pass = (msg) => checks.push(msg);
  const text = (rel) => {
    const abs = join(root, rel);
    if (!existsSync(abs)) {
      fail(`missing required file: ${rel}`);
      return null;
    }
    return readFileSync(abs, 'utf8');
  };

  // 1-4. Engine manifest
  const engineToml = text('rust/engine/Cargo.toml');
  if (engineToml !== null) {
    const members = tomlArraySection(engineToml, 'members');
    if (members === null) fail('rust/engine/Cargo.toml: members array not found');
    else if (/vendor\/transit|craft-docpath/.test(members)) {
      fail('rust/engine/Cargo.toml: retired Transit/craft-docpath workspace member is back');
    } else pass('engine workspace has no retired Transit/craft-docpath members');

    const patch = tomlSection(engineToml, 'patch.crates-io');
    const cpalPath = patch && /cpal\s*=\s*\{\s*path\s*=\s*"([^"]+)"/.exec(patch);
    if (!cpalPath) fail('rust/engine/Cargo.toml: [patch.crates-io] cpal path not found');
    else if (cpalPath[1] !== ENGINE_CPAL_PATCH) {
      fail(`rust/engine/Cargo.toml: cpal patch path is "${cpalPath[1]}", expected "${ENGINE_CPAL_PATCH}"`);
    } else pass(`engine cpal patch path = ${ENGINE_CPAL_PATCH}`);
  }

  // 2-4. Shell manifest
  const shellToml = text('apps/desktop/src-tauri/Cargo.toml');
  if (shellToml !== null) {
    const retiredDep = /^\s*(transit-[a-z0-9-]+|craft-docpath)\s*=/m.exec(shellToml);
    if (retiredDep) {
      fail(`apps/desktop/src-tauri/Cargo.toml: retired dependency "${retiredDep[1]}" is back`);
    } else pass('shell manifest declares no retired Transit/craft-docpath dependencies');

    const patch = tomlSection(shellToml, 'patch.crates-io');
    const cpalPath = patch && /cpal\s*=\s*\{\s*path\s*=\s*"([^"]+)"/.exec(patch);
    if (!cpalPath) fail('apps/desktop/src-tauri/Cargo.toml: [patch.crates-io] cpal path not found');
    else if (cpalPath[1] !== SHELL_CPAL_PATCH) {
      fail(`apps/desktop/src-tauri/Cargo.toml: cpal patch path is "${cpalPath[1]}", expected "${SHELL_CPAL_PATCH}"`);
    } else pass(`shell cpal patch path = ${SHELL_CPAL_PATCH}`);

    if (!/octavius-playback\s*=\s*\{[^}]*features\s*=\s*\[\s*"audio-device"\s*\]/.test(shellToml)) {
      fail('apps/desktop/src-tauri/Cargo.toml: octavius-playback no longer enables feature "audio-device"');
    } else pass('shell enables octavius-playback feature "audio-device"');
  }

  // 4-5. cpal fork manifest + content digest
  const cpalManifest = text('rust/vendor/cpal/Cargo.toml');
  if (cpalManifest !== null) {
    const name = /^\s*name\s*=\s*"([^"]+)"/m.exec(cpalManifest);
    const version = /^\s*version\s*=\s*"([^"]+)"/m.exec(cpalManifest);
    if (!name || name[1] !== 'cpal') fail('rust/vendor/cpal/Cargo.toml: package name is not "cpal"');
    else if (!version || version[1] !== '0.16.0') {
      fail(`rust/vendor/cpal/Cargo.toml: cpal version is "${version ? version[1] : '?'}", expected "0.16.0"`);
    } else pass('cpal fork declares name cpal, version 0.16.0');
  }
  const tree = treeDigest(join(root, 'rust/vendor/cpal'));
  if (!tree) fail('missing directory: rust/vendor/cpal');
  else if (tree.files !== expectedFiles) {
    fail(`rust/vendor/cpal: ${tree.files} files, expected ${expectedFiles} (fork must stay byte-identical)`);
  } else if (tree.digest !== expectedDigest) {
    fail(`rust/vendor/cpal: tree digest ${tree.digest} != pinned ${expectedDigest}`);
  } else pass(`cpal fork tree matches pinned digest (${tree.files} files)`);

  // 3. Lockfiles
  for (const [label, rel] of [
    ['engine', 'rust/engine/Cargo.lock'],
    ['shell', 'apps/desktop/src-tauri/Cargo.lock'],
  ]) {
    const lock = text(rel);
    if (lock === null) continue;
    const packages = lockPackages(lock);
    const retired = [...packages.keys()].filter((n) => RETIRED_PACKAGE.test(n));
    if (retired.length) {
      fail(`${rel}: retired package(s) resolved: ${retired.join(', ')}`);
    } else pass(`${label} lockfile resolves no retired Transit/craft-docpath packages`);
    if (packages.get('cpal') !== '0.16.0') {
      fail(`${rel}: cpal is not locked at 0.16.0 (got ${packages.get('cpal') ?? 'missing'})`);
    } else pass(`${label} lockfile still locks cpal 0.16.0`);
  }

  // 6. audio-device interface preserved
  const playbackToml = text('rust/engine/crates/octavius-playback/Cargo.toml');
  if (playbackToml !== null) {
    if (!/^\s*cpal\s*=\s*\{[^}]*optional\s*=\s*true[^}]*\}/m.test(playbackToml)) {
      fail('octavius-playback: optional cpal dependency is missing');
    } else if (!/^\s*audio-device\s*=\s*\[\s*"cpal"\s*\]/m.test(playbackToml)) {
      fail('octavius-playback: feature audio-device = ["cpal"] is missing');
    } else pass('octavius-playback keeps optional cpal + audio-device = ["cpal"]');
  }

  // 7. Attribution records retained and matching the editor baseline
  for (const rel of ATTRIBUTION_RECORDS) {
    if (!existsSync(join(root, rel))) fail(`missing retained attribution record: ${rel}`);
  }
  const attrRel = ATTRIBUTION_RECORDS[0];
  if (existsSync(join(root, attrRel))) {
    const attrText = readFileSync(join(root, attrRel), 'utf8');
    if (!attrText.includes('# Attribution')) fail(`${attrRel}: lost required "# Attribution" marker`);
    const baselineText = text('apps/editor-ui/tests/fixtures/naming/attribution-baseline.json');
    if (baselineText !== null) {
      try {
        const baseline = JSON.parse(baselineText);
        const expected = baseline[attrRel]?.sha256;
        const actual = sha256(readFileSync(join(root, attrRel)));
        if (!expected) fail(`attribution baseline has no entry for ${attrRel}`);
        else if (expected !== actual) fail(`${attrRel}: sha256 differs from attribution baseline`);
        else pass('retained TRANSIT-ATTRIBUTION.md matches attribution baseline');
      } catch (e) {
        fail(`attribution baseline is not valid JSON: ${e.message}`);
      }
    }
  }

  return { ok: errors.length === 0, errors, checks };
}

function printResult(label, result) {
  console.log(`\n[${label}] ${result.ok ? 'PASS' : 'FAIL'}`);
  for (const c of result.checks) console.log(`  ok   ${c}`);
  for (const e of result.errors) console.log(`  FAIL ${e}`);
}

function writeFixture(root) {
  const put = (rel, content) => {
    const abs = join(root, rel);
    mkdirSync(dirname(abs), { recursive: true });
    writeFileSync(abs, content, 'utf8');
  };
  put('rust/engine/Cargo.toml', '[workspace]\nmembers = [\n    "crates/a",\n]\n\n[patch.crates-io]\ncpal = { path = "../vendor/cpal" }\n');
  put('apps/desktop/src-tauri/Cargo.toml', '[package]\nname = "fixture"\nversion = "0.0.0"\n\n[dependencies]\noctavius-playback = { path = "../../../rust/engine/crates/octavius-playback", features = ["audio-device"] }\n\n[patch.crates-io]\ncpal = { path = "../../../rust/vendor/cpal" }\n');
  put('rust/vendor/cpal/Cargo.toml', '[package]\nname = "cpal"\nversion = "0.16.0"\n');
  put('rust/vendor/cpal/src/lib.rs', '// fixture\n');
  put('rust/engine/crates/octavius-playback/Cargo.toml', '[package]\nname = "octavius-playback"\nversion = "0.1.0"\n\n[dependencies]\ncpal = { workspace = true, optional = true }\n\n[features]\naudio-device = ["cpal"]\n');
  put('rust/engine/Cargo.lock', '[[package]]\nname = "cpal"\nversion = "0.16.0"\n');
  put('apps/desktop/src-tauri/Cargo.lock', '[[package]]\nname = "cpal"\nversion = "0.16.0"\n');
  const attribution = '# Attribution\n\nfixture record\n';
  put('rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md', attribution);
  put('rust/engine/vendor/transit/TRANSIT-NOTICE.md', 'notice\n');
  put('rust/engine/vendor/transit/TRANSIT-LICENSE-MIT', 'MIT\n');
  put('rust/engine/vendor/transit/TRANSIT-LICENSE-APACHE', 'Apache\n');
  put(
    'apps/editor-ui/tests/fixtures/naming/attribution-baseline.json',
    JSON.stringify({
      'rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md': {
        sha256: sha256(Buffer.from(attribution)),
        size: Buffer.byteLength(attribution),
      },
    }),
  );
}

function selfTest() {
  let failures = 0;
  const assert = (name, cond) => {
    console.log(`  ${cond ? 'ok  ' : 'FAIL'} ${name}`);
    if (!cond) failures += 1;
  };
  const withFixture = (mutate, expectOk) => {
    const root = mkdtempSync(join(tmpdir(), 'octavius-gate-'));
    try {
      writeFixture(root);
      const tree = treeDigest(join(root, 'rust/vendor/cpal'));
      if (mutate) mutate(root);
      const opts = { cpalDigest: tree.digest, cpalFileCount: tree.files };
      const res = runGate(root, opts);
      if (res.ok !== expectOk) {
        console.log(`    expected ok=${expectOk}, got errors: ${res.errors.join(' | ')}`);
      }
      return res.ok === expectOk;
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  };
  const edit = (root, rel, fn) => {
    const abs = join(root, rel);
    writeFileSync(abs, fn(readFileSync(abs, 'utf8')), 'utf8');
  };

  console.log('self-test: fixture scenarios');
  assert('clean fixture passes', withFixture(null, true));
  assert(
    'retired workspace member fails',
    withFixture((r) => edit(r, 'rust/engine/Cargo.toml', (t) => t.replace('"crates/a",', '"crates/a",\n    "vendor/transit/crates/transit-*",')), false),
  );
  assert(
    'retired shell dependency fails',
    withFixture((r) => edit(r, 'apps/desktop/src-tauri/Cargo.toml', (t) => t.replace('[dependencies]', '[dependencies]\ntransit-audio-wasapi = { path = "../x" }')), false),
  );
  assert(
    'wrong cpal patch path fails',
    withFixture((r) => edit(r, 'rust/engine/Cargo.toml', (t) => t.replace('../vendor/cpal', 'vendor/transit/crates/cpal')), false),
  );
  assert(
    'retired package in lockfile fails',
    withFixture((r) => edit(r, 'rust/engine/Cargo.lock', (t) => `${t}\n[[package]]\nname = "transit-dsp"\nversion = "0.7.2"\n`), false),
  );
  assert(
    'cpal fork modification fails digest',
    withFixture((r) => writeFileSync(join(r, 'rust/vendor/cpal/src/lib.rs'), '// changed\n'), false),
  );
  assert(
    'extra file in cpal fork fails',
    withFixture((r) => writeFileSync(join(r, 'rust/vendor/cpal/src/extra.rs'), '// extra\n'), false),
  );
  assert(
    'tampered attribution record fails',
    withFixture((r) => writeFileSync(join(r, 'rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md'), '# Attribution\n\ntampered\n'), false),
  );
  assert(
    'audio-device feature removal fails',
    withFixture((r) => edit(r, 'rust/engine/crates/octavius-playback/Cargo.toml', (t) => t.replace('audio-device = ["cpal"]', 'audio-device = []')), false),
  );

  console.log(`\nself-test: ${failures === 0 ? 'PASS' : `FAIL (${failures} scenario(s))`}`);
  return failures === 0;
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  if (process.argv.includes('--self-test')) {
    process.exit(selfTest() ? 0 : 1);
  }
  const root = process.env.OCTAVIUS_ROOT ? resolve(process.env.OCTAVIUS_ROOT) : DEFAULT_ROOT;
  const result = runGate(root);
  printResult(root, result);
  if (result.ok) console.log('\nVendored dependency gate: PASS');
  else {
    console.error(`\nVendored dependency gate: FAIL (${result.errors.length} violation(s))`);
    process.exit(1);
  }
}
