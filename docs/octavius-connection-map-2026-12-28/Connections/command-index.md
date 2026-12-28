# Registered desktop commands

Generated from the Tauri handler list, Rust function definitions and literal frontend references. A literal reference may be a wrapper, constant or other non-call use. Dynamic strings and indirect callers may be absent. Registration does not prove runtime reachability. Test-only definitions are excluded where identifiable.

300 unique registered names. Each link opens the source line.

## ai_cmd

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_ai_status` | [ai_cmd.rs:10](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L10), [config.rs:6](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L6) | [part_01.ts:295](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L295) |
| `octavius_ai_configure` | [ai_cmd.rs:15](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L15), [config.rs:10](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L10) | [part_01.ts:309](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L309) |
| `octavius_ai_clear` | [ai_cmd.rs:26](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L26), [config.rs:42](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L42) | [part_01.ts:337](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L337) |
| `octavius_ai_generate` | [ai_cmd.rs:31](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L31), [generate.rs:9](../../apps/desktop/src-tauri/src/ai/gateway/generate.rs#L9) | [part_01.ts:359](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L359) |
| `octavius_ai_stream` | [ai_cmd.rs:39](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L39), [stream.rs:14](../../apps/desktop/src-tauri/src/ai/gateway/stream.rs#L14) | [part_02.ts:147](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L147) |
| `octavius_ai_cancel` | [ai_cmd.rs:48](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L48), [config.rs:62](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L62) | [part_02.ts:182](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L182) |
| `octavius_ai_discover` | [ai_cmd.rs:53](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L53), [discover.rs:8](../../apps/desktop/src-tauri/src/ai/gateway/discover.rs#L8) | [part_02.ts:192](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L192) |
| `octavius_ai_test` | [ai_cmd.rs:62](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L62), [discover.rs:57](../../apps/desktop/src-tauri/src/ai/gateway/discover.rs#L57) | [part_02.ts:203](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L203) |
| `octavius_ai_stream_probe` | [ai_cmd.rs:72](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L72), [probe.rs:165](../../apps/desktop/src-tauri/src/ai/gateway/probe.rs#L165) | [part_02.ts:222](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L222) |
| `octavius_ai_trace` | [ai_cmd.rs:90](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L90) | [ai-trace.ts:68](../../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L68) |
| `octavius_ai_trace_path` | [ai_cmd.rs:98](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L98) | [ai-trace.ts:97](../../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L97) |
| `octavius_ai_activate_provider` | [ai_cmd.rs:103](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L103), [config.rs:29](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L29) | [part_01.ts:327](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L327) |

## audio

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_audio_load` | [audio.rs:59](../../apps/desktop/src-tauri/src/commands/audio.rs#L59) | No literal found |
| `octavius_audio_play` | [audio.rs:1812](../../apps/desktop/src-tauri/src/commands/audio.rs#L1812) | No literal found |
| `octavius_audio_pause` | [audio.rs:1830](../../apps/desktop/src-tauri/src/commands/audio.rs#L1830) | No literal found |
| `octavius_audio_seek` | [audio.rs:1846](../../apps/desktop/src-tauri/src/commands/audio.rs#L1846) | No literal found |
| `octavius_audio_set_volume` | [audio.rs:1855](../../apps/desktop/src-tauri/src/commands/audio.rs#L1855) | No literal found |
| `octavius_audio_set_fade` | [audio.rs:1869](../../apps/desktop/src-tauri/src/commands/audio.rs#L1869) | No literal found |
| `octavius_audio_playhead` | [audio.rs:1883](../../apps/desktop/src-tauri/src/commands/audio.rs#L1883) | No literal found |
| `octavius_audio_is_active` | [audio.rs:1894](../../apps/desktop/src-tauri/src/commands/audio.rs#L1894) | No literal found |
| `octavius_audio_session_create` | [audio.rs:271](../../apps/desktop/src-tauri/src/commands/audio.rs#L271) | [native-audio-transport.ts:352](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L352) |
| `octavius_audio_session_play` | [audio.rs:421](../../apps/desktop/src-tauri/src/commands/audio.rs#L421) | [native-audio-transport.ts:359](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L359) |
| `octavius_audio_session_pause` | [audio.rs:457](../../apps/desktop/src-tauri/src/commands/audio.rs#L457) | [native-audio-transport.ts:361](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L361) |
| `octavius_audio_session_seek` | [audio.rs:469](../../apps/desktop/src-tauri/src/commands/audio.rs#L469) | [native-audio-transport.ts:365](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L365) |
| `octavius_audio_session_playhead` | [audio.rs:489](../../apps/desktop/src-tauri/src/commands/audio.rs#L489) | [mds-client.ts:582](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L582), [native-audio-transport.ts:368](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L368) |
| `octavius_audio_session_is_active` | [audio.rs:502](../../apps/desktop/src-tauri/src/commands/audio.rs#L502) | [mds-client.ts:583](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L583), [native-audio-transport.ts:371](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L371) |
| `octavius_audio_session_is_playing` | [audio.rs:515](../../apps/desktop/src-tauri/src/commands/audio.rs#L515) | [mds-client.ts:584](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L584), [native-audio-transport.ts:374](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L374) |
| `octavius_audio_session_stats` | [audio.rs:528](../../apps/desktop/src-tauri/src/commands/audio.rs#L528) | [native-audio-transport.ts:517](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L517), [stage5-telemetry.ts:159](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L159), [audio-and-masks.ts:214](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts#L214) |
| `octavius_audio_session_prep_stats` | [audio.rs:539](../../apps/desktop/src-tauri/src/commands/audio.rs#L539) | [native-audio-transport.ts:520](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L520) |
| `octavius_audio_session_is_rerendering` | [audio.rs:548](../../apps/desktop/src-tauri/src/commands/audio.rs#L548) | No literal found |
| `octavius_audio_session_set_effect_param` | [audio.rs:570](../../apps/desktop/src-tauri/src/commands/audio.rs#L570) | [native-audio-transport.ts:384](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L384) |
| `octavius_audio_session_set_clip_volume` | [audio.rs:599](../../apps/desktop/src-tauri/src/commands/audio.rs#L599) | [native-audio-transport.ts:394](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L394) |
| `octavius_audio_session_set_volume` | [audio.rs:615](../../apps/desktop/src-tauri/src/commands/audio.rs#L615) | [native-audio-transport.ts:402](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L402) |
| `octavius_audio_session_set_clip_keyframes` | [audio.rs:634](../../apps/desktop/src-tauri/src/commands/audio.rs#L634) | [native-audio-transport.ts:411](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L411) |
| `octavius_audio_session_set_clip_range_effects` | [audio.rs:691](../../apps/desktop/src-tauri/src/commands/audio.rs#L691) | [native-audio-transport.ts:474](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L474) |
| `octavius_audio_session_set_clip_pan` | [audio.rs:650](../../apps/desktop/src-tauri/src/commands/audio.rs#L650) | [native-audio-transport.ts:419](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L419) |
| `octavius_audio_session_set_track_effect_param` | [audio.rs:668](../../apps/desktop/src-tauri/src/commands/audio.rs#L668) | [native-audio-transport.ts:428](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L428) |
| `octavius_audio_session_track_tap` | [audio.rs:707](../../apps/desktop/src-tauri/src/commands/audio.rs#L707) | [native-audio-transport.ts:452](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L452) |
| `octavius_audio_session_tap` | [audio.rs:724](../../apps/desktop/src-tauri/src/commands/audio.rs#L724) | [native-audio-transport.ts:498](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L498) |
| `octavius_audio_effect_curve` | [audio.rs:746](../../apps/desktop/src-tauri/src/commands/audio.rs#L746) | [native-audio-transport.ts:524](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L524) |
| `octavius_audio_session_clip_preview` | [audio.rs:760](../../apps/desktop/src-tauri/src/commands/audio.rs#L760) | [native-audio-transport.ts:540](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L540) |
| `octavius_audio_session_dispose` | [audio.rs:784](../../apps/desktop/src-tauri/src/commands/audio.rs#L784) | [native-audio-transport.ts:548](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L548) |
| `octavius_audio_diagnose` | [audio.rs:822](../../apps/desktop/src-tauri/src/commands/audio.rs#L822) | [native-readback-client.ts:178](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L178) |
| `octavius_audio_waveform_bytes` | [audio.rs:1298](../../apps/desktop/src-tauri/src/commands/audio.rs#L1298) | [native-waveform-client.ts:129](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L129) |
| `octavius_audio_waveform_peaks` | [audio.rs:1380](../../apps/desktop/src-tauri/src/commands/audio.rs#L1380) | [native-waveform-client.ts:137](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L137) |
| `octavius_audio_waveform_prepare` | [audio.rs:1586](../../apps/desktop/src-tauri/src/commands/audio.rs#L1586) | [native-waveform-client.ts:148](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L148) |
| `octavius_audio_analyze` | [audio.rs:1778](../../apps/desktop/src-tauri/src/commands/audio.rs#L1778) | [native-audio-analysis-client.ts:181](../../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L181), [audio-and-masks.ts:198](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts#L198) |

## audio_lab

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_audio_lab_process` | [audio_lab.rs:211](../../apps/desktop/src-tauri/src/commands/audio_lab.rs#L211) | [native-audio-lab-client.ts:102](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L102) |
| `octavius_audio_lab_apply` | [audio_lab.rs:279](../../apps/desktop/src-tauri/src/commands/audio_lab.rs#L279) | [native-audio-lab-client.ts:113](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L113) |

## audio_output

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_audio_output_devices` | [audio_output.rs:64](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L64) | [native-audio-output.ts:10](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L10) |
| `octavius_audio_output_set` | [audio_output.rs:81](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L81) | [native-audio-output.ts:23](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L23) |

## cache

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_cache_stats` | [cache.rs:34](../../apps/desktop/src-tauri/src/commands/cache.rs#L34) | No literal found |
| `octavius_cache_clear` | [cache.rs:40](../../apps/desktop/src-tauri/src/commands/cache.rs#L40) | No literal found |
| `octavius_cache_set_capacity` | [cache.rs:46](../../apps/desktop/src-tauri/src/commands/cache.rs#L46) | No literal found |
| `octavius_cache_invalidate` | [cache.rs:54](../../apps/desktop/src-tauri/src/commands/cache.rs#L54) | No literal found |
| `octavius_cache_tier` | [cache.rs:61](../../apps/desktop/src-tauri/src/commands/cache.rs#L61) | No literal found |

## captions

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_captions_probe` | [captions.rs:99](../../apps/desktop/src-tauri/src/commands/captions.rs#L99) | [native-captions-client.ts:99](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L99) |
| `octavius_captions_status` | [captions.rs:139](../../apps/desktop/src-tauri/src/commands/captions.rs#L139) | [native-captions-client.ts:103](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L103) |
| `octavius_captions_download` | [captions.rs:147](../../apps/desktop/src-tauri/src/commands/captions.rs#L147) | [native-captions-client.ts:111](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L111) |
| `octavius_captions_cancel_download` | [captions.rs:187](../../apps/desktop/src-tauri/src/commands/captions.rs#L187) | [native-captions-client.ts:118](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L118) |
| `octavius_captions_import` | [captions.rs:202](../../apps/desktop/src-tauri/src/commands/captions.rs#L202) | [native-captions-client.ts:127](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L127) |
| `octavius_captions_generate` | [captions.rs:219](../../apps/desktop/src-tauri/src/commands/captions.rs#L219) | [native-captions-client.ts:141](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L141) |
| `octavius_captions_cancel_generate` | [captions.rs:324](../../apps/desktop/src-tauri/src/commands/captions.rs#L324) | [native-captions-client.ts:154](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L154) |

## clipping

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_clipping_start` | [clipping.rs:111](../../apps/desktop/src-tauri/src/commands/clipping.rs#L111) | [native-clipping-client.ts:147](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L147) |
| `octavius_clipping_cancel` | [clipping.rs:244](../../apps/desktop/src-tauri/src/commands/clipping.rs#L244) | [native-clipping-client.ts:156](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L156) |
| `octavius_clipping_status` | [clipping.rs:252](../../apps/desktop/src-tauri/src/commands/clipping.rs#L252) | [native-clipping-client.ts:161](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L161) |
| `octavius_clipping_results` | [clipping.rs:265](../../apps/desktop/src-tauri/src/commands/clipping.rs#L265) | [native-clipping-client.ts:168](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L168) |
| `octavius_clipping_delete` | [clipping.rs:329](../../apps/desktop/src-tauri/src/commands/clipping.rs#L329) | [native-clipping-client.ts:174](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L174) |

## clipping_import

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_clipping_import` | [clipping_import.rs:20](../../apps/desktop/src-tauri/src/commands/clipping_import.rs#L20) | [native-clipping-client.ts:183](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L183) |

## commands

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_preview_render_set_enabled` | [commands.rs:24](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L24) | [native-preview-render-client.ts:112](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L112) |
| `octavius_preview_render_generate` | [commands.rs:42](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L42) | [native-preview-render-client.ts:116](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L116) |
| `octavius_preview_render_cancel` | [commands.rs:71](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L71) | [native-preview-render-client.ts:123](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L123) |
| `octavius_preview_render_status` | [commands.rs:83](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L83) | [native-preview-render-client.ts:126](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L126) |
| `octavius_preview_render_clear` | [commands.rs:129](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L129) | [native-preview-render-client.ts:128](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L128) |
| `octavius_preview_surface_status` | [commands.rs:8](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L8) | [native-preview-surface-host.ts:53](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L53) |
| `octavius_preview_surface_attach` | [commands.rs:14](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L14) | [native-preview-surface-host.ts:154](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L154) |
| `octavius_preview_surface_set_bounds` | [commands.rs:23](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L23) | [native-preview-surface-host.ts:132](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L132) |
| `octavius_preview_surface_set_visible` | [commands.rs:36](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L36) | [native-preview-surface-host.ts:163](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L163) |
| `octavius_preview_surface_detach` | [commands.rs:46](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L46) | [native-preview-surface-host.ts:202](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L202) |
| `octavius_preview_surface_geometry_proof` | [commands.rs:55](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L55) | [native-preview-surface-host.ts:144](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L144) |

## control

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_browser_status` | [control.rs:7](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L7) | [browser-agent-client.ts:555](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L555) |
| `octavius_browser_open` | [control.rs:27](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L27) | [browser-agent-client.ts:560](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L560), [research-browser.ts:9](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L9) |
| `octavius_browser_close` | [control.rs:100](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L100) | [browser-agent-client.ts:565](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L565), [research-browser.ts:24](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L24) |
| `octavius_browser_command` | [control.rs:143](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L143) | [browser-agent-client.ts:455](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L455), [research-browser.ts:39](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L39) |
| `octavius_browser_perceive` | [control.rs:171](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L171) | [browser-agent-client.ts:754](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L754) |
| `octavius_browser_act` | [control.rs:211](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L211) | [browser-agent-client.ts:786](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L786), [research-browser.ts:644](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L644) |
| `octavius_browser_diagnostics` | [control.rs:230](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L230) | No literal found |
| `octavius_browser_diag_snapshot` | [control.rs:244](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L244) | [browser-diagnostics.ts:53](../../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L53) |
| `octavius_browser_diag_events` | [control.rs:289](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L289) | [browser-diagnostics.ts:67](../../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L67) |
| `octavius_browser_spawn_matrix` | [control.rs:265](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L265) | No literal found |
| `octavius_browser_spawn_reproducer` | [control.rs:278](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L278) | No literal found |
| `octavius_browser_stop` | [control.rs:313](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L313) | [browser-agent-client.ts:577](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L577), [research-browser.ts:264](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L264) |
| `octavius_browser_authorize` | [control.rs:357](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L357) | [browser-agent-client.ts:984](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L984), [research-browser.ts:294](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L294) |
| `octavius_browser_list_sessions` | [control.rs:366](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L366) | [browser-agent-client.ts:571](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L571) |
| `octavius_browser_clear_session` | [control.rs:379](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L379) | [browser-agent-client.ts:567](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L567) |
| `octavius_browser_window_minimize` | [control.rs:401](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L401) | [browser-agent-client.ts:598](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L598) |
| `octavius_browser_window_front` | [control.rs:391](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L391) | [browser-agent-client.ts:601](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L601) |

## dispatch

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_dispatch` | [dispatch.rs:164](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L164) | [native-content-driver.ts:481](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L481) |
| `octavius_dispatch_fenced` | [dispatch.rs:920](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L920) | [native-content-driver.ts:550](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L550) |
| `octavius_dispatch_batch_fenced` | [dispatch.rs:835](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L835) | [native-content-driver.ts:637](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L637) |
| `octavius_project_envelope` | [dispatch.rs:876](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L876) | [native-content-driver.ts:492](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L492) |
| `octavius_transaction_status` | [dispatch.rs:885](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L885) | [native-content-driver.ts:496](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L496) |
| `octavius_undo` | [dispatch.rs:451](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L451) | [native-history-client.ts:69](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L69) |
| `octavius_redo` | [dispatch.rs:470](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L470) | [native-history-client.ts:71](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L71) |
| `octavius_batch_begin` | [dispatch.rs:492](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L492) | [native-content-driver.ts:672](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L672) |
| `octavius_batch_end` | [dispatch.rs:502](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L502) | [native-content-driver.ts:679](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L679) |
| `octavius_batch_cancel` | [dispatch.rs:524](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L524) | [native-content-driver.ts:688](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L688) |
| `octavius_undo_redo_state` | [dispatch.rs:815](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L815) | [native-history-client.ts:75](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L75) |
| `octavius_clipboard_copy` | [dispatch.rs:582](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L582) | [native-content-driver.ts:695](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L695) |
| `octavius_clipboard_paste` | [dispatch.rs:589](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L589) | [native-content-driver.ts:699](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L699) |
| `octavius_clipboard_cut` | [dispatch.rs:605](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L605) | No literal found |
| `octavius_effect_copy` | [dispatch.rs:619](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L619) | No literal found |
| `octavius_effect_copy_all` | [dispatch.rs:628](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L628) | No literal found |
| `octavius_effect_paste` | [dispatch.rs:634](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L634) | No literal found |
| `octavius_keyframe_add` | [dispatch.rs:640](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L640) | [native-content-driver.ts:703](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L703) |
| `octavius_keyframe_update` | [dispatch.rs:666](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L666) | [native-content-driver.ts:714](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L714) |
| `octavius_keyframe_remove` | [dispatch.rs:690](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L690) | [native-content-driver.ts:724](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L724) |
| `octavius_keyframe_move` | [dispatch.rs:710](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L710) | [native-content-driver.ts:733](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L733) |
| `octavius_mask_add` | [dispatch.rs:732](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L732) | [native-content-driver.ts:749](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L749) |
| `octavius_mask_update` | [dispatch.rs:752](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L752) | [native-content-driver.ts:758](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L758) |
| `octavius_mask_remove` | [dispatch.rs:774](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L774) | [native-content-driver.ts:774](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L774) |
| `octavius_shape_add` | [dispatch.rs:795](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L795) | No literal found |
| `octavius_track_mask` | [dispatch.rs:329](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L329) | [native-mask-tracking-client.ts:117](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L117) |
| `octavius_track_mask_cancel` | [dispatch.rs:428](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L428) | No literal found |

## export

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_export_start` | [export.rs:879](../../apps/desktop/src-tauri/src/commands/export.rs#L879) | [export-client.ts:184](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L184), [tauri-export-adapter.ts:139](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L139) |
| `octavius_export_capabilities` | [export.rs:1472](../../apps/desktop/src-tauri/src/commands/export.rs#L1472) | [export-client.ts:172](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L172) |
| `octavius_export_status` | [export.rs:1502](../../apps/desktop/src-tauri/src/commands/export.rs#L1502) | [export-client.ts:178](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L178) |
| `octavius_export_cancel` | [export.rs:1480](../../apps/desktop/src-tauri/src/commands/export.rs#L1480) | [export-client.ts:188](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L188), [tauri-export-adapter.ts:216](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L216) |
| `octavius_export_clear` | [export.rs:1508](../../apps/desktop/src-tauri/src/commands/export.rs#L1508) | No literal found |
| `octavius_export_save` | [export.rs:1526](../../apps/desktop/src-tauri/src/commands/export.rs#L1526) | [download-progress-modal.tsx:54](../../apps/editor-ui/src/features/editor/download-progress-modal.tsx#L54) |

## historical_preview

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_vcs_preview_begin` | [historical_preview.rs:205](../../apps/desktop/src-tauri/src/historical_preview.rs#L205) | [native-vcs-client.ts:343](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L343) |
| `octavius_vcs_preview_frame` | [historical_preview.rs:214](../../apps/desktop/src-tauri/src/historical_preview.rs#L214) | [native-vcs-client.ts:355](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L355) |
| `octavius_vcs_preview_end` | [historical_preview.rs:229](../../apps/desktop/src-tauri/src/historical_preview.rs#L229) | [native-vcs-client.ts:364](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L364) |

## host

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_browser_host_ensure` | [host.rs:29](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L29) | [browser-agent-client.ts:1064](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1064) |
| `octavius_browser_host_set_bounds` | [host.rs:60](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L60) | [browser-agent-client.ts:1080](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1080) |
| `octavius_browser_host_set_surface` | [host.rs:78](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L78) | [browser-agent-client.ts:1107](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1107) |
| `octavius_browser_host_geometry_proof` | [host.rs:139](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L139) | [browser-agent-client.ts:1138](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1138) |
| `octavius_browser_host_set_visible` | [host.rs:158](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L158) | [browser-agent-client.ts:1114](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1114) |
| `octavius_browser_host_window_state` | [host.rs:177](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L177) | [browser-agent-client.ts:1168](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1168) |
| `octavius_browser_host_session_info` | [host.rs:184](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L184) | [browser-agent-client.ts:1146](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1146) |
| `octavius_browser_auth_prompt` | [host.rs:109](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L109) | No literal found |
| `octavius_browser_set_popup_policy` | [host.rs:116](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L116) | No literal found |
| `octavius_browser_host_destroy` | [host.rs:192](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L192) | [browser-agent-client.ts:1196](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1196) |
| `octavius_browser_host_runtime_version` | [host.rs:206](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L206) | [browser-agent-client.ts:1181](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1181), [research-browser.ts:356](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L356) |

## mask_intel

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_mask_segment_frame` | [mask_intel.rs:85](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L85) | [object-selection-overlay.tsx:91](../../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L91), [mask-intelligent-controls.tsx:70](../../apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx#L70) |
| `octavius_mask_refine_matte` | [mask_intel.rs:220](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L220) | No literal found |
| `octavius_mask_track_sequence` | [mask_intel.rs:339](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L339) | [mask-tracking-run.ts:340](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L340) |
| `octavius_mask_invalidate_range` | [mask_intel.rs:727](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L727) | No literal found |

## mattes

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_matte_stage_begin` | [mattes.rs:372](../../apps/desktop/src-tauri/src/commands/mattes.rs#L372) | [matte-stage-client.ts:250](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L250) |
| `octavius_matte_stage_append` | [mattes.rs:387](../../apps/desktop/src-tauri/src/commands/mattes.rs#L387) | [matte-stage-client.ts:290](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L290) |
| `octavius_matte_stage_finish` | [mattes.rs:400](../../apps/desktop/src-tauri/src/commands/mattes.rs#L400) | [matte-stage-client.ts:299](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L299) |
| `octavius_matte_stage_abort` | [mattes.rs:418](../../apps/desktop/src-tauri/src/commands/mattes.rs#L418) | [matte-preview-stager.ts:84](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L84), [matte-stage-client.ts:228](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L228) |
| `octavius_matte_preview_sync` | [mattes.rs:410](../../apps/desktop/src-tauri/src/commands/mattes.rs#L410) | [matte-preview-stager.ts:85](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L85) |

## mds

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_mds_start` | [mds.rs:24](../../apps/desktop/src-tauri/src/commands/mds.rs#L24) | No literal found |
| `octavius_mds_stop` | [mds.rs:61](../../apps/desktop/src-tauri/src/commands/mds.rs#L61) | No literal found |
| `octavius_mds_pause` | [mds.rs:72](../../apps/desktop/src-tauri/src/commands/mds.rs#L72) | No literal found |
| `octavius_mds_resume` | [mds.rs:80](../../apps/desktop/src-tauri/src/commands/mds.rs#L80) | No literal found |
| `octavius_mds_flush` | [mds.rs:89](../../apps/desktop/src-tauri/src/commands/mds.rs#L89) | No literal found |
| `octavius_mds_mark` | [mds.rs:107](../../apps/desktop/src-tauri/src/commands/mds.rs#L107) | No literal found |
| `octavius_mds_annotate` | [mds.rs:117](../../apps/desktop/src-tauri/src/commands/mds.rs#L117) | No literal found |
| `octavius_mds_snapshot` | [mds.rs:128](../../apps/desktop/src-tauri/src/commands/mds.rs#L128) | No literal found |
| `octavius_mds_request_deep` | [mds.rs:135](../../apps/desktop/src-tauri/src/commands/mds.rs#L135) | No literal found |
| `octavius_mds_status` | [mds.rs:144](../../apps/desktop/src-tauri/src/commands/mds.rs#L144) | [mds-client.ts:246](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L246) |
| `octavius_mds_alloc_ids` | [mds.rs:157](../../apps/desktop/src-tauri/src/commands/mds.rs#L157) | No literal found |
| `octavius_mds_alloc_span` | [mds.rs:166](../../apps/desktop/src-tauri/src/commands/mds.rs#L166) | No literal found |
| `octavius_mds_clock_sync` | [mds.rs:97](../../apps/desktop/src-tauri/src/commands/mds.rs#L97) | [mds-client.ts:218](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L218) |
| `octavius_mds_record_events` | [mds.rs:176](../../apps/desktop/src-tauri/src/commands/mds.rs#L176) | [mds-client.ts:353](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L353) |
| `octavius_mds_record_interaction` | [mds.rs:187](../../apps/desktop/src-tauri/src/commands/mds.rs#L187) | [mds-client.ts:727](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L727) |
| `octavius_mds_note_runtime_activity` | [mds.rs:220](../../apps/desktop/src-tauri/src/commands/mds.rs#L220) | [mds-client.ts:776](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L776) |
| `octavius_mds_record_visual_state` | [mds.rs:232](../../apps/desktop/src-tauri/src/commands/mds.rs#L232) | [mds-client.ts:782](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L782) |
| `octavius_mds_analyze` | [mds.rs:243](../../apps/desktop/src-tauri/src/commands/mds.rs#L243) | No literal found |
| `octavius_mds_registry` | [mds.rs:251](../../apps/desktop/src-tauri/src/commands/mds.rs#L251) | No literal found |
| `octavius_mds_self_check` | [mds.rs:267](../../apps/desktop/src-tauri/src/commands/mds.rs#L267) | No literal found |

## media

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_probe_media` | [media.rs:141](../../apps/desktop/src-tauri/src/commands/media.rs#L141) | [native-media-client.ts:169](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L169) |
| `octavius_pick_media` | [media.rs:220](../../apps/desktop/src-tauri/src/commands/media.rs#L220) | [native-media-client.ts:162](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L162) |
| `octavius_assets_init` | [media.rs:241](../../apps/desktop/src-tauri/src/commands/media.rs#L241) | [native-media-client.ts:192](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L192) |
| `octavius_import_media` | [media.rs:646](../../apps/desktop/src-tauri/src/commands/media.rs#L646) | [native-media-client.ts:172](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L172) |
| `octavius_prepare_relink_media` | [media.rs:728](../../apps/desktop/src-tauri/src/commands/media.rs#L728) | [native-media-client.ts:175](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L175) |
| `octavius_cancel_import` | [media.rs:790](../../apps/desktop/src-tauri/src/commands/media.rs#L790) | [native-media-client.ts:178](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L178) |
| `octavius_extract_audio` | [media.rs:1092](../../apps/desktop/src-tauri/src/commands/media.rs#L1092) | [native-media-client.ts:185](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L185) |
| `octavius_ingest_blob_start` | [media.rs:827](../../apps/desktop/src-tauri/src/commands/media.rs#L827) | [native-media-client.ts:195](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L195) |
| `octavius_ingest_blob_chunk` | [media.rs:879](../../apps/desktop/src-tauri/src/commands/media.rs#L879) | [native-media-client.ts:200](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L200) |
| `octavius_ingest_blob_abort` | [media.rs:902](../../apps/desktop/src-tauri/src/commands/media.rs#L902) | [native-media-client.ts:204](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L204) |
| `octavius_ingest_blob_finish` | [media.rs:964](../../apps/desktop/src-tauri/src/commands/media.rs#L964) | [native-media-client.ts:208](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L208) |
| `octavius_drop_media` | [media.rs:1391](../../apps/desktop/src-tauri/src/commands/media.rs#L1391) | No literal found |
| `octavius_get_media` | [media.rs:1430](../../apps/desktop/src-tauri/src/commands/media.rs#L1430) | [native-media-client.ts:180](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L180) |
| `octavius_media_slot_metrics` | [media.rs:1450](../../apps/desktop/src-tauri/src/commands/media.rs#L1450) | No literal found |
| `octavius_timeline_metrics` | [media.rs:1457](../../apps/desktop/src-tauri/src/commands/media.rs#L1457) | No literal found |
| `octavius_record_timeline_metric` | [media.rs:1464](../../apps/desktop/src-tauri/src/commands/media.rs#L1464) | [upload-store.ts:75](../../apps/editor-ui/src/store/upload-store.ts#L75) |
| `octavius_media_slot_metrics_reset` | [media.rs:1475](../../apps/desktop/src-tauri/src/commands/media.rs#L1475) | No literal found |
| `octavius_web_search` | [media.rs:13](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L13) | [web-search-tools.ts:47](../../apps/editor-ui/src/features/editor/ai/tools/web-search-tools.ts#L47), [research-browser.ts:563](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L563) |
| `octavius_media_search` | [media.rs:47](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L47) | [part_01.ts:76](../../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L76) |
| `octavius_media_fetch` | [media.rs:81](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L81) | [part_02.ts:234](../../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L234) |

## playback

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_playback_play` | [playback.rs:150](../../apps/desktop/src-tauri/src/commands/playback.rs#L150) | [use-export-workspace.ts:342](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L342), [native-transport-driver.ts:179](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L179) |
| `octavius_playback_pause` | [playback.rs:181](../../apps/desktop/src-tauri/src/commands/playback.rs#L181) | [use-export-workspace.ts:342](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L342), [native-transport-driver.ts:181](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L181) |
| `octavius_playback_stop` | [playback.rs:194](../../apps/desktop/src-tauri/src/commands/playback.rs#L194) | [native-transport-driver.ts:223](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L223) |
| `octavius_playback_seek` | [playback.rs:205](../../apps/desktop/src-tauri/src/commands/playback.rs#L205) | [use-export-workspace.ts:332](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L332), [native-transport-driver.ts:196](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L196) |
| `octavius_playback_step_frame` | [playback.rs:229](../../apps/desktop/src-tauri/src/commands/playback.rs#L229) | [native-transport-driver.ts:212](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L212) |
| `octavius_playback_set_rate` | [playback.rs:236](../../apps/desktop/src-tauri/src/commands/playback.rs#L236) | [native-transport-driver.ts:227](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L227) |
| `octavius_playback_set_loop` | [playback.rs:244](../../apps/desktop/src-tauri/src/commands/playback.rs#L244) | [native-transport-driver.ts:233](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L233) |
| `octavius_playback_get_transport` | [playback.rs:256](../../apps/desktop/src-tauri/src/commands/playback.rs#L256) | [native-transport-driver.ts:243](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L243) |
| `octavius_playback_tick` | [playback.rs:270](../../apps/desktop/src-tauri/src/commands/playback.rs#L270) | [mds-client.ts:578](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L578) |
| `octavius_playback_sync_from_store` | [playback.rs:283](../../apps/desktop/src-tauri/src/commands/playback.rs#L283) | [native-transport-driver.ts:249](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L249) |

## preview

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_preview_diagnostics` | [preview.rs:42](../../apps/desktop/src-tauri/src/commands/preview.rs#L42) | [native-readback-client.ts:176](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L176) |
| `octavius_evaluate_scene` | [preview.rs:246](../../apps/desktop/src-tauri/src/commands/preview.rs#L246) | No literal found |
| `octavius_evaluate_scene_at_playhead` | [preview.rs:256](../../apps/desktop/src-tauri/src/commands/preview.rs#L256) | No literal found |
| `octavius_render_frame` | [preview.rs:545](../../apps/desktop/src-tauri/src/commands/preview.rs#L545) | [export-client.ts:206](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L206), [native-preview-driver.ts:199](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L199) |
| `octavius_preview_readback` | [preview.rs:653](../../apps/desktop/src-tauri/src/commands/preview.rs#L653) | [native-readback-client.ts:174](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L174) |
| `octavius_preview_config` | [preview.rs:670](../../apps/desktop/src-tauri/src/commands/preview.rs#L670) | [native-preview-driver.ts:165](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L165) |
| `octavius_preview_get_config` | [preview.rs:692](../../apps/desktop/src-tauri/src/commands/preview.rs#L692) | No literal found |
| `octavius_preview_perf_snapshot` | [preview.rs:719](../../apps/desktop/src-tauri/src/commands/preview.rs#L719) | [preview-perf-transport.ts:397](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L397) |
| `octavius_preview_perf_export` | [preview.rs:740](../../apps/desktop/src-tauri/src/commands/preview.rs#L740) | [preview-perf-transport.ts:407](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L407) |
| `octavius_preview_perf_reset` | [preview.rs:769](../../apps/desktop/src-tauri/src/commands/preview.rs#L769) | [preview-perf-transport.ts:417](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L417) |
| `octavius_preview_diag` | [preview.rs:844](../../apps/desktop/src-tauri/src/commands/preview.rs#L844) | [mds-client.ts:581](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L581), [native-readback-client.ts:184](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L184), [stage5-telemetry.ts:157](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L157) |
| `octavius_preview_decode_diagnosis` | [preview.rs:921](../../apps/desktop/src-tauri/src/commands/preview.rs#L921) | [native-readback-client.ts:180](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L180) |

## preview_stream

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_preview_attach_stream` | [preview_stream.rs:29](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L29) | [webgpu-preview-canvas.tsx:527](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L527) |
| `octavius_preview_detach_stream` | [preview_stream.rs:100](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L100) | [webgpu-preview-canvas.tsx:327](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L327) |
| `octavius_preview_stream_status` | [preview_stream.rs:122](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L122) | No literal found |
| `octavius_preview_ack` | [preview_stream.rs:147](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L147) | [mds-client.ts:579](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L579), [webgpu-preview-canvas.tsx:415](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L415) |
| `octavius_preview_fetched` | [preview_stream.rs:132](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L132) | [mds-client.ts:580](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L580), [webgpu-preview-canvas.tsx:491](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L491) |
| `octavius_preview_presentation_status` | [preview_stream.rs:218](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L218) | No literal found |

## project

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_new_project` | [project.rs:12](../../apps/desktop/src-tauri/src/commands/project.rs#L12) | [native-persistence-client.ts:217](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L217) |
| `octavius_project_io_begin` | [project.rs:57](../../apps/desktop/src-tauri/src/commands/project.rs#L57) | [native-persistence-client.ts:196](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L196) |
| `octavius_project_save` | [project.rs:136](../../apps/desktop/src-tauri/src/commands/project.rs#L136) | [native-persistence-client.ts:199](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L199) |
| `octavius_project_save_copy` | [project.rs:152](../../apps/desktop/src-tauri/src/commands/project.rs#L152) | [native-persistence-client.ts:202](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L202) |
| `octavius_project_save_current` | [project.rs:164](../../apps/desktop/src-tauri/src/commands/project.rs#L164) | [native-persistence-client.ts:205](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L205) |
| `octavius_project_load` | [project.rs:258](../../apps/desktop/src-tauri/src/commands/project.rs#L258) | [native-persistence-client.ts:210](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L210) |
| `octavius_project_hydrate` | [project.rs:350](../../apps/desktop/src-tauri/src/commands/project.rs#L350) | [native-persistence-client.ts:226](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L226) |
| `octavius_get_project` | [project.rs:518](../../apps/desktop/src-tauri/src/commands/project.rs#L518) | [native-persistence-client.ts:221](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L221) |
| `octavius_store_revision` | [project.rs:529](../../apps/desktop/src-tauri/src/commands/project.rs#L529) | [native-history-client.ts:81](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L81) |
| `octavius_store_fence` | [project.rs:535](../../apps/desktop/src-tauri/src/commands/project.rs#L535) | [native-content-driver.ts:488](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L488) |

## research_acquisition

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_browser_research_acquire` | [research_acquisition.rs:50](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L50) | [browser-agent-client.ts:728](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L728), [research-browser.ts:467](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L467) |
| `octavius_browser_research_fulfill` | [research_acquisition.rs:590](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L590) | [browser-agent-client.ts:704](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L704), [research-browser.ts:483](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L483) |
| `octavius_browser_import_download` | [research_acquisition.rs:718](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L718) | [browser-agent-client.ts:992](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L992), [research-browser.ts:324](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L324) |
| `octavius_browser_add_to_timeline` | [research_acquisition.rs:809](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L809) | [browser-agent-client.ts:1005](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1005), [research-browser.ts:340](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L340) |
| `octavius_research_extract` | [research_acquisition.rs:910](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L910) | [research-tools.ts:54](../../apps/editor-ui/src/features/editor/ai/tools/research-tools.ts#L54), [research-browser.ts:547](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L547) |

## research_session

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_browser_research_start` | [research_session.rs:143](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L143) | [browser-agent-client.ts:623](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L623), [research-browser.ts:372](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L372) |
| `octavius_browser_research_discover` | [research_session.rs:215](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L215) | [browser-agent-client.ts:648](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L648), [research-browser.ts:404](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L404) |
| `octavius_browser_research_expand` | [research_session.rs:29](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L29) | [browser-agent-client.ts:634](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L634), [research-browser.ts:388](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L388) |
| `octavius_browser_research_status` | [research_session.rs:12](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L12) | [browser-agent-client.ts:656](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L656), [research-browser.ts:419](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L419) |
| `octavius_browser_research_takeover` | [research_session.rs:54](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L54) | [browser-agent-client.ts:669](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L669), [research-browser.ts:435](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L435) |
| `octavius_browser_research_resume` | [research_session.rs:119](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L119) | [browser-agent-client.ts:687](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L687), [research-browser.ts:451](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L451) |

## scopes

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_compute_scopes` | [scopes.rs:29](../../apps/desktop/src-tauri/src/commands/scopes.rs#L29) | No literal found |

## snap

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_snap_begin` | [snap.rs:96](../../apps/desktop/src-tauri/src/commands/snap.rs#L96) | No literal found |
| `octavius_snap_evaluate` | [snap.rs:119](../../apps/desktop/src-tauri/src/commands/snap.rs#L119) | No literal found |
| `octavius_snap_end` | [snap.rs:164](../../apps/desktop/src-tauri/src/commands/snap.rs#L164) | No literal found |

## source_monitor

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_source_open` | [source_monitor.rs:29](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L29) | [source-monitor-store.ts:173](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L173) |
| `octavius_source_close` | [source_monitor.rs:272](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L272) | [source-monitor-store.ts:224](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L224) |
| `octavius_source_play` | [source_monitor.rs:288](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L288) | [source-monitor-store.ts:260](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L260) |
| `octavius_source_pause` | [source_monitor.rs:335](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L335) | [source-monitor-store.ts:275](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L275) |
| `octavius_source_seek` | [source_monitor.rs:356](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L356) | [source-monitor-store.ts:302](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L302) |
| `octavius_source_step_frame` | [source_monitor.rs:385](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L385) | [source-monitor-store.ts:316](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L316) |

## source_stream

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_source_status` | [source_stream.rs:15](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L15) | [source-monitor-store.ts:110](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L110) |
| `octavius_source_attach_stream` | [source_stream.rs:70](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L70) | [webgpu-preview-canvas.tsx:523](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L523) |
| `octavius_source_detach_stream` | [source_stream.rs:103](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L103) | [webgpu-preview-canvas.tsx:323](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L323) |
| `octavius_source_ack` | [source_stream.rs:130](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L130) | [webgpu-preview-canvas.tsx:398](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L398) |
| `octavius_source_fetched` | [source_stream.rs:118](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L118) | [webgpu-preview-canvas.tsx:484](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L484) |

## system

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_ping` | [system.rs:10](../../apps/desktop/src-tauri/src/commands/system.rs#L10) | [native-event-bridge.ts:125](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L125) |
| `octavius_clock_anchor` | [system.rs:18](../../apps/desktop/src-tauri/src/commands/system.rs#L18) | [stage5-telemetry.ts:138](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L138) |
| `octavius_versions` | [system.rs:25](../../apps/desktop/src-tauri/src/commands/system.rs#L25) | No literal found |
| `octavius_runtime_status` | [system.rs:37](../../apps/desktop/src-tauri/src/commands/system.rs#L37) | No literal found |
| `octavius_system_telemetry` | [system.rs:57](../../apps/desktop/src-tauri/src/commands/system.rs#L57) | [preview-perf-transport.ts:424](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L424), [stage5-telemetry.ts:160](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L160) |
| `octavius_resource_telemetry_start` | [system.rs:64](../../apps/desktop/src-tauri/src/commands/system.rs#L64) | No literal found |
| `octavius_resource_telemetry_stop` | [system.rs:75](../../apps/desktop/src-tauri/src/commands/system.rs#L75) | No literal found |
| `octavius_resource_telemetry_summary` | [system.rs:82](../../apps/desktop/src-tauri/src/commands/system.rs#L82) | [mds-client.ts:585](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L585), [stage5-telemetry.ts:155](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L155) |
| `octavius_resource_telemetry_export` | [system.rs:104](../../apps/desktop/src-tauri/src/commands/system.rs#L104) | [stage5-telemetry.ts:156](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L156) |
| `octavius_perf_snapshot` | [system.rs:160](../../apps/desktop/src-tauri/src/commands/system.rs#L160) | [stage5-telemetry.ts:158](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L158) |
| `octavius_clock_probe` | [system.rs:155](../../apps/desktop/src-tauri/src/commands/system.rs#L155) | No literal found |

## track_forward

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_track_forward_selection` | [track_forward.rs:21](../../apps/desktop/src-tauri/src/commands/track_forward.rs#L21) | [track-forward-selection.ts:32](../../apps/editor-ui/src/features/editor/engine/track-forward-selection.ts#L32) |

## vcs

| Command | Rust definition | Frontend literal references |
|---|---|---|
| `octavius_vcs_current_state` | [vcs.rs:131](../../apps/desktop/src-tauri/src/commands/vcs.rs#L131) | [native-vcs-client.ts:255](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L255) |
| `octavius_vcs_save_version` | [vcs.rs:168](../../apps/desktop/src-tauri/src/commands/vcs.rs#L168) | [native-vcs-client.ts:264](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L264) |
| `octavius_vcs_get_graph` | [vcs.rs:242](../../apps/desktop/src-tauri/src/commands/vcs.rs#L242) | [native-vcs-client.ts:275](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L275) |
| `octavius_vcs_list_versions` | [vcs.rs:251](../../apps/desktop/src-tauri/src/commands/vcs.rs#L251) | [native-vcs-client.ts:280](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L280) |
| `octavius_vcs_compare_versions` | [vcs.rs:260](../../apps/desktop/src-tauri/src/commands/vcs.rs#L260) | [native-vcs-client.ts:288](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L288) |
| `octavius_vcs_switch_branch` | [vcs.rs:284](../../apps/desktop/src-tauri/src/commands/vcs.rs#L284) | [native-vcs-client.ts:296](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L296) |
| `octavius_vcs_create_branch` | [vcs.rs:332](../../apps/desktop/src-tauri/src/commands/vcs.rs#L332) | [native-vcs-client.ts:309](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L309) |
| `octavius_vcs_restore_version` | [vcs.rs:349](../../apps/desktop/src-tauri/src/commands/vcs.rs#L349) | [native-vcs-client.ts:323](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L323) |
| `octavius_vcs_preview_version` | [vcs.rs:371](../../apps/desktop/src-tauri/src/commands/vcs.rs#L371) | [native-vcs-client.ts:333](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L333) |
| `octavius_vcs_historical_export` | [vcs.rs:385](../../apps/desktop/src-tauri/src/commands/vcs.rs#L385) | [native-vcs-client.ts:380](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L380) |
| `octavius_vcs_combine_branches` | [vcs.rs:450](../../apps/desktop/src-tauri/src/commands/vcs.rs#L450) | [native-vcs-client.ts:407](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L407) |
| `octavius_vcs_revert_commit` | [vcs.rs:806](../../apps/desktop/src-tauri/src/commands/vcs.rs#L806) | No literal found |
| `octavius_vcs_cherry_pick` | [vcs.rs:824](../../apps/desktop/src-tauri/src/commands/vcs.rs#L824) | [native-vcs-client.ts:422](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L422) |
| `octavius_vcs_list_milestones` | [vcs.rs:842](../../apps/desktop/src-tauri/src/commands/vcs.rs#L842) | No literal found |
| `octavius_vcs_render_dependency_manifest` | [vcs.rs:852](../../apps/desktop/src-tauri/src/commands/vcs.rs#L852) | No literal found |
| `octavius_vcs_verify_render_dependencies` | [vcs.rs:872](../../apps/desktop/src-tauri/src/commands/vcs.rs#L872) | No literal found |
| `octavius_vcs_create_milestone` | [vcs.rs:498](../../apps/desktop/src-tauri/src/commands/vcs.rs#L498) | [native-vcs-client.ts:439](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L439) |
| `octavius_vcs_delete_milestone` | [vcs.rs:517](../../apps/desktop/src-tauri/src/commands/vcs.rs#L517) | [native-vcs-client.ts:452](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L452) |
| `octavius_vcs_rollback_branch` | [vcs.rs:532](../../apps/desktop/src-tauri/src/commands/vcs.rs#L532) | [native-vcs-client.ts:463](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L463) |
| `octavius_vcs_scan_recovery` | [vcs.rs:554](../../apps/desktop/src-tauri/src/commands/vcs.rs#L554) | [native-vcs-client.ts:473](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L473) |
| `octavius_vcs_recover_candidate` | [vcs.rs:566](../../apps/desktop/src-tauri/src/commands/vcs.rs#L566) | [native-vcs-client.ts:478](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L478) |
| `octavius_vcs_discard_recovery_candidate` | [vcs.rs:605](../../apps/desktop/src-tauri/src/commands/vcs.rs#L605) | [native-vcs-client.ts:487](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L487) |
| `octavius_vcs_trigger_recovery_snapshot` | [vcs.rs:621](../../apps/desktop/src-tauri/src/commands/vcs.rs#L621) | [native-vcs-client.ts:496](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L496) |
| `octavius_vcs_history_page` | [vcs.rs:904](../../apps/desktop/src-tauri/src/commands/vcs.rs#L904) | No literal found |
| `octavius_vcs_update_milestone` | [vcs.rs:918](../../apps/desktop/src-tauri/src/commands/vcs.rs#L918) | No literal found |
| `octavius_vcs_unprotect_milestone` | [vcs.rs:936](../../apps/desktop/src-tauri/src/commands/vcs.rs#L936) | No literal found |
| `octavius_vcs_verify_integrity` | [vcs.rs:949](../../apps/desktop/src-tauri/src/commands/vcs.rs#L949) | No literal found |
| `octavius_vcs_garbage_collect` | [vcs.rs:959](../../apps/desktop/src-tauri/src/commands/vcs.rs#L959) | No literal found |
| `octavius_vcs_list_blocking_transactions` | [vcs.rs:971](../../apps/desktop/src-tauri/src/commands/vcs.rs#L971) | No literal found |
| `octavius_vcs_abandon_conflict` | [vcs.rs:981](../../apps/desktop/src-tauri/src/commands/vcs.rs#L981) | No literal found |
| `octavius_vcs_resolve_conflict` | [vcs.rs:1003](../../apps/desktop/src-tauri/src/commands/vcs.rs#L1003) | No literal found |
