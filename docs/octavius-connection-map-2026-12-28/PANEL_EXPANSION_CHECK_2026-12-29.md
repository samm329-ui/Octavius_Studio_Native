# Panel expansion and collapse check

Recorded 2026-12-29 07:19–07:25 IST (UTC+05:30). [32 screenshots](panel-expansion-check-2026-12-29-0719/SCREENSHOT_INDEX.md) and [contact sheet](panel-expansion-check-2026-12-29-0719/contact-sheet.jpg) accompany the observations.

## Observed behavior

| Check | Evidence |
|---|---|
| Expand Timeline, seek, collapse | The Timeline expanded from a double-click on its panel area. [14](panel-expansion-check-2026-12-29-0719/14-refresh-after-user-input-0.jpg) and [15](panel-expansion-check-2026-12-29-0719/15-seek-expanded-timeline-0.jpg) show the preview rectangle covering Timeline content in the captured view. [16](panel-expansion-check-2026-12-29-0719/16-timeline-collapsed-0.jpg) shows the compact layout after closing. |
| Expand Program Monitor | Expanded twice. [18](panel-expansion-check-2026-12-29-0719/18-program-expanded-settled-0.jpg) and [27](panel-expansion-check-2026-12-29-0719/27-program-expanded-again-0.jpg) show image content in the upper-left portion of the larger black monitor area. |
| Seek while expanded | Clicking and dragging the expanded scrub control did not visibly change the displayed timecode in [19–21](panel-expansion-check-2026-12-29-0719/20-expanded-seek-settled-0.jpg). This is a UI observation; input interception or the control behavior could explain it. |
| Play expanded, collapse during playback, pause | [22](panel-expansion-check-2026-12-29-0719/22-play-expanded-0.jpg) and [23](panel-expansion-check-2026-12-29-0719/23-expanded-playing-0.jpg) show advancing timecode and a “Buffering audio” notice. [24](panel-expansion-check-2026-12-29-0719/24-collapse-during-playback-0.jpg) shows the compact layout while playing. [25](panel-expansion-check-2026-12-29-0719/25-pause-after-collapse-0.jpg) shows pause. |
| Seek after collapse | [26](panel-expansion-check-2026-12-29-0719/26-seek-after-collapse-0.jpg) shows the new timecode and image, with black space beside and below the image in the capture. |
| Menus | [28](panel-expansion-check-2026-12-29-0719/28-expanded-view-menu-0.jpg) shows the upper part of the expanded View menu obscured in the capture. [31](panel-expansion-check-2026-12-29-0719/31-file-menu-after-collapse-0.jpg) shows the native image rectangle covering much of the File menu after collapse. [08](panel-expansion-check-2026-12-29-0719/08-window-menu-0.jpg) shows a similar overlap with Window. |

The apparent overlap and sizing are reproducible in the captured views. Some intermediate captures were occluded by an unrelated Chrome window, so those views are unsuitable for judging the editor. Window capture alone cannot establish every physical desktop pixel or the implementation root cause. The `07` capture shows Timeline zoom-to-fit, which did not expand the panel; the successful expansion is `13–16`.

## Environment and limits

The test used the existing debug executable at `D:\octavius-tauri-target\debug\octavius-tauri-shell.exe` with a locally served existing Next build on loopback port 3002. The executable timestamp predates HEAD `070b8fea9482ae0957c8e91c86cee7b286a654f5`; the binary and frontend revisions were not established. The configured port in the current source differs from the executable's embedded port. No build, code change or fix was made. The test-launched editor was closed and the local server stopped afterward.

No root cause, audio underrun counters, exact frame identity or physical A/V synchronization were established. The visible buffering notice is a UI signal. The check covered Timeline expansion once, Program Monitor expansion twice, compact and expanded seeks, playback/pause and menus. It did not qualify other panels or every transition under all workloads.
