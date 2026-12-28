# Preview native presentation status

The program monitor uses the native swapchain. Program presentation failures and skipped presents do not send pixels through ORPV or a WebView fallback. Explicit snapshot and export inspection requests still return private PNG data.

## Implemented

- Native presentations assign a monotonic sequence and retain the presented GPU output for analysis. Program identity is independent of source-stream attachments.
- Readback and scopes validate project generation and revision. Exact-sequence requests reject expired frames. Analysis work is serialized with a non-blocking admission gate.
- Audio parameter RPCs carry an installed-session token. Native validates the token and project ownership under the transport gate.
- Export inspection has a private render context, a bounded work gate, cancellation and latest-request fencing. Paused previews retry superseded requests with bounded backoff.
- Project replacement cancels private inspection, retires the program tap and hides the previous native image.

## Runtime qualification outstanding

The desktop GPU, device loss, audio device behavior, and fixed-frame preview/export parity still require a running application and representative media. The Win32 child window cannot be composited beneath WebView editor overlays. Existing overlay ownership hides the native surface; with frame fallback removed, the program image is unavailable while that ownership is active. A native-compatible overlay solution is still needed for those editing workflows.

Older reports describing ORPV recovery or fallback qualification are superseded for the program monitor.
