# Industry reference check

The comparison uses public product documentation checked on 26 December 2026.
It establishes observable capabilities and configuration contracts. It does
not establish competitor performance, internal architecture or implementation
equivalence.

| Reference | Documented behavior | Octavius acceptance implication |
| --- | --- | --- |
| [Premiere audio hardware](https://helpx.adobe.com/premiere/desktop/get-started/preferences-and-settings/audio-hardware-preferences.html) | Device selection, clock, sample rate and output channel mapping are exposed. | Verify device negotiation, clock ownership, channel mapping and measured playback latency. |
| [Premiere GPU renderer](https://helpx.adobe.com/premiere/desktop/get-started/technical-requirements/enable-mercury-playback-engine-gpu-accelerated-renderer.html) | The GPU assists effects, image processing, resizing and color conversion. | Record the selected backend and output parity for each operation. Measure transfers and completion time. |
| [DaVinci Resolve Fairlight](https://www.blackmagicdesign.com/products/davinciresolve/fairlight) | Audio post-production is integrated with picture editing. | Qualify shared timeline timing, editing and mixing through playback and delivery. |
| [CapCut Desktop](https://www.capcut.com/tools/desktop-ai-power) | The product advertises timeline editing, auto captions, keyframes and templates. | Verify reachable controls and resulting project state, including caption and template workflows. |

The [main report](README.md#5-workflow-and-panel-qualification) maps these
requirements to Octavius evidence. No competitor was benchmarked in this audit.
