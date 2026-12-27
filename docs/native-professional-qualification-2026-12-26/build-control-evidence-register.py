"""Join source inventories without treating candidate routes as executed paths."""
import json
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent


def rows(name):
    with (HERE / name).open(encoding="utf-8-sig") as source:
        for line, text in enumerate(source, 1):
            if text.strip():
                yield line, json.loads(text)


def key(row):
    return row["file"], row["offset"]


def ref(name, line):
    return {"file": name, "line": line}


routes = {}
for name in ("control-jsx-reachability.jsonl", "control-additional-reachability.jsonl"):
    for n, row in rows(name):
        if key(row) in routes:
            raise ValueError(f"Duplicate route {key(row)}")
        routes[key(row)] = (name, n, row)
traces = {}
for name in ("control-symbol-traces.jsonl", "control-additional-symbol-traces.jsonl"):
    for n, row in rows(name):
        if key(row) in traces:
            raise ValueError(f"Duplicate trace {key(row)}")
        traces[key(row)] = (name, n, row)

original = json.loads((HERE / "control-source-index.json").read_text(encoding="utf-8-sig"))["controls"]
additional = [r for _, r in rows("control-additional-handlers.jsonl")]
root = Path.cwd().as_posix().lower().rstrip("/") + "/"
props = {}
for n, row in rows("control-symbol-prop-traces.jsonl"):
    file, offset = row["origin"].rsplit("|", 1)
    file = file.lower()
    if file.startswith(root):
        file = file[len(root):]
    props[(file, int(offset))] = n

# These are the specific interactions exercised in the fenced harness.
# The duration slider is separate from the tested numeric input.
runtime = {
    ("apps/editor-ui/src/features/editor/panels/transition-panel.tsx", 437, "onValueChange"): "alignment",
    ("apps/editor-ui/src/features/editor/panels/transition-panel.tsx", 483, "onChange"): "duration",
    ("apps/editor-ui/src/features/editor/panels/transition-panel.tsx", 530, "onSelect"): "easing",
    ("apps/editor-ui/src/features/editor/panels/transition-panel.tsx", 545, "onCheckedChange"): "reverse",
    ("apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx", 374, "onClick"): "keyframe-add",
    ("apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx", 393, "onClick"): "keyframe-delete",
    ("apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx", 230, "onChange"): "keyframe-value",
    ("apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx", 246, "onChange"): "keyframe-interpolation",
    ("apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx", 124, "onChange"): "export-container",
    ("apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx", 136, "onChange"): "export-codec",
    ("apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx", 171, "onChange"): "export-custom-resolution",
    ("apps/editor-ui/src/features/editor/export-workspace/rendering-section.tsx", 61, "onChange"): "export-rendering-profile",
    ("apps/editor-ui/src/features/editor/export-workspace/audio-panel.tsx", 46, "onChange"): "export-audio-codec",
    ("apps/editor-ui/src/features/editor/export-workspace/audio-panel.tsx", 89, "onChange"): "export-audio-depth",
    ("apps/editor-ui/src/features/editor/export-workspace/color-panel.tsx", 54, "onChange"): "export-matrix-text",
    ("apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx", 209, "onClick"): "source-insert",
    ("apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx", 219, "onClick"): "source-overwrite",
    ("apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx", 227, "onClick"): "source-mark-in",
    ("apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx", 230, "onClick"): "source-mark-out",
    ("apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx", 222, "onKeyDown"): "source-shortcut-modifiers",
    ("apps/editor-ui/src/features/editor/panels/effect-controls/sections/motion-section.tsx", 56, "onChange"): "effect-position-x",
    ("apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx", 175, "onClick"): "effect-position-x-reset",
}
timeline_runtime = {
    ("apps/editor-ui/src/features/editor/timeline/header.tsx", 695, "onClick"): "timeline-snap",
    ("apps/editor-ui/src/features/editor/timeline/header.tsx", 707, "onClick"): "timeline-add-marker",
    ("apps/editor-ui/src/features/editor/timeline/header.tsx", 981, "onClick"): "timeline-zoom-in",
    ("apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx", 144, "onMouseDown"): "timeline-drag",
    ("apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx", 158, "onMouseDown"): "timeline-trim-right",
    ("apps/editor-ui/src/features/editor/timeline/ruler.tsx", 380, "onPointerDown"): "timeline-seek-press",
    ("apps/editor-ui/src/features/editor/timeline/ruler.tsx", 381, "onPointerMove"): "timeline-seek-move",
    ("apps/editor-ui/src/features/editor/timeline/ruler.tsx", 382, "onPointerUp"): "timeline-seek-release",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 158, "onMouseDown"): "timeline-marker-drag",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 159, "onDoubleClick"): "timeline-marker-open",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 342, "onChange"): "timeline-marker-label",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 360, "onClick"): "timeline-marker-color",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 386, "onChange"): "timeline-marker-notes",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 397, "onClick"): "timeline-marker-delete",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 405, "onClick"): "timeline-marker-cancel",
    ("apps/editor-ui/src/features/editor/panels/timeline-markers.tsx", 411, "onClick"): "timeline-marker-save",
}
counts = Counter()
seen = set()
with (HERE / "control-evidence-register.jsonl").open("w", encoding="utf-8") as out:
    for control in original + additional:
        k = key(control)
        if k in seen:
            raise ValueError(f"Duplicate control {k}")
        seen.add(k)
        name, n, trace = traces[k]
        if trace.get("status"):
            raise ValueError(f"Trace mismatch {k}: {trace['status']}")
        route = routes.get(k)
        if route:
            route_name, route_line, route_data = route
            reach = ("jsx candidate" if route_data["jsxReachable"] else
                     "module candidate" if route_data["moduleReachable"] else "no indexed route")
            route_ref = ref(route_name, route_line)
        else:
            reach, route_ref = "not indexed", None
        timeline_test = timeline_runtime.get((control["file"], control["line"], control["event"]))
        tested = runtime.get((control["file"], control["line"], control["event"])) or timeline_test
        export_test = bool(tested and tested.startswith("export-"))
        keyframe_test = bool(tested and tested.startswith("keyframe-"))
        source_test = bool(tested and tested.startswith("source-"))
        range_test = bool(tested and tested.startswith("source-mark-"))
        overwrite_test = tested == "source-overwrite"
        effect_test = bool(tested and tested.startswith("effect-"))
        shortcut_test = tested == "source-shortcut-modifiers"
        report = ("SOURCE_SHORTCUT_OWNERSHIP.md" if shortcut_test else "INSPECTOR_TRANSFORM_EVIDENCE.md" if effect_test else "EQUAL_COUNT_BATCH_FINDING.md" if overwrite_test else "SOURCE_RANGE_CLOCK_FINDING.md" if range_test else "SOURCE_EDIT_FINDING.md" if source_test else "EXPORT_CONTROL_FINDING.md" if export_test else
                  "KEYFRAME_PANEL_EVIDENCE.md" if keyframe_test else "PANEL_RUNTIME_EVIDENCE.md")
        log = ("source-shortcut.log" if shortcut_test else "inspector-position-native.log" if effect_test else "source-mounted-range.log" if range_test or overwrite_test else "source-mounted-insert.log" if source_test else "export-panel-native-color-wire.log" if export_test else
               "panel-keyframe-interpolation.log" if keyframe_test else "panel-facade-fenced.log")
        prop_line = props.get((control["file"].lower(), control["offset"]))
        row = {
            "control": {k: control[k] for k in ("file", "line", "offset", "owner", "tag", "event")},
            "handler": control["handler"], "labels": control["labels"],
            "source_route": reach, "route_evidence": route_ref,
            "trace_evidence": ref(name, n),
            "command_candidates": trace.get("wire_routes", []),
            "native_command_candidates": trace.get("native_commands", []),
            "unresolved_calls": trace.get("unresolved"),
            "trace_truncated": trace.get("truncated"),
            "prop_caller_evidence": ref("control-symbol-prop-traces.jsonl", prop_line) if prop_line else None,
            "interaction_evidence": {"case": tested, "report": report, "log": log,
                                     "mock_ipc_report": "TAURI_IPC_EVIDENCE.md",
                                     "mock_ipc_log": "inspector-position-native.log" if effect_test else "source-mounted-range.log" if range_test else "source-mounted-switch.log" if source_test else "panel-keyframe-interpolation.log" if keyframe_test else "panel-tauri-mock-retry.log"} if tested and not export_test else
                                    {"case": tested, "report": report, "log": log} if export_test else None,
            "production_ipc": "unverified", "display_output": "unverified",
            "native_evaluation_and_reopen": "native review mark observed after Ctrl+I; reopen unverified" if shortcut_test else
                                            "native transform, evaluation and reopen observed for Position X" if effect_test else
                                            "local replacement differs from native and reopen; no second native batch" if overwrite_test else
                                            "native review marks and reopen observed; playback unverified" if range_test else
                                            "native clip and reopen observed; playback unverified" if source_test else
                                            "unverified; native config and mux arguments only" if export_test else
                                            "isolated mock IPC observed" if tested else "unverified",
        }
        if timeline_test:
            report = ("TIMELINE_MARKER_DRAG_FINDING.md" if "marker" in timeline_test
                      and timeline_test != "timeline-add-marker" else
                      "TIMELINE_TRIM_WINDOW_EVIDENCE.md" if "trim" in timeline_test else
                      "TIMELINE_DRAG_TRANSITION_FINDING.md")
            row["interaction_evidence"] = {
                "case": timeline_test, "report": report, "log": "timeline-drag-stage.log",
                "mock_ipc_report": report, "mock_ipc_log": "timeline-drag-stage.log",
            }
            row["native_evaluation_and_reopen"] = (
                "Selected synthetic gesture and native or saved state observed; "
                "physical presentation and other branches remain unverified"
            )
        counts["attributes"] += 1
        counts["route: " + reach] += 1
        counts["with command candidates"] += bool(row["command_candidates"])
        counts["with unresolved calls"] += bool(row["unresolved_calls"])
        counts["truncated"] += bool(row["trace_truncated"])
        counts["test-adapter interactions"] += bool(tested)
        out.write(json.dumps(row, ensure_ascii=False) + "\n")

if seen != set(traces):
    raise ValueError("Trace coverage differs from inventory")
summary = {"counts": dict(counts), "note": "JSX attributes include callbacks and hidden branches. "
           "Source routes and command candidates do not prove execution. Keyboard and handlerless "
           "controls have separate inventories."}
(HERE / "control-evidence-summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
print(json.dumps(summary))
