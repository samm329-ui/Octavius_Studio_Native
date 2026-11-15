# 08 — AI Parity Matrix (lock-contract)

One authoritative table. Every human-editable capability gets exactly one row.
No row may stay empty — that is the "never discover a missing feature later"
guarantee, and `tests/agent-x-parity-matrix.test.ts` fails the build if a cell
is empty, names a nonexistent tool, or claims verification it does not perform.

Product contract that governs every row: the user speaks naturally, the agent
chooses tools, and a value it cannot invent is **asked for in natural
language** — never rendered as a control.

## Matrix

| Editor capability | Human UI control | Agent tool | Engine API | Required inputs (field class) | Resolver | Verification (re-read) | Undo | Profile |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Timeline trim | trim handles | `trim_clip` | trim action | clip (auto-derivable), duration (required) | clip ladder | clip `display.to - display.from` equals requested | yes (task) | editor_core |
| Split at playhead | playhead + split | `split_clip` | split action | clip (auto-derivable), at (user-choice) | clip ladder | two clips exist with contiguous bounds | yes (task) | editor_core |
| Move / reorder clip | drag on timeline | `move_clip` | move action | clip (auto-derivable), target (required) | clip ladder | clip `display.from` and `trackId` match | yes (task) | editor_core |
| Delete clip | delete key | `delete_clip` | delete action | clip (auto-derivable) | clip ladder | `clips[id]` is absent | yes (task) | editor_core |
| Ripple delete | ripple toggle | `ripple_delete` | ripple action | clips (auto-derivable) | clip set | neighbouring clips closed the gap | yes (task) | editor_core |
| Duplicate clip | duplicate action | `duplicate_clip` | add clip | clip (auto-derivable) | clip ladder | new clip id exists after source | yes (task) | editor_core |
| Merge / unmerge clips | merge button | `merge_clips` / `unmerge_clip` | clip ops | clips (auto-derivable) | clip set | single merged clip, duration summed | yes (task) | editor_core |
| Clip speed | speed field | `update_clip_properties` | property update | clip (auto-derivable), rate (user-choice) | clip ladder | `playbackRate` re-read equals requested | yes (task) | editor_core |
| Clip label / name | label field | `set_clip_label` / `rename_clip` | property update | clip (auto-derivable), text (required) | clip ladder | `name` re-read equals requested | yes (task) | editor_core |
| Selection | click on timeline | `select_clip` / `select_all` / `select_track` | selection state | target (auto-derivable) | clip/track ladder | `ui.selection` re-read | no (read-only) | editor_core |
| Add / delete / insert track | track header menu | `add_track` / `delete_track` / `insert_track` | track ops | kind (required), name (optional) | track ladder | `tracks[id]` presence | yes (task) | editor_core |
| Reorder tracks | drag track | `reorder_track` | track order | track (auto-derivable) | track ladder | `order` re-read | yes (task) | editor_core |
| Playhead | timeline scrubber | `update_track` / transport control | playhead state | time (required) | time parser | `ui.playheadTime` re-read | no (read-only) | editor_core |
| Apply effect | effects panel | `apply_effect` | effect add | clip (auto-derivable), kind (required) | clip ladder | effect id present on clip | yes (task) | editor_core |
| Edit effect params | effect controls | `update_effect` | effect update | clip (auto-derivable), kind (required), params (required) | clip ladder | `appliedEffects` params re-read | yes (task) | editor_core |
| Remove effect | effect delete | `remove_effect` | effect remove | clip (auto-derivable), kind (required) | clip ladder | effect id absent | yes (task) | editor_core |
| Transition | transition panel | `apply_transition` / `update_transition` / `remove_transition` | transition API | A/B (auto-derivable), type (user-choice) | clip ladder | transition clip re-read from `clips` | yes (task) | editor_core |
| Keyframes | keyframe panel | `set_keyframe` / `update_keyframe` / `remove_keyframe` | keyframe API | clip (auto-derivable), property (required), points (required) | clip ladder | `get_keyframes` re-read matches | yes (task) | keyframe |
| Keyframe copy/paste | copy buttons | `copy_keyframes` / `paste_keyframes` / `clear_clip_keyframes` | keyframe API | clip (auto-derivable) | clip ladder | target keyframe set re-read | yes (task) | keyframe |
| Text | text panel | `add_text` / `update_text` | text clip API | text (required), clip (auto-derivable) | clip ladder | caption/text clip content re-read | yes (task) | editor_core |
| Color / Lumetri | Lumetri panel | `apply_color_grading` / `update_color_grading` / `set_rgb_curve` / `set_hue_sat_curve` / `set_hsl_secondary` | color API | clip (auto-derivable), params (required) | clip ladder | grading state re-read from clip | yes (task) | color |
| Vignette / reset color | Lumetri controls | `set_vignette` / `reset_color_grading_module` / `toggle_color_grading` | color API | clip (auto-derivable), amount (user-choice) | clip ladder | vignette params re-read | yes (task) | color |
| Masks | mask panel | `add_mask` / `update_mask` / `remove_mask` / `list_masks` | mask API | clip (auto-derivable), shape (required) | clip ladder | mask set re-read | yes (task) | mask |
| Blend mode | layer blend dropdown | `set_blend_mode` / `get_blend_mode` | style API | clip (auto-derivable), mode (user-choice) | clip ladder | blend mode re-read | yes (task) | mask |
| Audio effects | audio panel | `apply_audio_effect` / `update_audio_effect` / `remove_audio_effect` / `list_audio_effects` | audio graph | clip (auto-derivable), kind (required) | clip ladder | audio effect chain re-read | yes (task) | audio |
| Audio fades | fade handles | `set_audio_fades` | audio graph | clip (auto-derivable), durations (user-choice) | clip ladder | fade in/out re-read | yes (task) | audio |
| Ducking | ducking control | `duck_audio_under_clips` / `reset_audio_ducking` | audio graph | clips (auto-derivable) | clip set | ducking params re-read | yes (task) | audio |
| Silence analysis | analyze popup | `analyze_silence` | speech-island analysis | clip (auto-derivable), mode (user-choice) | clip ladder | gap list returned, no mutation | no (read-only) | audio |
| Silence removal | silence popup | `remove_silence` | silence engine | clip (auto-derivable), mode (user-choice) | clip ladder | clip duration re-read equals cut plan | yes (task) | audio |
| Captions (manual) | caption panel | `add_caption` / `update_caption` | caption clip API | text (required), clip (auto-derivable) | clip ladder | caption clip text re-read | yes (task) | caption |
| Transcription | caption panel | `transcribe_media` | caption backend | asset (auto-derivable), language (explicit→use / detectable→detect / else ask) | upload ladder | S-track clips exist for the asset | yes (task) | caption |
| Project media | media panel | `import_media` / `remove_media` / `rename_asset` | media library | file (required) / asset (auto-derivable) | upload ladder | asset present/absent in library | yes (task) | media_library |
| Media folders | folder tree | `create_folder` / `rename_folder` / `delete_folder` / `move_media_to_folder` | media library | folder (required) | folder ladder | folder present in library | yes (task) | media_library |
| Sequence settings | sequence panel | `set_canvas_size` / `set_fps` / `set_background` / `set_timeline_playback_rate` | sequence API | value (required) | none | sequence state re-read | yes (task) | sequence |
| Markers | marker bar | marker tools | marker API | time (required), label (optional) | time parser | marker list re-read | yes (task) | editor_core |
| Animation | animation panel | animation tools | keyframe animation | clip (auto-derivable), property (required) | clip ladder | evaluated value re-read | yes (task) | keyframe |
| Export | export dialog | `export_video` | export pipeline | preset (optional), range (optional) | none | job status + artifact re-read | n/a | export |
| Connector export | export menu | `export_connector_package` / `set_export_quality` | export pipeline | quality (user-choice) | none | settings re-read | n/a | export |
| Render cache | render panel | `mark_clip_rendered` / `invalidate_clip_render` | render cache | clip (auto-derivable) | clip ladder | render flag re-read | yes (task) | render |
| Frame inspection | viewer | `inspect_frame` / `get_vision_status` | frame read | time (auto-derivable) | time parser | pixels returned, no mutation | no (read-only) | vision |
| Project state | — | `get_project_summary` / `get_media_assets` / `search_clips` / `get_clip` / `get_track` | state read | query (optional) | ladder | n/a (read-only) | no (read-only) | editor_core |
| Undo / redo agent task | undo button | `undo_agent_task` / `redo_agent_task` | task history | none | none | project re-read equals prior snapshot | yes (inverse) | help |
| Stock media search | — | `search_media` / `preview_media` / `get_media_details` / `download_and_import` | stock provider | query (required) | none | asset appears in library | yes (task) | media |
| Web research | — | `web_search` | web search | query (required) | none | results returned | no (read-only) | web |
| Browser control | browser window | `browser_open` / `browser_navigate` / `browser_observe` / `browser_click` / `browser_type` / `browser_press` / `browser_scroll` | native browser | element ref (required, must be current) | pageStateId + semantic ids | fresh observation after action | n/a | deep_browser |
| Browser page extraction | — | `page.source` / `page.links` via `research_extract` | local DOM parse | url (required) | none | extracted fields + `missing` list | no (read-only) | extract |
| Browser download | download button | `browser_authorize_action` / `browser_download` | native download | url (required), token (auto) | none | opaque `downloadId` returned | n/a | deep_browser |
| Browser → Project Media | media panel | `browser_import` | native import | downloadId (required) | none | asset exists in library | yes (task) | media_library |
| Browser → timeline | drag to timeline | `browser_add_to_timeline` | native one-transaction drop | downloadId (required), track (auto/selection), placement (auto/clarification) | track ladder | placed clip `trackId` + `display.from` re-read | yes (task) | editor_core |
| Browser auth takeover | owner badge | `browser_take_control` / `browser_resume` / `browser_pause` | native session | none | none | fresh `pageStateId` after resume | n/a | deep_browser |
| Skills | — | `create_skill` / `list_skills` / `activate_skill` | skills store | skill (required) | none | active skill re-read | n/a | help |
| Help | — | `explain_editor` | static docs | topic (optional) | none | n/a (read-only) | no (read-only) | help |

## Rules

- `user-choice` means ASK IN NATURAL LANGUAGE. A row that pairs it with a
  dropdown, checkbox or picker has drifted back toward configuration UI and the
  parity test fails.
- `Verification` names the re-read. `ok: true` is not verification.
- `Profile` must match `TOOL_PROFILES`; the planner is a firewall only.
- New UI controls cannot ship without adding their row, tool and verification.
- Tools not listed here must be added before release, or the matrix test fails
  on an unknown tool reference.
