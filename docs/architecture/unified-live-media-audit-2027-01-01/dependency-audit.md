# Dependency audit and release gates

## Baseline

**Verified** the inspected staging directory contains `gstlibav.dll` and libav DLLs. An isolated `gst-inspect-1.0` scan found `avdec_aac` in the staged plugin. This fails the proposed live-runtime isolation gate. The application currently configures a plugin path and scanner but does not establish an exclusive plugin search in `GstRuntimePaths::apply_env`.

**Verified** Cargo dependency inspection for `octavius-playback` with `audio-device` includes Symphonia through `ner-audio` / `ner-decoder`, GStreamer through `ner-decoder`, and CPAL through the vendored dependency. A Cargo dependency edge is not proof of a live call. The [audio audit](audio-architecture.md) identifies the live decode calls.

## Release gates

1. Stage only approved live plugin DLLs and their audited transitive dependencies. Exclude `gstlibav` and libav libraries from the live runtime. Check dependencies of every allowed DLL, including dynamically loaded libraries.
2. Set private plugin, scanner and registry paths before GStreamer initialization. Disable ambient system plugin search. Reject unexpected plugins and record the resolved factory filenames. A low rank does not prevent explicit loading.
3. Keep offline FFmpeg executables and libraries in a separate export location. Verify no live subprocess or linked library loads them. Do not remove FFmpeg from the entire installer.
4. Inspect the installed package on a clean Windows machine. Test with a hostile or unrelated system GStreamer installation on PATH. Capture loaded modules, child processes and selected decoders during live playback, import and background jobs.
5. Run the qualification matrix with missing codecs and failed device opens. Fail the release if a live operation falls back to libav, Symphonia, FFmpeg or browser media processing.
6. Repeat the audit for every supported build target and archive the package hashes, plugin list and traces. Mark final isolation verified only after those checks pass.

## Reproduction

From the repository root, run `python docs/architecture/unified-live-media-audit-2027-01-01/refresh-inventory.py` to refresh the lexical source inventory. It includes tracked and untracked nonignored source files, omits docs and vendored trees, and labels matches by path. It does not inspect binary imports or prove call reachability.

Run `cargo tree --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-playback --features audio-device -i symphonia` and repeat with `-i gstreamer` and `-i cpal`. These trees may include development dependencies. Inspect the desktop manifest and packaging separately.

For staged plugin discovery, set `PATH`, `GST_PLUGIN_PATH_1_0`, `GST_PLUGIN_SYSTEM_PATH_1_0`, `GST_PLUGIN_SCANNER_1_0` and a unique `GST_REGISTRY` in a child process. Point them at the staged runtime, disable system search, and run its `gst-inspect-1.0` for `avdec_aac`, `wasapisink` and `wasapi2sink`. The baseline scan found all three. Use a fresh registry for each package.

## Final status

The migration has not been implemented. Live dependency isolation currently fails the staging check. Runtime selection, binary dependency closure and installed-package behavior are unverified. A final passing dependency audit is a release deliverable after implementation.
