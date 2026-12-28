//! WASAPI loopback envelope and device capture/callback QPC timestamps.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::Sample;
use std::{io::Write, sync::mpsc, time::{Duration, Instant}};

fn capture<T: cpal::SizedSample + Copy>(
    device: &cpal::Device, config: &cpal::StreamConfig, tx: mpsc::SyncSender<(u128,u128,usize,f64)>
) -> Result<cpal::Stream, cpal::BuildStreamError> where f64: cpal::FromSample<T> {
    let channels = config.channels as usize;
    device.build_input_stream(config, move |data: &[T], info| {
        let ts = info.timestamp();
        let zero = cpal::StreamInstant::new(0, 0);
        let capture = ts.capture.duration_since(&zero).unwrap_or_default().as_micros();
        let callback = ts.callback.duration_since(&zero).unwrap_or_default().as_micros();
        let rms = (data.iter().map(|s| { let v = f64::from_sample(*s); v*v }).sum::<f64>()
            / data.len().max(1) as f64).sqrt();
        let _ = tx.try_send((capture, callback, data.len()/channels, rms));
    }, |e| eprintln!("loopback error: {e}"), None)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let seconds: u64 = args[2].parse()?;
    let device = cpal::default_host().default_output_device().ok_or("no output")?;
    let supported = device.default_output_config()?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let (tx, rx) = mpsc::sync_channel(2048);
    let stream = match format {
        cpal::SampleFormat::F32 => capture::<f32>(&device, &config, tx)?,
        cpal::SampleFormat::I16 => capture::<i16>(&device, &config, tx)?,
        cpal::SampleFormat::U16 => capture::<u16>(&device, &config, tx)?,
        _ => return Err("unsupported format".into()),
    };
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[1])?);
    writeln!(out, "capture_qpc_us,callback_qpc_us,frames,rms")?;
    stream.play()?;
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until {
        if let Ok((a,b,n,rms)) = rx.recv_timeout(Duration::from_millis(50)) {
            writeln!(out, "{a},{b},{n},{rms:.8}")?;
        }
    }
    drop(stream);
    out.flush()?;
    Ok(())
}
