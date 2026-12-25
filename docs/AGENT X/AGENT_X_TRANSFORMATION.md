Bottom line
Agent X has not changed materially since the last inspection, but the rest of Octavius Studio has moved well ahead of it. The current live system now has 274 native Tauri commands across 17 domains, native project persistence, Source Monitor, “Clip this video”, Audio Lab, mask segmentation/trancing, scopes, export queue, rendering profiles, preview rendering, recovery/VCS internals, clipboard/effect/keyframe native commands, and OAMR resource management — while Agent X is still the same 184-tool / 187-capability registry (43 approval-gated, 17 profiles, 56 slash commands).
So the correct goal now is:
Turn Agent X into a deterministic editing harness whose model is replaceable, whose tools cover 100% of current editor + native + external capabilities, whose execution is transactional/verifiable, and whose security boundaries are enforced by the harness — not by prompt instructions.
1. Current verified snapshot (24 Dec 2026)
- Repo HEAD: fad4551e5 on production-readiness.
- Agent X registry (re-run today): 184 tools, 187 capability rows (184 implemented, 3 ui-only), 43 approval-gated, 17 tool profiles, 56 slash commands.
- AI code last substantive change: 16 Dec; native/UI architecture changed through 22–24 Dec (including OAMR/matte cache fixes and the master system reconstruction audit).
- Current native surface: 274 IPC commands, including commands Agent X does not use at all:
- octavius_source_* (Source Monitor)
- octavius_clipping_* (“Clip this video”)
- octavius_audio_lab_process/apply
- octavius_captions_probe/status/download/import/generate/cancel_*
- octavius_mask_segment_frame/refine_matte/track_sequence/invalidate_range
- octavius_compute_scopes, octavius_preview_readback, octavius_preview_render_*, octavius_preview_config
- octavius_export_start/capabilities/status/cancel/clear/save
- octavius_project_save/load/save_copy/save_current/new_project/recovery
- octavius_clipboard_copy/paste/cut, octavius_effect_copy/paste, native keyframe/mask/clipboard commands
- 34 octavius_vcs_* commands
- Current registries: 122 video effects (105 enabled), 46 audio effects (44 production, 43 chainable production), 67 transitions (52 enabled, but capability spec specs/capabilities/effects.json currently qualifies only 10), 125 fonts, 31 caption templates.
- Current rendering system: RGBA8/FP16 profiles, effect-capability manifest, qualified transition manifest, OAMR resource-pressure system.
- Current VCS status: library is complete, but VCS_ENABLED = false in production shell (state/core.rs:44).
- Current UI Save/Open is now real native persistence (nativePersistenceClient), but Agent X’s old capability map still labels save/new/open ui-only from the old localStorage era — stale registry.
Key finding: the native system has outgrown Agent X’s capability map. The next work is not “add a few more prompts”; it is registry reconciliation + harness hardening.
2. What “harness, not LLM” must mean in Octavius
The LLM must only choose what to do next. The harness must own:
 1. Deterministic planning/routing — capability planner, tool profiles, scope/task state.
 2. Canonical capability registry — every editable capability, tool, engine API, native IPC command, approval, undo, verification, profile, and status.
 3. Context engine — project digest, task context, pending clarifications, selected entities, summaries/compaction, budget.
 4. Execution engine — tool dispatcher → dispatch-editor/native authority; no direct store mutations, no arbitrary IPC.
 5. Verification engine — mandatory postcondition re-read, never trusting ok: true.
 6. Job manager — long-running native jobs (export, transcription, clipping, Audio Lab, matte tracking, preview render, versions) with id, progress, cancel, status, result validation.
 7. Checkpoint & history engine — per-request checkpoint, task-level undo/redo, native undo/redo, optional VCS snapshots.
 8. Permission/approval engine — central policy derived from registry; read-only/plan/edit/auto modes, destructive/external gates.
 9. Memory/skills — modes, reusable skills, project/brand preferences.
10. External sandbox — browser/research/downloads, stock media, connector export, credentials.
11. Observability — redacted trace of every step, tool call, latency, failure, cost, verification evidence.
12. Provider gateway — one active model/key per session via Rust vault; model-agnostic capability discovery.
3. Mandatory capability contract — Agent X must not be able to “escape” these
Every row must eventually have tool + schema + preconditions + approval class + verification + undo/transaction + profile + audit + tests. Anything not exposed must be explicitly internal or ui-only with a tested reason.
#	Mandatory domain	What the agent must be able to do	Current state
M1	Project & session lifecycle	New/open/save/save-as/save-copy, project summary, project settings, rename, autosave/recovery list + recover/discard, current revision/file state	⚠️ Read-only summary exists; save/new/open wrongly ui-only; native commands exist; no recovery/settings/rename tools
M2	Media acquisition & library	Import files/folders, probe metadata, list/search assets, folders/rename/move/remove, extract audio, relink/reconcile, review flags, download→import with provenance/hash	⚠️ Core import/folders/rename/remove covered; missing probe/relink/review/extract-audio tool
M3	Timeline edit grammar	Transport/selection, tracks, add/trim/split/ripple/move/copy/cut/paste/duplicate/merge/unmerge/link/unlink/enable/label/rename, speed & time remap, markers/work area, snap/guides, source insert/overwrite, bulk collections	⚠️ Strong core; missing clip copy/cut/paste, source insert/overwrite, edge/ripple trim depth, snap/guides, native clipboard coverage
M4	Effects, transitions, keyframes	List/apply/update/remove/toggle effects, reorder applied stack, effect/audio presets, transitions list/apply/update/remove, applied-transition discovery, keyframes/curves/Bezier/easing, capability/profile-aware execution	⚠️ Broad core; missing reorder/presets; transitions update/remove require unknown IDs; stale “104” counts; not consulting effect/transition capability manifest/profile constraints
M5	Masks, rotoscope, matte intelligence	Ellipse/rect/circle/polygon/pen/Bezier, prompt-based segmentation, matte refine, mask tracking/cancel/status, rotoscope auto-mask/brush/apply, text-behind-subject, invalidation	❌ Only ellipse/rect currently; native segmentation/tracking/rotoscope commands exist
M6	Text, captions, fonts, transcription	Text/caption add/edit, word-level timing/styling, 31 caption templates, SRT/VTT import/export, 125-font catalog search/validation, text quick presets, transcription model status/download/cancel + language support	⚠️ Basic text/caption + animations covered; templates/import/fonts/model management/word-level editing missing; language limited to hi/en/hinglish
M7	Color, grading, scopes, QA	Lumetri/global grading, LUT options, blend modes, video scopes readout, frame readback, black-frame/clipping/QA preflight, rendering-profile awareness (RGBA8/FP16)	⚠️ Grading strong; scopes/readback/profile/QA tools missing; LUT catalog not exposed
M8	Audio	Clip/video audio effects, fades, ducking, loudness/true-peak/stereo analysis, session health, Audio Lab process/apply, track-level/range effects & range edit ops, automation lanes, master volume, time stretch/pitch	⚠️ Clip-level DSP strong; Audio Lab, track/range, master, range edit ops missing
M9	Preview, render, export, delivery	Preview/playback, preview config/profile, cache/preview render generate/status/cancel/clear, export capabilities + full configuration + presets + queue + status/cancel/save/clear, artifact validation, connector export, historical export	⚠️ Only export trigger + connector modal; cannot configure/status/cancel/verify export; no preview render/cache/profile tools
M10	Source Monitor & clipping	Open source asset, source transport, in/out points, source markers/review, patch/insert/overwrite editing; “Clip this video” start/status/cancel/results/delete/import + candidate details	❌ Completely absent from Agent X despite native commands + UI being present
M11	History, VCS, recovery	120-step native undo/redo, task undo/redo, per-run checkpoint/restore, save version/list/compare/restore/branch/combine/revert/cherry-pick/milestones/recovery/integrity/GC	❌ Only undo/redo + agent task undo/redo; VCS disabled and unexposed
M12	External research & acquisition	Owned browser session/perception/act/tabs/downloads, deterministic research coordinator, web search (no key), local DOM extraction, Pexels stock search (session BYOK), download→import→timeline, provenance/license	✅ Strong existing coverage (52 capabilities, 45 browser-profile tools); must keep parity with current native browser commands
M13	Vision & verification	Capture real preview frame for vision models, vision status, automated visual/audio QA checks, pre-export preflight, compare against intent, readback	⚠️ inspect_frame exists; no systematic QA/preflight tool loop
M14	Harness meta & control	Capability/tool discovery, plan/list tasks, pending clarifications, cancel/stop/resume, job list, diagnostics, usage/cost, skills/modes, context inspection, error taxonomy, subagent/worker control	⚠️ Good start (planner/profiles/approvals/run states/pending tasks/skills/usage/context) but no durable sessions/checkpoints/job manager/plan-diff/subagents/tool discovery
4. Mandatory execution rules (non-negotiable invariants)
 1. Coverage gate: every human-editable capability and every state-changing native command must map to either an agent tool or an explicit internal/ui-only classification. Adding UI/native capability without registry entry must fail tests.
 2. Single authority: all mutations go through the editor dispatch facade / native store; agent tools never mutate Zustand/engine state directly and never call arbitrary invokeNative commands.
 3. Verify by re-read: every mutating tool re-reads state and returns evidence. Replace static verified: true returns.
 4. Approval by registry: approval is metadata on the tool, not a model decision; destructive, irreversible, external, file-system, download, import, project-destroying and export-overwrite actions are gated.
 5. Clarify, never guess: missing user-choice values, ambiguous clips/assets/transitions, and stale revisions return structured needsInput / conflicts without mutating.
 6. Transaction/checkpoint: one user request = one logical transaction with task undo; checkpoint before multi-step edits; long runs resumable.
 7. Async job contract: every long-running native operation returns a job ID, streams progress, supports cancel, exposes status/results, and is not reported complete until validation succeeds.
 8. Capability/profile-aware tools: effects/transitions/text/masks validate against native capability manifest and rendering profile; reject unsupported operations explicitly instead of silently falling back.
 9. Source-of-truth generated metadata: counts/descriptions/schemas derive from canonical registries (capability-map, specs/capabilities/effects.json, effect manifest, transition registry) — no hardcoded “104”, “18”, etc.
10. Model-agnostic: tool calling required; non-tool models chat-only; vision optional; provider/model capabilities probed and cached; no provider-specific behavior inside tools.
11. Honest reporting: no success claim without tool result + verification; expose partial/failed/cancelled explicitly.
12. Budgeted runtime: steps, tokens, time, job concurrency and memory-aware admission; cancellation kills model stream, browser actions and native jobs without orphan batches.
5. Side / elevation capabilities (differentiators, after mandatory parity)
Harness elevation (OpenCode/Claude-Code-class features adapted to video):
- Plan mode + dry-run diff before destructive/multi-step edits.
- Subagent/worker roles with least privilege: researcher, transcript editor, colorist, audio mixer, QA/preflight, render operator; shared task log and parent verification.
- Durable sessions/checkpoints/resume across app restarts; task list/todo tracking.
- Tool discovery / lazy schemas instead of always sending 69 editor_core schemas.
- Context compaction + project memory; brand/style kits and reusable skills.
- Background job queue with notifications; retries with stream-safe policies.
- MCP / CLI / external automation surface (controlled) so other agents/tools can drive Octavius safely.
- Project search/RAG across transcripts, markers, clips, captions, notes.
Editing/product elevation:
- Transcript-based editing (edit text → edit timeline; filler-word removal, sentence cuts, reorder by transcript).
- Auto-clipping workflows agentized (short-form candidates → select → render → import).
- Auto-reframe / multi-aspect delivery (16:9 / 9:16 / 1:1 using subject tracking + safe zones).
- Caption localization/dubbing/TTS voiceover, translation tracks.
- Local semantic media search + scene/shot detection + beat-sync cuts.
- AI QA/preflight review (scopes, loudness, black frames, caption sync, framing) with fix suggestions.
- Style/brand memory kits (fonts, caption template, LUT, grade, preset, export preset).
- Optional BYOK generative assist (extend/fill, background removal, B-roll) — never mandatory, offline-first preserved.
- C2PA/provenance/AI-disclosure metadata on exports.
- Collaboration/review/comment timeline and plugin/OpenFX boundary (later).
6. Security & external boundary
Already present (keep and test):
- Rust credential vault: one active LLM key, never returned to JS; session-only default, OS keyring opt-in; secret redaction; provider URL validation (HTTPS/loopback, no embedded credentials, block mismatch).
- 43 approval-gated tools; Zod schemas; run-scoped capability grant; pending-task clarification; stream-safe retries; run generation/stop cancellation.
- Browser/research safety rules: untrusted web content, human auth takeover, one-time authorization/download capability, controlled staging, provenance.
- Path guards, upload policy, research budgets, optimistic concurrency/revision checks, candidate-project rule.
Must add/harden for a true harness:
1. Permission modes & policy engine: read-only / plan / edit / auto; deny-by-default for new tools; resource scopes; no raw shell or arbitrary filesystem/network tools for the LLM.
2. IPC firewall: Agent X may only call vetted tool adapters; expose an allowlist mapping tools → native commands; block model from invoking arbitrary Tauri commands or eval/JS in browser.
3. Prompt-injection defense: treat web pages, DOM, downloads, transcripts, filenames, captions and metadata as untrusted data with provenance tags; never allow them to grant permissions or trigger tools.
4. External task security: SSRF/redirect/private-IP protections; URL/content-type/size limits for downloads; staged import + SHA-256/dedupe; license/provenance; separation between app credentials and browser session; no auto-login/pay; human takeover.
5. Job/resource safety: per-run budgets, concurrency limits, OAMR-aware admission, kill switch, cancellation cleanup, no orphan native batches/jobs.
6. Vault/telemetry hardening: redaction tests across prompts/traces/logs/errors; no secrets in tool args or telemetry; scoped service credentials; audit log of decisions/tool calls/approvals.
7. VCS/export safety: explicit destination approvals, atomic publish, no silent overwrite; VCS kill-switch decision recorded; artifact validation before claiming success.
8. Skills/plugins/extensions: signed/versioned skills or plugin manifests; least-privilege scopes; no unaudited third-party tool injection.
9. Security test suite: approval bypass, prompt injection, path traversal, SSRF, secret exfiltration, stale revision, cancellation, malicious media metadata/captions, browser escape, huge payloads, memory-pressure behavior.
7. Exact execution order — what to focus on now
Phase 0 — Registry truth & parity gate (do first)
1. Extend capability-map into Capability Registry v2: add native IPC ownership, approval, verification, undo, profile, job semantics, explicit internal/ui-only reasons.
2. Audit all 274 IPC commands + all current UI actions; produce a coverage matrix. Fix stale entries (save/new/open are no longer localStorage), stale counts, transition/effect descriptions, and paste_clip_attributes/transform copy bugs.
3. Feed specs/capabilities/effects.json, effect-capability-manifest.ts, transition capabilities into tool validation/profile gating; generate tool descriptions from registries.
4. Add failing tests for any UI/native capability without a tool or explicit classification.
Phase 1 — Mandatory feature parity (P0 tools)
Wire in this order:
1. Project lifecycle/save/open/new/save-copy/recovery/project settings/rename.
2. Export capabilities/config/presets/queue/status/cancel/save/clear + preview render/cache/profile/readback + real artifact verification.
3. Source Monitor tools + “Clip this video” tools.
4. Mask polygon/prompt segmentation/refine/tracking + Rotoscope + text-behind-subject.
5. Caption templates, SRT/VTT import/export, font catalog, caption model management, text presets.
6. Audio Lab process/apply, track/range effects, range edit ops, master volume, automation scope.
7. Clip clipboard copy/cut/paste, effect reorder, effect/audio presets, applied-transition listing/edit/remove.
8. Video scopes + QA/preflight tools; rendering profile awareness.
9. Decide on VCS enablement; then expose VCS + recovery + per-run checkpoints.
Phase 2 — Harness hardening
- Unified job manager + durable sessions/checkpoints/resume.
- Enforce verification re-reads, permissions modes, context compaction, plan/dry-run diffs, tool discovery, audit telemetry, security red-team suite.
- Tune step/tool budgets (current 20 steps, editor_core 69 schemas) for long editing tasks and rate-limited models.
Phase 3 — Elevation/trend features
- Transcript-based editing, auto-clipping workflows, auto-reframe/multi-aspect, caption translation/dubbing, local semantic search/scene detection/beat sync, AI QA loop, brand/style memory, optional BYOK generative features, MCP/external automation, C2PA/provenance.
What Changed
None — read-only investigation; no files edited.
Evidence
- Today’s repo snapshot: HEAD fad4551e5 on production-readiness; AI code last changed Dec 16; Dec 22–24 commits changed UI/native systems.
- Re-ran the live registry via node --import tsx: 184 tools, 187 capabilities, 43 approval-gated, 17 profiles, 56 slash commands; no capability/tool mismatch inside the old map.
- Live registry counts rechecked today: 122 video effects / 105 enabled, 67 transitions / 52 enabled, 46 audio effects (44 production, 43 chainable), 125 fonts, 31 caption templates.
- app.rs IPC inventory: 274 unique commands (the list showed 275 entries with one duplicate); native persistence/export/source/clipping/audio-lab/mask/scope/VCS/CPU/GPU commands are present and largely unexposed to Agent X.
- Master reconstruction (2026-12-24, 07_AUDIT_CLOSURE_REPORT.md) confirms architecture: 274 IPC commands, Agent X 184 tools/187 capabilities/43 gated/17 profiles, VCS disabled, 10 qualified transitions in specs/capabilities/effects.json, OAMR, etc.
- Did not run the desktop app, live model/browser tests, or full test suite; no runtime verification is claimed.
Why
The biggest risk is not lack of model intelligence — it is tool/registry drift: the native editor now has capabilities Agent X cannot invoke, and several existing tools/descriptions no longer match the live system. A harness contract with a generated capability registry, mandatory edit domains, enforced execution invariants, and a hardened external/security boundary is the correct next move; trend features should come after mandatory parity and security.
VERDICT: PASS — current-system harness plan produced from live source/registry inspection; runtime E2E remains unverified.