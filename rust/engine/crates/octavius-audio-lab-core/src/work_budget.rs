//! Planning estimate for the whole-buffer Audio Lab chain.
//!
//! This is a reservation estimate, not a measurement of allocator or OS usage.
//! It includes decoded/interleaved and planar PCM, original and after-NR
//! copies, cleaned/audition output, WAV encoding/decoding, spectral profile
//! magnitudes, overlap-add scratch and possible 48 kHz resampling scratch.

const MIB: u64 = 1024 * 1024;
const MAX_ESTIMATE: u64 = 16 * 1024 * MIB;

/// The decoder and processor accept at most 30 minutes. A conservative
/// multiplier includes temporary buffers and their overlapping lifetimes.
pub fn estimated_working_set(rate: u32, channels: u16, duration_ms: f64) -> Result<u64, String> {
    if rate == 0 || channels == 0 || !duration_ms.is_finite() || duration_ms <= 0.0 {
        return Err("invalid Audio Lab geometry or duration".into());
    }
    let seconds = (duration_ms / 1000.0).min(1800.001);
    let frames = (seconds * f64::from(rate.max(48_000))).ceil() as u64;
    let bytes = frames
        .checked_mul(u64::from(channels))
        .and_then(|n| n.checked_mul(4))
        .and_then(|n| n.checked_mul(12))
        .and_then(|n| n.checked_add(16 * MIB))
        .ok_or_else(|| "Audio Lab working-set estimate overflow".to_string())?;
    if bytes > MAX_ESTIMATE {
        return Err("Audio Lab working-set estimate exceeds 16 GiB; select a shorter range".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_scales_with_duration_channels_and_rate() {
        let mono = estimated_working_set(48_000, 1, 60_000.0).unwrap();
        let stereo = estimated_working_set(48_000, 2, 60_000.0).unwrap();
        assert_eq!(stereo - 16 * MIB, 2 * (mono - 16 * MIB));
        assert!(estimated_working_set(96_000, 2, 60_000.0).unwrap() > stereo);
        assert!(estimated_working_set(48_000, 2, 1_800_000.0).unwrap() > 2 * 1024 * MIB);
        assert!(estimated_working_set(0, 2, 1.0).is_err());
        assert!(estimated_working_set(48_000, 2, f64::NAN).is_err());
        assert!(estimated_working_set(192_000, 16, 1_800_000.0).is_err());
    }
}
