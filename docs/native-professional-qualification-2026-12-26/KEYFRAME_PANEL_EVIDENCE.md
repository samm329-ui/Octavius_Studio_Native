# Keyframe panel boundary evidence

The [successful run](panel-keyframe-interpolation.log) mounts the production
KeyframePanel, EngineProvider, keyframe store and native content router in
headless Edge. A loopback adapter forwards commands into the registered
Tauri MockRuntime dispatcher. The isolated native process saves and reopens
the project after each invoke and evaluates the same clip at 1,000 ms.

The fixture selects clip a at 1,000 ms. Adding a Position X key creates the
same key identity and time locally, in the native project and after reopen.
Entering 120 in the numeric value field produces 120 in the native track,
the reopened track and the evaluated transform at that time. The
interpolation selector changes the key to Hold in the native and reopened
tracks. The command sequence includes batch begin, keyframe update and batch
end for both edits.
Deleting the key removes it from all three tracks and returns evaluated X
to 0. The empty track remains present on this path.

The [two-key run](panel-keyframe-hold-parity.log) starts with a linear key
at 0 ms and adds the second at 1,000 ms. The UI sampler and native scene
both return X=60 at 500 ms after the second key is set to 120. Changing
the second key to Hold leaves the preceding segment at 60 in both samplers.
Previous keyframe selects the first key and moves the local playhead to 0.
Changing that key to Hold produces X=0 at 500 ms in both samplers and
persists the setting on reopen. This checks the tested segment's left-key
behavior. The isolated harness has no installed playback or audio driver,
so the navigation does not qualify native device seeking.

The [first value run](panel-keyframe-evaluation.log) reached the correct
evaluated value but failed because the isolated test registration omitted
batch end. The shadow harness now includes the batch endpoints and adapts
their runtime handles. The product command bodies were unchanged.

The [runner](run-isolated-tauri-ipc.py) builds a disposable source copy.
The test adapts Wry-specific handle types to MockRuntime and uses an
injected loopback transport. It does not establish WebView2 IPC delivery,
frontend event delivery, compositor pixels or physical display output.
Other properties, additional curve shapes, key movement, multi-selection
and undo remain untested by this run.

Run from the repository root with the Windows build prerequisites.

```powershell
python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --keyframes
python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --keyframes --curve
```
