# Preservation report

## Final mission verification

Run `python docs/implementation/architecture-v2.1-execution/verify-mission-preservation.py` from the repository root to refresh the comparison. The JSON report records the protected checks and the changed tracked diff sections. Its own hash is omitted to avoid a self-reference. Refresh after documentation changes if a current inventory is needed.

The mission preserved the nine caption-style paths and all 1,127 protected paths. The three prior executable hashes matched. Branch, HEAD and the staged patch were unchanged. The unstaged patch changed due to the scoped mission edits. Pre-existing untracked files outside the protected set were inventoried by name only, so their content preservation cannot be independently proven from the baseline. No Git staging, reset, clean, stash, branch switch, commit or push was performed.

The baseline is `C:/Users/jishu/AppData/Local/Temp/octavius-v21-mission-9d826cb193cd4d9f94a0dbf864809de9`. It contains the initial tracked and untracked inventory, Git status, staged and unstaged binary patches, protected-file hashes and executable hashes.

The read-only comparison script is `verify-mission-preservation.py`. Its latest result is in `mission-preservation.json`. Run it from the repository root with Python. It checks the protected inventory against the original baseline before writing the report.

| Check | Result |
|---|---|
| Branch and HEAD | `production-readiness` and `b48757c94b56c7bf84d8af3a6b9149dbc9fe3595` unchanged |
| Git index | Staged binary patch matches the baseline |
| Caption and text work | 1,127 protected paths checked, including the nine identified caption-style paths and the preview-style test. No changed hashes |
| Previous executables | All three recorded executable hashes match |
| Other tracked changes | Per-section baseline and current SHA-256 values are in `mission-preservation.json` |
| Other untracked files | Baseline names were inventoried. Content hashes were not recorded for all pre-existing untracked files, so a full content comparison is unavailable |

The mission did not stage, reset, clean, stash, switch branches, commit or push. It did not edit the protected caption and text paths. New build output lives under `D:/octavius-v21-mission-target-9d826cb1` and `D:/octavius-v21-ui-9d826cb1`. The original frontend output and previous executable locations were preserved.

The attribution file added under `rust/engine/vendor/transit` had been missing. Its exact historical content was recovered into the new path and verified against the existing SHA-256 test. No existing vendor file was replaced.
