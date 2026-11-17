use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_loop::governor::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

use super::helpers::*;

#[test]
fn ping_is_stable() {
    assert_eq!(octavius_ping(), "octavius-ok");
}


/// A 33 ms frame budget, in microseconds.
const TEST_BUDGET_US: u64 = 33_000;

#[test]
fn fixed_overhead_alone_cannot_step_the_resolution_down() {
    // The sensitive (per-pixel) cost is nearly free: 2 ms of a 33 ms
    // budget. Even with a long over-streak — the shape a frame that
    // overruns purely on fixed overhead produces — the governor must
    // HOLD. Shrinking the raster cannot recover fixed overhead.
    assert_eq!(
        governor_decision(
            /* resolution_sensitive_us */ 2_000,
            TEST_BUDGET_US,
            /* over_streak */ 30,
            /* under_streak */ 0,
            /* can_step_up */ true,
        ),
        GovernorDecision::Hold,
        "fixed overhead must never trigger a resolution reduction"
    );
}


#[test]
fn sustained_resolution_sensitive_overload_steps_the_resolution_down() {
    // The per-pixel work is 30 ms of a 33 ms budget (91% > the 80%
    // threshold) and has persisted for the required streak: this is the
    // case a resolution reduction genuinely helps.
    assert_eq!(
        governor_decision(
            /* resolution_sensitive_us */ 30_000,
            TEST_BUDGET_US,
            /* over_streak */ GOVERNOR_DOWN_STEPS,
            /* under_streak */ 0,
            /* can_step_up */ true,
        ),
        GovernorDecision::StepDown,
        "sustained per-pixel overload must step the raster down"
    );
}


#[test]
fn the_recovery_direction_uses_the_same_cost_model() {
    // THE RECOVERY FIX: the per-pixel cost is 5 ms of a 33 ms budget —
    // comfortably free — so the resolution can go back UP even though
    // the TOTAL frame time is still dominated by fixed overhead and
    // would never have fallen below 70% of budget.
    assert_eq!(
        governor_decision(
            /* resolution_sensitive_us */ 5_000,
            TEST_BUDGET_US,
            /* over_streak */ 0,
            /* under_streak */ GOVERNOR_UP_STEPS,
            /* can_step_up */ true,
        ),
        GovernorDecision::StepUp,
        "recovery must follow the resolution-sensitive cost, not the total"
    );
}


#[test]
fn the_hysteresis_streaks_are_preserved() {
    // Below the required streak: hold, in BOTH directions. This is the
    // safeguard that stops the governor oscillating.
    assert_eq!(
        governor_decision(
            30_000,
            TEST_BUDGET_US,
            /* over_streak */ GOVERNOR_DOWN_STEPS - 1,
            0,
            true,
        ),
        GovernorDecision::Hold,
        "a step down must wait for the full streak"
    );
    assert_eq!(
        governor_decision(
            5_000,
            TEST_BUDGET_US,
            0,
            /* under_streak */ GOVERNOR_UP_STEPS - 1,
            true,
        ),
        GovernorDecision::Hold,
        "a step up must wait for the full streak"
    );
}


#[test]
fn the_governor_never_steps_up_past_full_scale() {
    // Already at the top of the ladder: no step up, even when the cost
    // model says there is room.
    assert_eq!(
        governor_decision(
            5_000,
            TEST_BUDGET_US,
            0,
            GOVERNOR_UP_STEPS,
            /* can_step_up */ false,
        ),
        GovernorDecision::Hold,
        "the governor must not step up past full scale"
    );
}


#[test]
fn an_inconclusive_measurement_holds() {
    // The sensitive cost sits between the two thresholds (60% of budget):
    // neither over nor under. The governor must hold rather than guess.
    assert_eq!(
        governor_decision(
            /* resolution_sensitive_us */ 20_000,
            TEST_BUDGET_US,
            /* over_streak */ GOVERNOR_DOWN_STEPS,
            /* under_streak */ GOVERNOR_UP_STEPS,
            true,
        ),
        GovernorDecision::Hold,
        "an inconclusive measurement must hold"
    );
}


#[test]
fn the_acquisition_human_gate_can_only_close() {
    // The wrapper accepts a caller-stated flag; the rule is that the
    // flag may add caution but never remove it. Every combination with
    // structural evidence true must stay closed, whatever was passed.
    for requested in [true, false] {
        assert!(
            acquisition_human_gate(requested, true, false),
            "a recorded wall must close the gate ({requested})"
        );
        assert!(
            acquisition_human_gate(requested, false, true),
            "a known-blocked asset must close the gate ({requested})"
        );
        assert!(
            acquisition_human_gate(requested, true, true),
            "any structural evidence must close the gate ({requested})"
        );
    }
    // With no evidence at all, the gate follows the caller exactly ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
    // including the ordinary case of a clean, acquirable candidate.
    assert!(acquisition_human_gate(true, false, false));
    assert!(!acquisition_human_gate(false, false, false));
}


#[test]
fn agent_browser_commands_never_touch_the_worker() {
    // Hard cutover tripwire for the production `browser-start` regression:
    // Agent X runs kept booting the external Chromium worker
    // (`browser-start` / `browser-cdp-ready` / `browser-worker-ok` +
    // taskbar icon) because the old router fell back to
    // `BrowserRuntimeManager::request` whenever the embedded host was not
    // live yet. Every Agent X browser entry point must now go through
    // `agent_browser_request` (embedded `BrowserHost` only, fails closed
    // with `HOST_UNAVAILABLE` otherwise); the worker stays reachable ONLY
    // from the internal flows that own it (`search.rs`, `research.rs`,
    // `media_search.rs`, which call the manager directly).
    //
    // Same `include_str!` technique as
    // `no_statement_acquires_the_preview_lock_twice` below: deliberately
    // NOT a parser, scoped to the production region before this crate's
    // single `mod tests`.
    let prod_str = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        include_str!("../commands/browser_cmd/control.rs"),
        include_str!("../commands/browser_cmd/host.rs"),
        include_str!("../commands/browser_cmd/media.rs"),
        include_str!("../commands/browser_cmd/research_session.rs"),
        include_str!("../commands/browser_cmd/research_acquisition.rs"),
        include_str!("../commands/browser_cmd/win32_e2e.rs"),
    );
    let production = prod_str.as_str();
    // The single embedded-only funnel exists.
    assert!(
        production.contains("fn agent_browser_request("),
        "agent_browser_request is gone; Agent X browser commands lost their embedded-only funnel"
    );
    // The old fallback shapes are gone: the router name itself, and any
    // direct manager call (which boots Chromium via `start()`). Note
    // `.lock().request_embedded(` does NOT match the banned needle ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the
    // `(` must follow `request` immediately.
    for banned in ["routed_browser_request", ".lock().request("] {
        assert!(
            !production.contains(banned),
            "`{banned}` is back in lib.rs production: an Agent X path can reach the legacy worker again"
        );
    }
    // Every Agent X entry point routes through the funnel. Each slice runs
    // from its `fn NAME(` to the next top-level `fn ` (top-level fns start
    // at column 0; methods are indented, closures never start a line).
    fn body<'a>(production: &'a str, name: &str) -> &'a str {
        let anchor = format!("fn {name}(");
        let start = production.find(&anchor).unwrap_or_else(|| {
            panic!("`{name}` not found in lib.rs production; guard is stale")
        });
        let rest = &production[start..];
        match rest[anchor.len()..].find("\nfn ") {
            Some(end) => &rest[..anchor.len() + end],
            None => rest,
        }
    }
    // Every Agent X entry point. Named in ONE list so a new command cannot
    // be added without being classified: an entry point that is not in
    // this list is, by definition, unreviewed, and the whole point of the
    // guard is that nobody reaches the legacy worker by forgetting.
    const AGENT_BROWSER_ENTRY_POINTS: &[&str] = &[
        "octavius_browser_open",
        "octavius_browser_command",
        "octavius_browser_perceive",
        "octavius_browser_act",
        "octavius_browser_stop",
    ];
    assert!(
        AGENT_BROWSER_ENTRY_POINTS.len() >= 5,
        "the Agent X browser entry-point list shrank; every browser command must be classified"
    );
    for entry in AGENT_BROWSER_ENTRY_POINTS {
        assert!(
            body(production, entry).contains("agent_browser_request"),
            "`{entry}` bypasses agent_browser_request: it can reach the legacy worker"
        );
    }
    // `octavius_browser_authorize` is a sixth browser entry point and it is
    // deliberately NOT in the list above, because it does not take a
    // command: it mints a one-time token from cached state and never
    // needed a transport. That is exactly why it was missed when the
    // embedded cutover happened — it looked like a non-browser command,
    // and `authorize()` still called `self.start()`, which boots the
    // external Chromium. Classify it here so the next reader sees that it
    // was considered, and assert the shape it must keep.
    let authorize = body(production, "octavius_browser_authorize");
    assert!(
        authorize.contains("authorize("),
        "octavius_browser_authorize stopped delegating to BrowserRuntimeManager::authorize"
    );
    assert!(
        !authorize.contains(".lock().request("),
        "octavius_browser_authorize calls the worker request path directly"
    );
    assert!(
        !authorize.contains(".lock().start("),
        "octavius_browser_authorize boots the browser process directly; the token must come from cached state only"
    );
    // Sessions never report a worker status: no live host means no
    // sessions, not an external Chromium owning one.
    let sessions = body(production, "octavius_browser_list_sessions");
    assert!(
        sessions.contains("embedded_status"),
        "list_sessions lost its embedded status path"
    );
    assert!(
        !sessions.contains(".lock().status()"),
        "list_sessions reports worker status again"
    );
    // A fresh open lands on a real search engine (browser-first research
    // starts at search, never on a blank tab or a provider site); resumed
    // sessions are never navigated.
    let open = body(production, "octavius_browser_open");
    assert!(
        open.contains("DEFAULT_SEARCH_ENGINE"),
        "browser_open no longer lands a fresh browser on the default search engine"
    );
    assert!(
        open.contains("was_live"),
        "browser_open lost its fresh-vs-resumed distinction; resumed sessions could be navigated away"
    );
    // The internal flows moved with the cutover: web_search, research
    // extraction and the research-start coordinator ensure the host and
    // drive it. A successful run must contain no `browser-start`, so none
    // of them may reach the worker either. (`octavius_media_search` is
    // deliberately absent: Phase 13 retired its browser workflow, so it
    // no longer touches the host at all — it is a pure API adapter.)
    for entry in [
        "octavius_web_search",
        "octavius_research_extract",
        "octavius_browser_research_start",
    ] {
        assert!(
            body(production, entry).contains("browser_host.ensure"),
            "`{entry}` does not ensure the embedded host: it can reach the legacy worker"
        );
    }
    // Phase 13: media_search.rs is API-only now; it must not boot a
    // browser at all.
    {
        let code = include_str!("../media_search.rs")
            .split("mod tests")
            .next()
            .unwrap();
        assert!(
            !code.contains("request_embedded"),
            "media_search.rs drives the browser again: the retired Pexels scraper is back"
        );
    }
    // Backend tripwire: the internal flows drive the embedded
    // transport directly. The banned needle is the worker call shape
    // (`.request(serde_json` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â note `request_embedded(serde_json` does
    // NOT match it: `_`, not `(`, follows `request`).
    for (file, source) in [
        ("browser/search.rs", include_str!("../browser/search.rs")),
        ("research.rs", include_str!("../research.rs")),
        ("browser/research_start.rs", include_str!("../browser/research_start.rs")),
        (
            "browser/research_expand.rs",
            include_str!("../browser/research_expand.rs"),
        ),
    ] {
        let code = source.split("mod tests").next().unwrap_or(source);
        assert!(
            !code.contains(".request(serde_json"),
            "{file} calls the legacy worker again: an Agent X run can boot external Chromium"
        );
        assert!(
            code.contains("request_embedded"),
            "{file} lost its embedded transport: the flow has no browser left"
        );
    }
    // Phase 12: the native event and ownership modules are covered by the
    // same structural guard. They are browser modules, so they must not
    // reach the legacy worker either — a second browser could be revived in
    // the newest code just as easily as in the oldest.
    for (file, source) in [
        ("browser/events.rs", include_str!("../browser/events.rs")),
        (
            "browser/interaction.rs",
            include_str!("../browser/interaction.rs"),
        ),
    ] {
        let code = source.split("mod tests").next().unwrap_or(source);
        assert!(
            !code.contains(".request(serde_json"),
            "{file} calls the legacy worker again: a second browser is back"
        );
    }
}


#[test]
fn scoring_never_touches_the_browser() {
    // NEXT 5 tripwire: the scorer consumes normalized candidates and
    // nothing else. A future import of the browser funnel ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a navigate, a
    // probe, a manager ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â would hide acquisition inside a sort, so it fails
    // here, loudly, at the boundary. Same `include_str!` technique as the
    // worker guard above; the ban list lives in the test region, which
    // the scan below excludes by construction.
    let source = include_str!("../browser/research_scoring.rs");
    let code = source.split("mod tests").next().unwrap_or(source);
    for banned in [
        "request_embedded",
        "BrowserHost",
        "host.cdp",
        "Runtime.evaluate",
        "page.navigate",
        "tab.create",
        "BrowserRuntimeManager",
        "AppHandle",
    ] {
        assert!(
            !code.contains(banned),
            "research_scoring.rs reaches the browser via {banned:?}: scoring must consume candidates, never acquire them"
        );
    }
}


#[test]
fn versions_match_protocol_1_0() {
    assert_eq!(octavius_versions().protocol, "1.0");
}


#[test]
fn acquisition_legs_converge_on_one_hash_and_registration() {
    // Phase 16: Direct HTTP + browser download + research acquisition all
    // funnel into ONE SHA-256 + registration tail. A second hash function
    // or a second library-import path would be a divergent pipeline.
    let prod_str = format!(
        "{}\n{}",
        include_str!("../commands/browser_cmd/research_acquisition.rs"),
        include_str!("../commands/browser_cmd/media.rs")
    );
    let production = prod_str.as_str();
    // Exactly one registration tail.
    assert_eq!(
        production.matches("fn commit_staged_import(").count(),
        1,
        "commit_staged_import must be the single registration path"
    );
    // Every leg reaches that tail AND hashes with the shared sha256 helper.
    fn body<'a>(production: &'a str, name: &str) -> &'a str {
        let anchor = format!("fn {name}(");
        let start = production.find(&anchor).unwrap_or_else(|| {
            panic!("`{name}` not found; convergence guard is stale")
        });
        let rest = &production[start..];
        match rest[anchor.len()..].find("\nfn ") {
            Some(end) => &rest[..anchor.len() + end],
            None => rest,
        }
    }
    for leg in [
        "octavius_browser_research_acquire",
        "octavius_media_fetch",
        "octavius_browser_import_download",
    ] {
        let b = body(production, leg);
        assert!(
            b.contains("commit_staged_import("),
            "{leg} bypasses the shared registration tail"
        );
        assert!(
            b.contains("sha256_of_file"),
            "{leg} does not hash with the shared sha256 helper"
        );
        for alt in ["Sha256::", "sha2::", "md5", "blake"] {
            assert!(
                !b.contains(alt),
                "{leg} introduced a second hash path via {alt}"
            );
        }
    }
    // The six-stage byte validator exists once and is the research leg's gate.
    let acquire = body(production, "octavius_browser_research_acquire");
    assert!(
        acquire.contains("validate_file("),
        "research acquisition lost its byte-validation gate"
    );
}


#[test]
fn perception_parse_runs_in_background_and_measures() {
    // Phase 18 (performance isolation): a full perception is ~600 KB AX +
    // ~800 KB DOM. The heavy parse must happen OFF the WebView2 UI thread
    // (the editor's message pump) and off the global browser mutex — only
    // the raw CDP round-trip belongs on the UI thread. This measures that
    // parse on representative payloads so a regression that drags parsing
    // back onto the critical path is visible as a number, not a feel.
    use crate::browser::perception::cdp::observe::{observe, RawObservation};

    // --- representative AX tree (~600 KB) ---
    let mut ax = String::from(r#"{"nodes":[{"nodeId":"root","role":"RootWebArea","name":"Search"}"#);
    for i in 0..4000u32 {
        ax.push_str(&format!(
            r#",{{"nodeId":"g{0}","role":"group","name":"Result clip number {0} skyline sunset","parentId":"root"}},{{"nodeId":"b{0}","role":"button","name":"Download clip {0}","backendDOMNodeId":{1},"parentId":"g{0}"}}"#,
            i,
            1000 + i
        ));
    }
    ax.push_str("]}");
    let ax_bytes = ax.len();

    // --- representative DOM snapshot (~800 KB) ---
    let buttons: Vec<serde_json::Value> = (0..4000u32)
        .map(|index| {
            serde_json::json!({
                "nodeId": 100 + index,
                "backendNodeId": 100 + index,
                "nodeType": 1,
                "nodeName": "BUTTON",
                "children": [{
                    "nodeId": 500_000 + index,
                    "backendNodeId": 500_000 + index,
                    "nodeType": 3,
                    "nodeName": "#text",
                    "nodeValue": format!("Download the city skyline clip number {index} in high definition")
                }]
            })
        })
        .collect();
    let dom = serde_json::json!({
        "root": {
            "nodeId": 1, "backendNodeId": 1, "nodeType": 9, "nodeName": "#document",
            "children": [{
                "nodeId": 2, "backendNodeId": 2, "nodeType": 1, "nodeName": "HTML",
                "children": [{
                    "nodeId": 3, "backendNodeId": 3, "nodeType": 1, "nodeName": "BODY",
                    "children": buttons
                }]
            }]
        }
    })
    .to_string();
    let dom_bytes = dom.len();

    let raw = RawObservation::minimal(&ax, &dom, "https://site.com/search?q=skyline");
    let started = std::time::Instant::now();
    let observation = observe(&raw).expect("a representative perception must parse");
    let elapsed = started.elapsed();

    eprintln!(
        "PERF Phase 18: ax={} bytes dom={} bytes parse={:?} (background, off the UI thread)",
        ax_bytes,
        dom_bytes,
        elapsed
    );
    // The parse is the expensive, off-critical-path stage. It must stay
    // well bounded: a full perception that takes seconds to PARSE would
    // freeze the editor regardless of which thread it runs on.
    assert!(
        elapsed < std::time::Duration::from_millis(2000),
        "heavy perception parse took {elapsed:?}; parsing is back on the critical path"
    );
    // Sanity: the payload really is the order of magnitude the docs claim.
    assert!(ax_bytes > 300_000, "AX fixture too small to be representative");
    assert!(dom_bytes > 300_000, "DOM fixture too small to be representative");
    assert!(!observation.model.tab.id.is_empty());
}


#[test]
fn perception_parsing_stays_off_the_ui_thread_and_is_coalesced() {
    // Phase 18: the WebView2 UI thread is the editor's message pump. The COM
    // completion closures must only release the handler and hand the raw
    // string back — never parse. And a full collection is coalesced to one
    // per tab so two perceptions cannot queue behind each other on the pump.
    let host = include_str!("../browser/host.rs");
    // The documented UI-thread rule exists.
    assert!(
        host.contains("Nothing that parses, scores, allocates a model")
            || host.contains("Nothing that parses"),
        "the UI-thread no-parse rule is gone from host.rs"
    );
    // Perceptions coalesce to one collection per tab (the slot guard).
    let embedded = include_str!("../browser/embedded.rs");
    assert!(
        embedded.contains("perceive_slot") || embedded.contains("One full collection per tab"),
        "perception is no longer coalesced to one collection per tab"
    );
    // The fair queue exists so perception cannot starve a Stop or a click.
    let dispatch = include_str!("../browser/dispatch.rs");
    assert!(
        dispatch.contains("FairQueue") && dispatch.contains("PerceiveSlotGuard"),
        "the fair queue / perceive-slot guard that isolates perception is gone"
    );
}


#[test]
fn new_project_serializes_from_engine() {
    // `octavius_new_project` now needs managed state, so assert the engine
    // contract it relies on directly: the empty project is a bare TS-shaped
    // `Project` with the expected top-level keys.
    let p = octavius_core::create_empty_project("x");
    let v = serde_json::to_value(&p).unwrap();
    assert!(v.get("clips").is_some());
    assert!(v.get("tracks").is_some());
    assert!(v.get("sequences").is_some());
}


#[test]
fn probe_missing_file_reports_error_without_panic() {
    // The command itself is async (`spawn_blocking`); the synchronous heart
    // of it is what we pin here — the wire contract is exercised by the
    // command-registration gate instead.
    let r = probe_media_blocking("Z:/definitely/not/here/clip.mp4".to_string());
    assert!(r.error.is_some());
}


