//! Octavius Audio Lab core library.
//!
//! Owns the processing chain over the adopted `soundcraft-dsp` and
//! `craft-audio` crates (sources copied into this repository — see
//! `docs/ADOPTION_AUDIT_REPORT.md`). Audio samples stay inside Rust;
//! callers across a UI boundary send commands/parameters and receive
//! measurements/results. Plugins are prepared once and processed in
//! blocks with state retained between blocks.

pub mod cleanup;
pub mod process;
pub mod work_budget;
pub mod timeline_spectrogram;

pub use craft_audio::AudioBuffer;
use soundcraft_dsp::meter::LoudnessMeter;
use soundcraft_dsp::Plugin;

/// One stage of the chain: a soundcraft-dsp plugin id plus its parameters.
pub struct PluginSpec<'a> {
    pub id: &'static str,
    pub params: &'a [(&'static str, f32)],
}

/// Builds a prepared offline chain. Fails if a plugin is unknown, is not
/// usable offline (`audiosuite`), or rejects a parameter id.
pub fn build_chain(
    specs: &[PluginSpec<'_>],
    sample_rate: u32,
    channels: usize,
    max_block: usize,
) -> Result<Vec<Box<dyn Plugin>>, String> {
    let mut chain = Vec::with_capacity(specs.len());
    for spec in specs {
        let info = soundcraft_dsp::plugin_info(spec.id)
            .ok_or_else(|| format!("unknown plugin `{}`", spec.id))?;
        if !info.audiosuite {
            return Err(format!("plugin `{}` is not usable offline", spec.id));
        }
        let mut p = soundcraft_dsp::create(spec.id)
            .ok_or_else(|| format!("cannot create plugin `{}`", spec.id))?;
        p.set_offline(true);
        for &(pid, v) in spec.params {
            if !p.set_param(pid, v) {
                return Err(format!("plugin `{}` rejects parameter `{pid}`", spec.id));
            }
        }
        p.prepare(sample_rate as f32, max_block, channels);
        chain.push(p);
    }
    Ok(chain)
}

/// Processes `src` through the chain in blocks, retaining plugin state
/// between blocks. Input length and sample rate are preserved.
pub fn process_chunked(chain: &mut [Box<dyn Plugin>], src: &AudioBuffer, block: usize) -> AudioBuffer {
    let channels = src.channels.len();
    let frames = src.channels.first().map(|c| c.len()).unwrap_or(0);
    let mut out = vec![vec![0f32; frames]; channels];
    for start in (0..frames).step_by(block.max(1)) {
        let end = (start + block).min(frames);
        let n = end - start;
        let mut buf: Vec<Vec<f32>> = src.channels.iter().map(|c| c[start..end].to_vec()).collect();
        for p in chain.iter_mut() {
            p.process(&mut buf, n);
        }
        for c in 0..channels {
            out[c][start..end].copy_from_slice(&buf[c]);
        }
    }
    AudioBuffer { sample_rate: src.sample_rate, channels: out }
}

/// True peak (dBTP, 4x oversampled per BS.1770) of a whole buffer.
/// Distinct from sample peak: inter-sample peaks are included.
pub fn measure_true_peak_db(buf: &AudioBuffer) -> f32 {
    let mut m = LoudnessMeter::new(buf.sample_rate as f32, buf.channels.len());
    m.process(&buf.channels, buf.channels.first().map(|c| c.len()).unwrap_or(0));
    m.true_peak_db()
}

/// Integrated loudness + true peak in ONE meter pass (hot path: the loudness
/// loop previously paid a full meter pass per quantity per iteration).
pub fn measure_loudness_and_true_peak(buf: &AudioBuffer) -> (f32, f32) {
    let mut m = LoudnessMeter::new(buf.sample_rate as f32, buf.channels.len());
    m.process(&buf.channels, buf.channels.first().map(|c| c.len()).unwrap_or(0));
    (m.integrated_lufs(), m.true_peak_db())
}

/// BS.1770 integrated loudness (LUFS) of a whole buffer.
pub fn measure_loudness(buf: &AudioBuffer) -> f32 {
    let mut m = LoudnessMeter::new(buf.sample_rate as f32, buf.channels.len());
    m.process(&buf.channels, buf.channels.first().map(|c| c.len()).unwrap_or(0));
    m.integrated_lufs()
}

/// Independent spectrogram analysis: STFT (2048 Hann) of the mono mix,
/// log-resampled to `rows` frequency bands × `cols` time columns.
/// Returns flat dB values in [-72, 0], layout data[col*rows + row],
/// row 0 = lowest frequency. Computed purely from the audio samples —
/// deliberately independent of any processor's internal gains.
pub fn spectrogram_db(buf: &AudioBuffer, cols: usize, rows: usize) -> Vec<f32> {
    use rustfft::num_complex::Complex;
    use rustfft::FftPlanner;
    if buf.channels.is_empty() || cols == 0 || rows == 0 { return Vec::new(); }
    let frames = buf.channels[0].len();
    let win_n = 2048usize;
    let mono: Vec<f32> = buf.channels.iter().fold(vec![0f32; frames], |mut a, c| {
        for (x, y) in a.iter_mut().zip(c) { *x += y / buf.channels.len() as f32; }
        a
    });
    let win: Vec<f32> = (0..win_n).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (win_n - 1) as f32).cos()).collect();
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(win_n);
    let mut fft_in = vec![Complex::new(0f32, 0f32); win_n];
    let bins = win_n / 2 + 1;
    let scale = 2.0 / (win_n as f32 * 0.5);
    let hop = (frames / cols).max(256);
    let mut out = vec![-72f32; cols * rows];
    for col in 0..cols {
        let start = col * hop;
        if start >= frames { break; }
        for i in 0..win_n {
            let v = mono.get(start + i).copied().unwrap_or(0.0);
            fft_in[i] = Complex::new(v * win[i], 0.0);
        }
        fft.process(&mut fft_in);
        for row in 0..rows {
            let f = if rows == 1 { 0.0 } else { (row as f32 / (rows - 1) as f32).powf(2.2) };
            let idx = ((f * (bins - 1) as f32) as usize).min(bins - 1);
            let db = soundcraft_dsp::gain_to_db(fft_in[idx].norm() * scale).clamp(-72.0, 0.0);
            out[col * rows + row] = db;
        }
    }
    out
}

/// Applies a gain change in dB in place.
pub fn apply_gain_db(buf: &mut AudioBuffer, db: f32) {
    let g = 10f32.powf(db / 20.0);
    for s in buf.channels.iter_mut().flatten() {
        *s *= g;
    }
}

/// Largest absolute sample value across channels (linear, 1.0 = 0 dBFS).
pub fn peak_linear(buf: &AudioBuffer) -> f32 {
    buf.channels.iter().flatten().fold(0f32, |a, s| a.max(s.abs()))
}
