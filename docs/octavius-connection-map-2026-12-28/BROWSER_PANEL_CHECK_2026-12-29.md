# Browser workspace check

Recorded 2026-12-29, approximately 07:30–07:34 IST (UTC+05:30).

[All screenshots](browser-panel-check-2026-12-29-0730/SCREENSHOT_INDEX.md) · [Contact sheet](browser-panel-check-2026-12-29-0730/contact-sheet.jpg)

## Observations

| Operation | Result | Evidence |
|---|---|---|
| Window → Browser | A Chrome for Testing window appeared over the editor. The Window menu and native Preview overlapped in the capture. | [03](browser-panel-check-2026-12-29-0730/03-window-menu-0.jpg), [05](browser-panel-check-2026-12-29-0730/05-browser-loaded-0.jpg) |
| New tab, link navigation | Created a tab and opened the public Chrome Web Store. Navigated to Extensions. | [09](browser-panel-check-2026-12-29-0730/09-new-tab-check-0.jpg), [10](browser-panel-check-2026-12-29-0730/10-web-store-navigation-0.jpg), [11](browser-panel-check-2026-12-29-0730/11-extensions-0.jpg) |
| Back, forward, reload | Back and forward changed the displayed page and URL. Reload was clicked and the page remained visible. Network reload was not independently verified. | [12](browser-panel-check-2026-12-29-0730/12-back-0.jpg), [13](browser-panel-check-2026-12-29-0730/13-forward-0.jpg), [14](browser-panel-check-2026-12-29-0730/14-reload-0.jpg) |
| Scroll, maximize, restore, close test tab | Page scrolled, browser dimensions changed and restored, then the created tab closed. | [15](browser-panel-check-2026-12-29-0730/15-scroll-0.jpg), [16](browser-panel-check-2026-12-29-0730/16-browser-maximized-0.jpg), [17](browser-panel-check-2026-12-29-0730/17-browser-restored-0.jpg), [18](browser-panel-check-2026-12-29-0730/18-test-tab-closed-0.jpg) |
| Address entry | Address focus was visible. Text entry was not visibly confirmed through the parent-window input target. | [06](browser-panel-check-2026-12-29-0730/06-address-focus-0.jpg), [08](browser-panel-check-2026-12-29-0730/08-address-check-0.jpg) |
| Browser close and show | Closing the Chrome window left “Browser — session still running · show” in the editor. Clicking show removed the badge temporarily, but a restored browser was not visible in the subsequent editor capture. This does not establish whether the browser was behind the editor. | [19](browser-panel-check-2026-12-29-0730/19-browser-closed-0.jpg), [21](browser-panel-check-2026-12-29-0730/21-browser-restored-0.jpg), [27](browser-panel-check-2026-12-29-0730/27-session-show-settled-0.jpg) |
| Timeline expand, seek, collapse with session running | Expansion and seek changed the timeline position. Preview overlaid the expanded Timeline in the capture, and the image occupied only part of its black rectangle after seeking and collapsing. | [32](browser-panel-check-2026-12-29-0730/32-timeline-expanded-browser-running-0.jpg), [33](browser-panel-check-2026-12-29-0730/33-seek-expanded-browser-running-0.jpg), [34](browser-panel-check-2026-12-29-0730/34-timeline-collapsed-browser-running-0.jpg) |
| Program Monitor expand, play, pause, seek, collapse | Playback timecode advanced and pause appeared to work. The expanded seek click did not visibly change timecode. The image occupied only part of the expanded black area. Collapse restored the compact layout. | [35](browser-panel-check-2026-12-29-0730/35-program-expanded-browser-running-0.jpg), [36](browser-panel-check-2026-12-29-0730/36-play-expanded-browser-running-0.jpg), [37](browser-panel-check-2026-12-29-0730/37-pause-expanded-0.jpg), [38](browser-panel-check-2026-12-29-0730/38-seek-program-expanded-0.jpg), [39](browser-panel-check-2026-12-29-0730/39-program-collapsed-0.jpg) |

## Limits

The test used the existing debug executable at `D:\octavius-tauri-target\debug\octavius-tauri-shell.exe` and the existing Next build on loopback port 3002. The executable predates the current HEAD and the exact binary/frontend revisions were not established. The browser session was running in the background for the later layout checks. Screenshots are window captures and do not independently prove physical desktop composition or exact frame identity. No root cause was established. No source changes or build were made. The test-launched editor and local server were stopped.
