# Preview fullscreen composition follow-up

## Changes

- The Program Monitor relinquishes its native child while another panel is expanded. Ownership stays with the floating panel through its closing animation.
- Bounds updates no longer show the child window. Native visibility is reconciled against the current ownership and bounds on the UI thread.
- The child window is clipped to the video stage and around registered menus, popovers and dialogs.
- Zoom changes report geometry immediately. A settled size change requests a fresh paused frame after swapchain reconfiguration.
- Unavailable scrub frames are logged as rate-limited warnings, avoiding the Next.js development error overlay for these failures.

## Desktop observation

In a separate qualification instance, I opened the saved test project and observed a visible clip in the docked monitor. I expanded the Program Monitor, closed it, expanded the Timeline, and closed it. The expanded Timeline was unobscured and the monitor returned to its docked position. The File menu also appeared over the video.

This was a manual pass on one desktop configuration. It does not qualify every menu, DPI setting, GPU, or interactive overlay tool. Stage B remains outside this pass.

## Checks

- Frontend TypeScript check and Preview contract tests.
- Native shell build with the Windows presentation changes.
- Native visibility regression test passed.
- Standalone GStreamer decode of the reported media timestamps returned non-synthetic frames. This does not establish production playback parity.
