# Panel and control source reachability

The [source graph](panel-jsx-graph.jsonl) starts at the editor and the
application, edit and export route entry points. The
[control index](control-jsx-reachability.jsonl) records a route for each of
the 1,482 indexed JSX event attributes where one can be found.

| Source route | Indexed attributes |
| --- | ---: |
| JSX import or re-export path | 987 |
| Additional value or literal dynamic import path | 435 |
| No path from the selected entry points | 60 |

Run `node docs/native-professional-qualification-2026-12-26/map-mounted-panel-candidates.cjs`
from the repository root. The script found 244 files on the JSX graph and
858 on the broader module graph. The export page is a separate route.

This is a file-level source graph. A re-export can expose unused symbols.
An imported component can be inside an inactive branch or an unused
function. The broader graph includes imports used for non-UI purposes.
Computed imports, external entry points, runtime registration and
components passed through props require separate inspection. The graph
does not establish visibility, enablement or runtime execution.

The 60 attributes without a route occur in nine files under
`control-item/common` and `menu-item`. They include older text, caption,
flip, opacity and playback-rate controls. The active editor has separate
text, caption and speed entry points. Keep these files until symbol-level
callers and packaging are established. Their absence from this graph is
insufficient evidence for deletion.

The [mounted transition test](PANEL_RUNTIME_EVIDENCE.md) verifies one actual
component under a test adapter, including the production TypeScript facade
and native fenced receipt. The remaining controls still require
interaction-level verification.
