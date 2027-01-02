//! Stereo downmix for decoded source audio.
//!
//! The decoder exposes only a channel *count*, so the layout is assumed to
//! follow the canonical WAV/ITU order for the counts where that order is
//! standard: FL, FR, FC, LFE, BL, BR, SL, SR. Fold gains follow ITU-R BS.775
//! (centre and surrounds at -3 dB); LFE is excluded from the stereo fold, as
//! is conventional.
//!
//! For counts without a standard assumption the first two channels stay
//! direct and every remaining channel is folded into both sides at -6 dB.
//! That fallback never discards a channel and never inflates the frame count
//! (the old pair-walk treated a 6-channel stream as three stereo frames).

const FOLD: f32 = std::f32::consts::FRAC_1_SQRT_2; // -3 dB
const EXTRA: f32 = 0.5; // -6 dB, unknown-layout fallback

/// Deinterleave interleaved PCM into planar (L, R), preserving the frame
/// count: `frames = ceil(data.len() / channels)`, exactly as the decoder
/// layout implies. Mono is replicated; >2 channels are downmixed.
pub(crate) fn to_stereo(data: &[f32], channels: u16) -> anyhow::Result<(Vec<f32>, Vec<f32>)> {
    let channels = channels.max(1) as usize;
    let frames = data.len().div_ceil(channels);
    let mut l = Vec::new();
    let mut r = Vec::new();
    // A failed allocation must reach the preparation worker as an error.
    // Infallible Vec growth aborts the entire desktop process under pressure.
    super::reserve_pcm(&mut l, frames, 1)?;
    super::reserve_pcm(&mut r, frames, 1)?;
    for frame in data.chunks(channels) {
        let ch = |i: usize| frame.get(i).copied().unwrap_or(0.0);
        match channels {
            1 => {
                l.push(ch(0));
                r.push(ch(0));
            }
            2 => {
                l.push(ch(0));
                r.push(ch(1));
            }
            // Quad: FL FR BL BR.
            4 => {
                l.push(ch(0) + FOLD * ch(2));
                r.push(ch(1) + FOLD * ch(3));
            }
            // FL FR FC BL BR.
            5 => {
                l.push(ch(0) + FOLD * ch(2) + FOLD * ch(3));
                r.push(ch(1) + FOLD * ch(2) + FOLD * ch(4));
            }
            // 5.1: FL FR FC LFE BL BR.
            6 => {
                l.push(ch(0) + FOLD * ch(2) + FOLD * ch(4));
                r.push(ch(1) + FOLD * ch(2) + FOLD * ch(5));
            }
            // 7.1: FL FR FC LFE BL BR SL SR.
            8 => {
                l.push(ch(0) + FOLD * ch(2) + FOLD * ch(4) + FOLD * ch(6));
                r.push(ch(1) + FOLD * ch(2) + FOLD * ch(5) + FOLD * ch(7));
            }
            // FL FR FC: the centre has no side.
            3 => {
                l.push(ch(0) + FOLD * ch(2));
                r.push(ch(1) + FOLD * ch(2));
            }
            // Unknown layout: keep FL/FR direct, fold the rest into both so
            // no channel is silently dropped.
            _ => {
                let (mut ml, mut mr) = (ch(0), ch(1));
                for i in 2..channels {
                    ml += EXTRA * ch(i);
                    mr += EXTRA * ch(i);
                }
                l.push(ml);
                r.push(mr);
            }
        }
    }
    Ok((l, r))
}

#[cfg(test)]
mod tests {
    fn to_stereo(data: &[f32], channels: u16) -> (Vec<f32>, Vec<f32>) {
        super::to_stereo(data, channels).unwrap()
    }

    #[test]
    fn mono_is_replicated() {
        let (l, r) = to_stereo(&[0.25, -0.5], 1);
        assert_eq!(l, vec![0.25, -0.5]);
        assert_eq!(r, l);
    }

    #[test]
    fn stereo_is_split() {
        let (l, r) = to_stereo(&[1.0, 2.0, 3.0, 4.0], 2);
        assert_eq!(l, vec![1.0, 3.0]);
        assert_eq!(r, vec![2.0, 4.0]);
    }

    #[test]
    fn five_one_preserves_frame_count_and_folds_itu() {
        // Two constant 5.1 frames: FL FR FC LFE BL BR.
        let frame = [1.0, 2.0, 3.0, 100.0, 5.0, 6.0];
        let data: Vec<f32> = frame.iter().chain(frame.iter()).copied().collect();
        let (l, r) = to_stereo(&data, 6);
        assert_eq!(l.len(), 2, "frame count must equal input frames, not len/2");
        assert_eq!(r.len(), 2);
        let f = std::f32::consts::FRAC_1_SQRT_2;
        let expect_l = 1.0 + f * 3.0 + f * 5.0;
        let expect_r = 2.0 + f * 3.0 + f * 6.0;
        for (got, want) in l.iter().zip([expect_l, expect_l]) {
            assert!((got - want).abs() < 1e-6);
        }
        for (got, want) in r.iter().zip([expect_r, expect_r]) {
            assert!((got - want).abs() < 1e-6);
        }
        // LFE (100.0) must not leak into either side.
        assert!(l.iter().chain(r.iter()).all(|s| *s < 10.0));
    }

    #[test]
    fn quad_routes_rears_to_matching_side() {
        let (l, r) = to_stereo(&[1.0, 2.0, 3.0, 4.0], 4);
        let f = std::f32::consts::FRAC_1_SQRT_2;
        assert!((l[0] - (1.0 + f * 3.0)).abs() < 1e-6);
        assert!((r[0] - (2.0 + f * 4.0)).abs() < 1e-6);
    }

    #[test]
    fn unknown_count_keeps_every_channel_and_frame_count() {
        // 7 channels, one frame: FL FR plus five extras.
        let data = [1.0, 2.0, 10.0, 10.0, 10.0, 10.0, 10.0];
        let (l, r) = to_stereo(&data, 7);
        assert_eq!(l.len(), 1);
        let extras: f32 = data[2..].iter().sum::<f32>() * 0.5;
        assert!((l[0] - (1.0 + extras)).abs() < 1e-6);
        assert!((r[0] - (2.0 + extras)).abs() < 1e-6);
    }

    #[test]
    fn empty_input_is_empty_output() {
        let (l, r) = to_stereo(&[], 6);
        assert!(l.is_empty() && r.is_empty());
    }
}
