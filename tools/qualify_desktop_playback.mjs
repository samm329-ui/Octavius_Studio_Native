// Attach to an isolated Octavius WebView2 CDP endpoint. No project edits.
// node tools/qualify_desktop_playback.mjs --endpoint http://127.0.0.1:9222 --output run.jsonl --seconds 30 --control
// Without --control this only observes the current transport.
import fs from 'node:fs';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const value = (flag, fallback) => {
  const i = args.indexOf(flag);
  return i < 0 ? fallback : args[i + 1];
};
const endpoint = value('--endpoint', 'http://127.0.0.1:9222');
const output = value('--output', null);
const loopbackOutput = value('--loopback-output', null);
const seconds = Number(value('--seconds', '30'));
const control = args.includes('--control');
const uiTransport = args.includes('--ui-transport');
const activeEdits = args.includes('--active-edits');
const projectPath = value('--project', null);
const startMs = Number(value('--start-ms', '1000'));
if (projectPath && !args.includes('--isolated-profile')) throw new Error('Project injection requires --isolated-profile');
if (activeEdits && (!projectPath || !control)) throw new Error('Active edits require an isolated controlled project');
if (!Number.isFinite(startMs) || startMs < 0) throw new Error('Invalid --start-ms');
if (!output || !Number.isFinite(seconds) || seconds <= 0) throw new Error('Provide --output and a positive --seconds');
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const targets = await (await fetch(`${endpoint}/json`)).json();
const pages = targets.filter(t => t.type === 'page' && t.webSocketDebuggerUrl &&
  (t.url.startsWith('tauri://') || t.url.includes('localhost:3001') || t.url.includes('tauri.localhost')));
if (pages.length !== 1) throw new Error(`Expected one Octavius page, found ${pages.length}`);
const ws = new WebSocket(pages[0].webSocketDebuggerUrl);
await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
let id = 0;
const pending = new Map();
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  const p = pending.get(m.id);
  if (p) { pending.delete(m.id); clearTimeout(p.timer); m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result); }
};
function send(method, params) {
  return new Promise((resolve, reject) => {
    const n = ++id;
    const timer = setTimeout(() => { pending.delete(n); reject(new Error(`${method} timed out`)); }, 15000);
    pending.set(n, { resolve, reject, timer });
    ws.send(JSON.stringify({ id: n, method, params }));
  });
}
async function invoke(command, payload = {}) {
  const expression = `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)},${JSON.stringify(payload)})`;
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
  return r.result.value;
}
async function evaluate(expression) {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
  return r.result.value;
}
async function toggleUiPlayback() {
  await evaluate('document.activeElement?.blur()');
  const key = { key: ' ', code: 'Space', windowsVirtualKeyCode: 32, nativeVirtualKeyCode: 32 };
  await send('Input.dispatchKeyEvent', { type: 'keyDown', ...key, text: ' ' });
  await send('Input.dispatchKeyEvent', { type: 'keyUp', ...key });
}
if (projectPath) {
  const project = JSON.parse(fs.readFileSync(projectPath, 'utf8'));
  const readyDeadline = Date.now() + 60000;
  let storageReady = false;
  let lastReadiness = null;
  while (Date.now() < readyDeadline) {
    try {
      lastReadiness = await evaluate(`(() => {
        let storage = false;
        try { storage = !!window.localStorage; } catch {}
        return { href: location.href, ready: document.readyState,
          title: document.title, storage, tauri: !!window.__TAURI_INTERNALS__ };
      })()`);
      if (lastReadiness?.storage && lastReadiness?.tauri && lastReadiness.ready === 'complete') {
        storageReady = true;
        break;
      }
    } catch (error) { lastReadiness = String(error); }
    await sleep(500);
  }
  if (!storageReady) {
    ws.close();
    throw new Error(`Desktop page did not become ready: ${JSON.stringify(lastReadiness)}`);
  }
  await evaluate(`localStorage.setItem('acs_project_v1', ${JSON.stringify(JSON.stringify(project))})`);
  await send('Page.reload');
  const deadline = Date.now() + 90000;
  let loaded = false;
  while (Date.now() < deadline) {
    try {
      const native = await invoke('octavius_get_project');
      if (native?.id === project.id &&
          Object.keys(native.clips || {}).length === Object.keys(project.clips || {}).length) {
        loaded = true;
        break;
      }
    } catch {}
    await sleep(500);
  }
  if (!loaded) throw new Error('Native project hydration did not complete');
}
const fd = fs.openSync(output, 'w');
const record = row => fs.writeSync(fd, `${JSON.stringify({ at: new Date().toISOString(), ...row })}\n`);
let restore = null;
let restoreVolume = null;
let loopback = null;
let loopbackStop = null;
try {
  const original = await invoke('octavius_playback_get_transport');
  if (control && original.playing) throw new Error('Pause the isolated session before running with --control');
  record({ event: 'start', control, transport: original });
  if (loopbackOutput) {
    const token = `${process.pid}-${Date.now()}`;
    const ready = `${loopbackOutput}.${token}.ready`;
    loopbackStop = `${loopbackOutput}.${token}.stop`;
    const log = fs.openSync(`${loopbackOutput}.stderr.log`, 'w');
    loopback = spawn(process.env.PYTHON || 'python', [
      fileURLToPath(new URL('./measure_wasapi_loopback.py', import.meta.url)),
      '--output', loopbackOutput, '--seconds', String(seconds + 90),
      '--ready-file', ready, '--stop-file', loopbackStop
    ], { stdio: ['ignore', 'ignore', log], windowsHide: true });
    fs.closeSync(log);
    let spawnError = null;
    loopback.on('error', error => { spawnError = error; });
    const deadline = Date.now() + 15000;
    while (!fs.existsSync(ready)) {
      if (spawnError || loopback.exitCode !== null || Date.now() > deadline)
        throw new Error(`WASAPI loopback did not start: ${spawnError || loopback.exitCode}`);
      await sleep(50);
    }
    fs.unlinkSync(ready);
    record({ event: 'loopback_started' });
  }
  if (control) {
    const position = Number(original.playhead_ms ?? original.playheadMs);
    if (!Number.isFinite(position)) throw new Error('Unknown transport position');
    restore = position;
    if (activeEdits) {
      const project = await invoke('octavius_get_project');
      restoreVolume = Number(project.masterVolume ?? 1);
    }
    if (projectPath) await invoke('octavius_playback_seek', { timeMs: startMs, origin: 'qualification-start' });
    const before = await invoke('octavius_perf_snapshot');
    const sinkPresentations = p => (p['render-loop.native-presented'] ?? 0) + (p['frame.presented'] ?? 0);
    const started = performance.now();
    if (uiTransport) await toggleUiPlayback();
    else await invoke('octavius_playback_play');
    const startSignal = value('--start-signal', null);
    if (startSignal) fs.writeFileSync(startSignal, 'started\n');
    let first = null;
    let firstPresentation = null;
    while (performance.now() - started < 15000) {
      const perf = await invoke('octavius_perf_snapshot');
      if (first === null && (perf['ring.published'] ?? 0) > (before['ring.published'] ?? 0)) {
        first = performance.now() - started;
      }
      if (firstPresentation === null && sinkPresentations(perf) > sinkPresentations(before))
        firstPresentation = performance.now() - started;
      if (first !== null && firstPresentation !== null) break;
      await sleep(25);
    }
    record({ event: 'first_new_frame', observed_ms: first });
    record({ event: 'first_sink_presented', observed_ms: firstPresentation });
    if (first === null || firstPresentation === null ||
        !(await invoke('octavius_playback_get_transport')).playing)
      throw new Error('Playback did not start or produce a native preview frame');
  }
  const until = Date.now() + seconds * 1000;
  let nextEdit = Date.now() + 5000;
  let editIndex = 0;
  while (Date.now() < until) {
    if (activeEdits && Date.now() >= nextEdit) {
      const volume = editIndex % 2 ? restoreVolume : Math.min(restoreVolume, 0.8);
      const accepted = await invoke('octavius_dispatch', {
        command: { type: 'SET_PROJECT_MASTER_VOLUME', payload: { volume } }
      });
      if (!accepted) throw new Error('Qualification volume edit rejected');
      if (editIndex % 2 === 0) {
        const timeMs = startMs + (editIndex % 6 + 1) * 1000;
        await invoke('octavius_playback_seek', { timeMs, origin: 'qualification-active-seek' });
        record({ event: 'active_seek', timeMs });
      }
      record({ event: 'active_volume_edit', volume, accepted });
      editIndex++;
      nextEdit += 5000;
    }
    const [transport, perf, preview] = await Promise.all([
      invoke('octavius_playback_get_transport'), invoke('octavius_perf_snapshot'),
      invoke('octavius_preview_presentation_status')
    ]);
    record({ event: 'sample', transport, perf, preview });
    await sleep(1000);
  }
} finally {
  try {
    if (restoreVolume !== null) {
      await invoke('octavius_dispatch', {
        command: { type: 'SET_PROJECT_MASTER_VOLUME', payload: { volume: restoreVolume } }
      });
    }
    if (restore !== null) {
      if (uiTransport && (await invoke('octavius_playback_get_transport')).playing) await toggleUiPlayback();
      else await invoke('octavius_playback_pause');
      await invoke('octavius_playback_seek', { timeMs: restore, origin: 'qualification-restore' });
    }
  } finally {
    if (loopback && loopbackStop && loopback.exitCode === null) {
      fs.writeFileSync(loopbackStop, '');
      for (let i = 0; i < 100 && loopback.exitCode === null; i++) await sleep(50);
      if (loopback.exitCode === null) loopback.kill();
      if (fs.existsSync(loopbackStop)) fs.unlinkSync(loopbackStop);
    }
    fs.closeSync(fd); ws.close();
  }
}
