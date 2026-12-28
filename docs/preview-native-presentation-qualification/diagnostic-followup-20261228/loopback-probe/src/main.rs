//! Capture only output level envelopes, never audio samples or speech.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::Sample;
use std::{io::Write, sync::mpsc, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

fn capture<T: cpal::SizedSample + Copy>(
    device: &cpal::Device, config: &cpal::StreamConfig,
    tx: mpsc::SyncSender<(u64, usize, f64)>, start: Instant,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where f64: cpal::FromSample<T> {
    let channels = config.channels as usize;
    device.build_input_stream(config, move |data: &[T], _| {
        let energy = data.iter().map(|s| {
            let v = f64::from_sample(*s);
            v*v
        }).sum::<f64>();
        let rms = (energy / data.len().max(1) as f64).sqrt();
        let _ = tx.try_send((start.elapsed().as_micros() as u64, data.len()/channels, rms));
    }, |e| eprintln!("loopback stream error: {e}"), None)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let output = args.get(1).ok_or("usage: loopback-probe OUTPUT.csv SECONDS")?;
    let seconds: u64 = args.get(2).ok_or("missing seconds")?.parse()?;
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no default output device")?;
    let supported = device.default_output_config()?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let wall = SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros();
    let start = Instant::now();
    let (tx, rx) = mpsc::sync_channel(1024);
    let stream = match format {
        cpal::SampleFormat::F32 => capture::<f32>(&device, &config, tx, start)?,
        cpal::SampleFormat::I16 => capture::<i16>(&device, &config, tx, start)?,
        cpal::SampleFormat::U16 => capture::<u16>(&device, &config, tx, start)?,
        _ => return Err(format!("unsupported output format {format:?}").into()),
    };
    let mut file = std::io::BufWriter::new(std::fs::File::create(output)?);
    writeln!(file, "# wall_anchor_us={wall},sample_rate={},channels={}", config.sample_rate.0, config.channels)?;
    writeln!(file, "callback_elapsed_us,frames,rms")?;
    stream.play()?;
    eprintln!("Loopback envelope capture started for {seconds}s");
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        if let Ok((time, frames, rms)) = rx.recv_timeout(Duration::from_millis(50)) {
            writeln!(file, "{time},{frames},{rms:.8}")?;
        }
    }
    drop(stream);
    file.flush()?;
    Ok(())
}
