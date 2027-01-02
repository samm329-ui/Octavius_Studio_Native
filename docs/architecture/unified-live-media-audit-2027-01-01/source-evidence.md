# Numbered source evidence

Excerpts are copied from the inspected working tree. Line numbers refer to the files at inspection time. See the lifecycle table for caller relationships.

## Session creation

[apps/desktop/src-tauri/src/commands/audio.rs:353](../../../apps/desktop/src-tauri/src/commands/audio.rs#L353)

```rust
  353  pub(crate) async fn octavius_audio_session_create(
  354      state: State<'_, AppState>,
  355      assets_dir: String,
  356      follow_transport: Option<bool>,
  357  ) -> Result<AudioSessionInfo, String> {
  358      // TEMP DIAGNOSTIC: phase clock for the session-create breakdown.
  359      let diag_t0 = std::time::Instant::now();
  360      let epoch = state.audio_session_epoch.fetch_add(1, Ordering::AcqRel);
  361      // Decode runs on a blocking worker. Stamp the transport generation now so
  362      // a session installed after a newer play/seek/stop cannot arm from the
  363      // stale intent that started the create.
  364      let audio_seq = state.audio_transition_seq.load(Ordering::Acquire);
```

## Installation fence

[apps/desktop/src-tauri/src/commands/audio.rs:411](../../../apps/desktop/src-tauri/src/commands/audio.rs#L411)

```rust
  411      let previous = {
  412          let _transition = state.transport_gate.lock();
  413          if state.audio_session_epoch.load(Ordering::Acquire) != epoch.wrapping_add(1) {
  414              return Err("audio session creation superseded".into());
  415          }
  416          let (upper, parked_ms) = {
  417              let store = state.store.lock();
  418              if store.project.id != project_id || store.epoch() != project_epoch {
  419                  return Err("audio session superseded by a project change".into());
  420              }
  421              if store.audio_revision() != audio_revision {
  422                  return Err(
  423                      "audio session superseded by a structural audio change".into(),
  424                  );
  425              }
  426              (select_duration(&store.project), store.project.ui.playhead_time)
  427          };
```

## Readiness gate

[apps/desktop/src-tauri/src/state/transport.rs:43](../../../apps/desktop/src-tauri/src/state/transport.rs#L43)

```rust
   43  pub(crate) fn arm_audio_session_if_ready(
   44      session: &mut octavius_playback::audio_session::AudioSession,
   45      time_ms: f64,
   46  ) -> bool {
   47      if session.audio_ready_at_ms(time_ms) {
   48          session.play_at(time_ms);
   49          session.is_playing()
   50      } else {
   51          if session.is_playing() {
   52              session.pause();
   53          }
   54          // Repeated requests for the same held destination must not publish
   55          // another positioned plan and flush the ring again. Compare in the
   56          // session's frame domain so sub-frame rounding cannot defeat the guard.
   57          let rate = octavius_playback::audio_session::SESSION_RATE as f64;
   58          let target = (time_ms.max(0.0) * rate / 1000.0).round() as u64;
   59          let cursor = (session.playhead_ms() * rate / 1000.0).round() as u64;
   60          if !session.is_buffering() || cursor != target {
   61              session.seek_ms(time_ms);
   62          }
   63          session.set_buffering(true);
   64          false
   65      }
   66  }
   67  
   68  /// Realign an active audio session to `time_ms` when drift exceeds the trim
   69  /// window or the transport wraps a loop. Unlike `follow_audio_session_readiness`,
```

## Readiness follow

[apps/desktop/src-tauri/src/state/transport.rs:102](../../../apps/desktop/src-tauri/src/state/transport.rs#L102)

```rust
  102  pub(crate) fn follow_audio_session_readiness(
  103      session: &mut octavius_playback::audio_session::AudioSession,
  104      time_ms: f64,
  105  ) -> bool {
  106      let ready = session.audio_ready_at_ms(time_ms);
  107      if session.is_playing() && !ready {
  108          tracing::debug!(target: "native_preview", time_ms, audio_ms = session.playhead_ms(),
  109              "audio.destination-held");
  110          session.pause();
  111          session.set_buffering(true);
  112      }
  113      if session.is_buffering() && !ready {
  114          // The video clock may advance after the hold timeout. Keep the worker
  115          // preparing the live destination, without seeking on every tick.
  116          session.request_preparation_at_ms(time_ms);
  117      } else if !session.is_playing() && session.is_buffering() && ready {
  118          // Only a session explicitly parked by this gate is resumed. A user
  119          // pause or an underrun auto-pause must stay parked.
  120          tracing::debug!(target: "native_preview", time_ms, audio_ms = session.playhead_ms(),
  121              "audio.destination-ready");
```

## Preparation worker

[rust/engine/crates/octavius-playback/src/audio_session.rs:1497](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1497)

```rust
 1497  fn prep_worker_main(
 1498      prep_shared: Arc<PrepShared>,
 1499      shared: Arc<SharedIo>,
 1500      state: Arc<Mutex<SessionState>>,
 1501      prep_store: Arc<Mutex<Vec<SessionClipPrep>>>,
 1502      snapshot: ExportSnapshot,
 1503      assets_dir: std::path::PathBuf,
 1504  ) {
 1505      let snapshot_end = snapshot_end_frame(&snapshot);
 1506      let mut deferred = HashMap::<PrepJob, std::time::Instant>::new();
 1507      loop {
 1508          if prep_shared.shutdown.load(Ordering::Relaxed) {
```

## Window preparation

[rust/engine/crates/octavius-playback/src/audio_session.rs:5844](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5844)

```rust
 5844  fn prepare_audio_window_cancellable(
 5845      snapshot: &ExportSnapshot,
 5846      clip: &ExportClip,
 5847      assets_dir: &Path,
 5848      window_index: usize,
 5849      total_windows: usize,
 5850      overlay_effects: &[Effect],
 5851      cancel: &dyn Fn() -> bool,
 5852  ) -> Result<Option<(Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>)>> {
 5853      let mapping_stage = ner_decoder::audio_stage_trace::stage("source_window_mapping");
 5854      anyhow::ensure!(!cancel(), "audio window preparation cancelled");
 5855      let trim_span_ms = (clip.trim.to - clip.trim.from).max(0.0);
 5856      let seg_start_ms = window_index as f64 * WINDOW_MS;
 5857      let seg_end_ms = (seg_start_ms + WINDOW_MS).min(trim_span_ms);
 5858      if seg_end_ms <= seg_start_ms {
 5859          anyhow::bail!("window {window_index} outside trim span");
 5860      }
 5861      let decode_start_ms = (clip.trim.from + seg_start_ms - WINDOW_PAD_MS).max(clip.trim.from);
```

## Native dry decode

[rust/export/crates/audio/src/lib.rs:3464](../../../rust/export/crates/audio/src/lib.rs#L3464)

```rust
 3464      pub fn prepare_dry_clip_cancellable(
 3465          &self,
 3466          snapshot: &ExportSnapshot,
 3467          clip: &ner_protocol::snapshot::ExportClip,
 3468          assets_dir: &Path,
 3469          cancel: &dyn Fn() -> bool,
 3470      ) -> Result<Option<PreparedDryClip>> {
 3471          let mapping_stage = ner_decoder::audio_stage_trace::stage("source_path_and_time_mapping");
 3472          anyhow::ensure!(!cancel(), "audio preparation cancelled");
 3473          let is_video = clip.clip_type == "video";
 3474          if clip.clip_type != "audio" && !is_video {
 3475              return Ok(None);
 3476          }
 3477          let any_solo = snapshot.tracks.iter().any(|t| t.solo);
 3478          let track_state = audio_track_state(snapshot, &clip.track_id);
```

## Decode policy

[rust/export/crates/audio/src/lib.rs:2927](../../../rust/export/crates/audio/src/lib.rs#L2927)

```rust
 2927      pub fn decode_audio_range_selected(
 2928          &self, path: &Path, start_ms: f64, end_ms: Option<f64>,
 2929          policy: AudioDecoderPolicy, audio_stream: Option<usize>, cancel: &dyn Fn() -> bool,
 2930      ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)> {
 2931          anyhow::ensure!(!cancel(), "audio decode cancelled");
 2932          let selected_stream = std::cell::Cell::new(audio_stream);
 2933          let aac_rejected = std::cell::Cell::new(false);
 2934          let report = |backend: &'static str, fallback_reason| AudioDecodeReport {
 2935              backend, fallback_reason,
 2936              audio_stream: Some(selected_stream.get().unwrap_or(0)),
 2937          };
 2938          let require_qualified_origin = !matches!(policy, AudioDecoderPolicy::SymphoniaOnly);
 2939          let symphonia = || {
 2940              let _stage = ner_decoder::audio_stage_trace::stage("symphonia_attempt");
 2941              self.decode_audio_range_symphonia(path, start_ms, end_ms, audio_stream, cancel, &selected_stream, require_qualified_origin, &aac_rejected)
 2942          };
 2943          let ffmpeg = || {
 2944              let _stage = ner_decoder::audio_stage_trace::stage("ffmpeg_range");
 2945              Self::decode_audio_range_ffmpeg_selected(path, start_ms, end_ms, selected_stream.get().unwrap_or(0), cancel)
 2946          };
 2947          match policy {
 2948              AudioDecoderPolicy::SymphoniaOnly => {
 2949                  let (audio, start) = symphonia()?;
 2950                  Ok((audio, start, report("symphonia", None)))
 2951              }
 2952              AudioDecoderPolicy::FfmpegOnly => {
```

## AAC fallback

[rust/export/crates/audio/src/lib.rs:2958](../../../rust/export/crates/audio/src/lib.rs#L2958)

```rust
 2958                  if let Some(stream) = key.as_ref().and_then(cached_aac_stream) {
 2959                      selected_stream.set(Some(stream));
 2960                      anyhow::ensure!(!cancel(), "audio decode cancelled");
 2961                      let reason = "AAC requires the priming-aware FFmpeg decoder".to_owned();
 2962                      let (audio, start) = ffmpeg()
 2963                          .with_context(|| format!("Failed to decode audio range {} (in-process decoder: {reason})", path.display()))?;
 2964                      return Ok((audio, start, report("ffmpeg", Some(reason))));
 2965                  }
 2966                  match symphonia() {
 2967                  Ok((audio, start)) => Ok((audio, start, report("symphonia", None))),
 2968                  Err(error) => {
 2969                      anyhow::ensure!(!cancel(), "audio decode cancelled");
```

## PCM conversion

[rust/export/crates/audio/src/lib.rs:1976](../../../rust/export/crates/audio/src/lib.rs#L1976)

```rust
 1976                              let channels = decoded.channels.max(1);
 1977  
 1978                              // 1. Resample to target rate first (rack math is sr-agnostic but timing is not).
 1979                              let samples = if decoded.sample_rate != self.target_sample_rate {
 1980                                  self.resample(&samples, decoded.sample_rate, channels)?
 1981                              } else {
 1982                                  samples
 1983                              };
 1984  
 1985                              // 2. Trim offset BEFORE rate manipulation (source-time domain).
 1986                              let trim_offset_secs = (clip.trim.from.max(0.0)) / 1000.0;
 1987                              let trim_samples = (trim_offset_secs * self.target_sample_rate as f64)
 1988                                  as usize
 1989                                  * channels as usize;
 1990                              let trimmed: Vec<f32> = if trim_samples < samples.len() {
```

## Seek ownership

[rust/engine/crates/octavius-playback/src/audio_session.rs:3995](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3995)

```rust
 3995      fn seek_ms_internal(&mut self, time_ms: f64, trace: Option<RealignmentTrace>, preserve_preparation: bool) {
 3996          let shared = Arc::clone(&self.shared);
 3997          let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
 3998          let total = self.shared.total_frames.load(Ordering::Relaxed);
 3999          let frame = (time_ms.max(0.0) / 1000.0 * SESSION_RATE as f64).round() as u64;
 4000          // PRA-08-FU1 Phase A: the seek destination becomes the prep
 4001          // priority, so a seek into an unprepared region prepares that
 4002          // region next instead of finishing the old queue order.
 4003          let target = frame.min(total);
 4004          let previous_serial = owner.serial;
 4005          let previous_anchor = owner.anchor;
 4006          let previous_cursor = shared.consumed_source_frames();
 4007          let changed = if preserve_preparation { owner.accept_clock_realign(target) } else { owner.accept(target) };
 4008          if changed && !preserve_preparation {
 4009              self.shared.pending_segments.lock().unwrap_or_else(|p| p.into_inner()).clear();
 4010          }
 4011          if ownership_diagnostics_enabled() {
 4012              let slots = self.prep.lock().unwrap_or_else(|p| p.into_inner());
 4013              let windows: Vec<_> = slots.iter().enumerate().filter_map(|(i, slot)| {
```

## Seek publication

[rust/engine/crates/octavius-playback/src/audio_session.rs:4058](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4058)

```rust
 4058              && !self.is_playing() && shared.consumed_source_frames() == target
 4059          {
 4060              return;
 4061          }
 4062          self.shared.buffer_hold.store(false, Ordering::Relaxed);
 4063          self.shared
 4064              .prep_priority_frame
 4065              .store(frame, Ordering::Relaxed);
 4066          self.publish_plan(false, Some(target));
 4067          owner.positioned = true;
 4068      }
 4069  
```

## Clock observation

[rust/engine/crates/octavius-playback/src/audio_session.rs:4101](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4101)

```rust
 4101      pub fn clock_playhead_ms(&self) -> Option<f64> {
 4102          if self.shared.device_status.load(Ordering::Acquire) != 1
 4103              || !self.shared.playing.load(Ordering::Acquire)
 4104              || !self.shared.device_clock_recent() {
 4105              return None;
 4106          }
 4107          for _ in 0..3 {
 4108              let before = self.shared.clock_sequence.load(Ordering::Acquire);
 4109              if before & 1 != 0 { continue; }
 4110              let now = self.shared.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
 4111              let device_rate = self.shared.device_sample_rate.load(Ordering::Relaxed);
 4112              let position = self.shared.device_clock.estimate(now, device_rate)
 4113                  .unwrap_or_else(|| self.shared.consumed_source_x256.load(Ordering::Relaxed));
 4114              std::sync::atomic::fence(Ordering::Acquire);
 4115              if before == self.shared.clock_sequence.load(Ordering::Acquire) {
 4116                  return Some(position as f64 / 256.0 / SESSION_RATE as f64 * 1000.0);
 4117              }
 4118          }
```

## Clock coordination

[apps/desktop/src-tauri/src/playback_clock.rs:523](../../../apps/desktop/src-tauri/src/playback_clock.rs#L523)

```rust
  523                      // at the live position once the destination is ready.
  524                      let expecting_audio = session.is_active() && video_ms < session.duration_ms();
  525                      let audio_held = expecting_audio && !session.audio_ready_at_ms(video_ms);
  526                      crate::state::transport::follow_audio_session_readiness(session, video_ms);
  527                      let rate = playback.transport.playback_rate;
  528                      let looping = playback.is_looping_within(upper);
  529                      let loop_span_ms = playback.effective_loop_span_ms(upper);
  530                      let clock_drift_ms = if audio_held {
  531                          None
  532                      } else {
  533                          session
  534                              .clock_playhead_ms()
  535                              .map(|audio_ms| audio_ms - video_ms)
  536                      };
  537                      // TEMP DIAGNOSTIC: edge-triggered first valid clock sample
  538                      // (session installed / clock recovered), with both sides.
  539                      if clock_drift_ms.is_some() && diag_last_sample.is_none() {
  540                          let drift = clock_drift_ms.unwrap_or(0.0);
  541                          tracing::debug!(
  542                              target: "native_preview",
  543                              video_ms,
  544                              audio_ms = video_ms + drift,
```

## Drift correction

[apps/desktop/src-tauri/src/playback_clock.rs:565](../../../apps/desktop/src-tauri/src/playback_clock.rs#L565)

```rust
  565                          match drift_action(
  566                              rate,
  567                              looping,
  568                              loop_span_ms,
  569                              clock_drift_ms,
  570                              session.is_active(),
  571                              session.is_playing(),
  572                              rate_matched,
  573                          ) {
  574                              DriftAction::Trim => {
  575                                  // Small, trusted drift at 1x (incl. inside a
  576                                  // loop, where the wrapped video position is
  577                                  // the reference): the device clock is a
  578                                  // usable master for this tick, so publish
  579                                  // the measured value (microseconds) with it
  580                                  // and trim the video anchor toward audio.
  581                                  let drift_ms = clock_drift_ms.expect("Trim requires a sample");
  582                                  audio_master_now = true;
  583                                  playback.trim_audio_drift(drift_ms);
  584                              }
  585                              DriftAction::Reseek => {
  586                                  if last_audio_reseek.elapsed()
  587                                      >= std::time::Duration::from_millis(500)
```

## Ring underrun

[rust/engine/crates/octavius-playback/src/audio_session.rs:6138](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6138)

```rust
 6138          .div_ceil(rate_x256 as u128 * SESSION_RATE as u128)) as usize;
 6139      let missing = (frames - f).min(remaining_after_out);
 6140      if missing > 0 {
 6141          let underrun_f = missing as u64;
 6142          // The consumer owns this record. No allocation, logging or locks.
 6143          diagnostic.sequence.fetch_add(1, Ordering::AcqRel);
 6144          diagnostic.producer_gap_ns.store(callback_ns.saturating_sub(diagnostic.last_producer_write_ns.load(Ordering::Acquire)), Ordering::Relaxed);
 6145          diagnostic.worker_block_ns.store(diagnostic.last_worker_block_ns.load(Ordering::Relaxed), Ordering::Relaxed);
 6146          diagnostic.previous_callback_duration_ns.store(diagnostic.last_callback_duration_ns.load(Ordering::Relaxed), Ordering::Relaxed);
 6147          diagnostic.requested_frames.store(frames as u64, Ordering::Relaxed);
 6148          diagnostic.generation.store(gen, Ordering::Relaxed);
 6149          diagnostic.occupancy_before.store(occupancy_before, Ordering::Relaxed);
 6150          diagnostic.generated.store(shared.generated_frames.load(Ordering::Relaxed), Ordering::Relaxed);
 6151          diagnostic.consumed.store(shared.consumed_output_frames.load(Ordering::Relaxed), Ordering::Relaxed);
 6152          diagnostic.callback_ns.store(callback_ns, Ordering::Relaxed);
 6153          diagnostic.interval_ns.store(if previous_ns == 0 { 0 } else { callback_ns.saturating_sub(previous_ns) }, Ordering::Relaxed);
 6154          diagnostic.missing.store(underrun_f, Ordering::Relaxed);
 6155          diagnostic.sequence.fetch_add(1, Ordering::Release);
```

## Clock recording

[rust/engine/crates/octavius-playback/src/audio_session.rs:6178](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6178)

```rust
 6178          .store(consumed_new, Ordering::Relaxed);
 6179      if is_device {
 6180          if missing == 0 && f > 0 {
 6181              if let Some(delay) = device_delay_frames {
 6182                  shared.device_clock.record(consumed_x256, consumed_new, f as u64, callback_ns, delay);
 6183              } else {
 6184                  shared.device_clock.reset();
 6185              }
 6186          } else {
 6187              shared.device_clock.reset();
 6188          }
 6189          let last_pcm = if missing == 0 && f > 0 {
```

## Device output

[rust/engine/crates/octavius-playback/src/audio_session.rs:6325](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6325)

```rust
 6325      pub fn build_output_stream(shared: &Arc<SharedIo>) -> anyhow::Result<cpal::Stream> {
 6326          let host = cpal::default_host();
 6327          let preferred = super::output_devices::preferred_name();
 6328          let mut selected = None;
 6329          if let Some(ref wanted) = preferred {
 6330              if let Ok(devices) = host.output_devices() {
 6331                  selected = devices.into_iter().find(|device| {
 6332                      device.name().map(|name| name == *wanted).unwrap_or(false)
 6333                  });
 6334              }
 6335          }
 6336          let device = selected
 6337              .or_else(|| host.default_output_device())
 6338              .ok_or_else(|| {
 6339                  anyhow!(
 6340                      "no audio output device (requested {})",
```

## Device callback

[rust/engine/crates/octavius-playback/src/audio_session.rs:6464](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6464)

```rust
 6464      pub(super) fn write_samples<T: cpal::Sample + FromSample<f32>>(
 6465          shared: &Arc<SharedIo>,
 6466          device_channels: u16,
 6467          data: &mut [T],
 6468          device_delay_frames: Option<u64>,
 6469          resampler: Option<&mut crate::device_resampler::DeviceResampler>,
 6470      ) {
 6471          let dv_ch = device_channels.max(1) as usize;
 6472          let frames = data.len() / dv_ch;
 6473          if !shared.playing.load(Ordering::Acquire) {
 6474              let zero = T::from_sample(0.0f32);
 6475              for s in data.iter_mut() {
 6476                  *s = zero;
 6477              }
 6478              if shared.trace.is_some() {
 6479                  let pos = shared.consumed_source_x256.load(Ordering::Relaxed);
 6480                  let gen = shared.generation.load(Ordering::Acquire);
```

## Device restart

[rust/engine/crates/octavius-playback/src/audio_session.rs:4819](../../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4819)

```rust
 4819      pub fn restart_audio_output(&self) -> Result<()> {
 4820          {
 4821              let mut guard = self
 4822                  .cmd_tx
 4823                  .lock()
 4824                  .map_err(|_| anyhow!("session cmd_tx lock poisoned"))?;
 4825              // Dropping the sender wakes the owner thread out of `recv`, which
 4826              // drops the cpal stream on the thread that created it.
 4827              *guard = None;
 4828          }
 4829          self.shared.device_status.store(0, Ordering::Release);
 4830          #[cfg(feature = "audio-device")]
 4831          {
 4832              let ready = self.spawn_audio_thread_with_ready()?;
 4833              match ready.recv_timeout(std::time::Duration::from_secs(3)) {
 4834                  Ok(Ok(())) => Ok(()),
 4835                  Ok(Err(reason)) => Err(anyhow!(reason)),
 4836                  Err(_) => Err(anyhow!("output device did not become ready")),
 4837              }
 4838          }
 4839          #[cfg(not(feature = "audio-device"))]
 4840          Ok(())
 4841      }
 4842  
```

## Device rollback

[apps/desktop/src-tauri/src/commands/audio_output.rs:92](../../../apps/desktop/src-tauri/src/commands/audio_output.rs#L92)

```rust
   92      }
   93      let previous = output_devices::preferred_name();
   94      let persisted = wanted.clone();
   95      output_devices::set_preferred_name(wanted);
   96      if let Some(session) = state.audio_session.lock().as_mut() {
   97          if let Err(error) = session.restart_audio_output() {
   98              // Leave the user's previous working selection in force if the
   99              // new stream cannot be created.
  100              output_devices::set_preferred_name(previous);
  101              let _ = session.restart_audio_output();
  102              return Err(format!("switch audio output: {error:#}"));
  103          }
  104      }
  105      persist_preference(&app, persisted.as_deref());
  106      let selected = output_devices::preferred_name();
  107      Ok(available
```

## Video provider

[apps/desktop/src-tauri/src/media_providers/slots.rs:133](../../../apps/desktop/src-tauri/src/media_providers/slots.rs#L133)

```rust
  133  fn open_gstreamer_video(path: &Path, timeout: Duration) -> Result<Provider, String> {
  134      ner_decoder::GStreamerVideoProvider::open_blocking_with_timeout(path, timeout)
  135          .map(|provider| Arc::new(provider) as Provider)
  136          .map_err(|error| format!("{error:#}"))
  137  }
  138  
  139  /// Production entry point. FFmpeg is not a video fallback: the injected probe
  140  /// exists only so a test can prove it is never called.
  141  pub(crate) fn open_provider_with_timeout(
  142      path: &Path,
  143      timeout: Duration,
  144      clip_id: &str,
  145      decode_config: ner_decoder::PreviewDecodeConfig,
```

## Plugin discovery

[apps/desktop/src-tauri/src/gstreamer_runtime.rs:139](../../../apps/desktop/src-tauri/src/gstreamer_runtime.rs#L139)

```rust
  139      pub fn apply_env(&self) {
  140          let mut path = vec![self.bin.clone()];
  141          if let Some(current) = std::env::var_os("PATH") {
  142              path.push(PathBuf::from(current));
  143          }
  144          if let Ok(joined) = std::env::join_paths(path) {
  145              std::env::set_var("PATH", joined);
  146          }
  147          std::env::set_var("GST_PLUGIN_PATH", &self.plugins);
  148          std::env::set_var("GST_PLUGIN_SCANNER_1_0", &self.scanner);
  149      }
  150  
  151      pub fn path_env(&self, current: Option<&std::ffi::OsStr>) -> Option<OsString> {
  152          let mut parts: Vec<OsString> = vec![self.bin.as_os_str().to_os_string()];
  153          if let Some(current) = current {
```

## GStreamer prerequisites

[rust/export/crates/decoder/src/gstreamer_provider.rs:126](../../../rust/export/crates/decoder/src/gstreamer_provider.rs#L126)

```rust
  126  pub fn gstreamer_plugins_ready() -> Result<()> {
  127      gstreamer_init()?;
  128      for element in [
  129          "filesrc",
  130          "decodebin",
  131          "queue",
  132          "videoconvert",
  133          "videoscale",
  134          "capsfilter",
  135          "appsink",
  136      ] {
  137          if gstreamer::ElementFactory::find(element).is_none() {
  138              return Err(anyhow!(
  139                  "required GStreamer element '{element}' is not registered; \
  140                   check GST_PLUGIN_PATH and the staged plugin directory"
  141              ));
  142          }
  143      }
  144      Ok(())
  145  }
```
