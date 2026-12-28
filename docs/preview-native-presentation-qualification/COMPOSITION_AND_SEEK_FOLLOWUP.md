# Composition and seek follow-up

## Native presentation

The diagnostic window capture showed eight coloured bars after the native child was raised. The center hit test identified `OCTAVIUS_PREVIEW_SURFACE`, parent `Tauri Window`, with no preceding sibling. The captured screen rectangle was 711 × 400. A separate qualification run copied the actual swapchain attachment before presentation and measured 119799 nonblack pixels in a 277 × 493 Bgra8UnormSrgb attachment. The copy is opt-in, requires surface COPY_SRC support and is limited to three frames. The presenter uses FIFO.

The window capture shows the pattern. Physical observation after this change remains unconfirmed. Swapchain readback cannot prove physical display.

## Seek

The initial pipeline-wide seek failed with the pipeline reporting Paused and no pending state. The video appsink now receives the seek directly after a video preroll. In-place seeks also use the video sink. Independent probes returned frames for the reported timestamps in both files, including reverse seeks. The moving clip returned PTS 3440 and 5000 ms for requests 3440 and 5013.95 ms. The static-bars clip returned PTS 1750, 3541.67, 3958.33 and 7625 ms for requests 1775, 3549.07, 3988.91 and 7639.28 ms. These probes do not qualify repeated editor scrubbing or continuous playback.

## Unavailable frames

Current failed native still renders hide the previous native image while preserving the ability to show the next successful presentation. The monitor status banners and stale-image shading were removed. A normal paused clip selection no longer requests that the native surface be hidden. Interactive tool ownership remains gated, and native selection handles remain a Stage B item. A skipped native presentation is logged as a warning to avoid the development error overlay.

The TypeScript check and a separate desktop qualification build passed. The normal editor build must be restarted to load the native changes. Repeated production scrub, playback and overlay alignment remain unqualified.
