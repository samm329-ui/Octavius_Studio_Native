use ner_color::{ColorInfo, frame::{AlphaMode, CanonicalFrame, FrameDescriptor, PixelFormat}};
use std::collections::HashSet;

// Decode IEEE 754 binary16 without adding a dependency to this audit probe.
fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = ((bits >> 10) & 31) as i32;
    let fraction = (bits & 1023) as f32;
    match exponent {
        0 => sign * fraction * 2.0_f32.powi(-24),
        31 => if fraction == 0.0 { sign * f32::INFINITY } else { f32::NAN },
        _ => sign * (1.0 + fraction / 1024.0) * 2.0_f32.powi(exponent - 15),
    }
}

fn main() {
    let n = 65_536u32;
    let desc = FrameDescriptor::tight(n, 1, PixelFormat::Rgba16,
        AlphaMode::Straight, ColorInfo::LINEAR_REC709_FULL).unwrap();
    let mut bytes = Vec::with_capacity(n as usize * 8);
    for i in 0..n {
        for channel in [i as u16, i as u16, i as u16, u16::MAX] {
            bytes.extend_from_slice(&channel.to_le_bytes());
        }
    }
    let canonical = CanonicalFrame::new(desc, bytes).unwrap();
    let working = canonical.to_working().unwrap();
    assert_eq!(working.descriptor.format, PixelFormat::Rgba16Float);
    let mut levels = HashSet::new();
    let mut max_error = 0.0f32;
    let mut exact_recovered = 0usize;
    for (i, px) in working.data.chunks_exact(8).enumerate() {
        let bits = u16::from_le_bytes([px[0], px[1]]);
        levels.insert(bits);
        let decoded = half_to_f32(bits);
        let original = i as f32 / 65535.0;
        max_error = max_error.max((decoded - original).abs());
        if (decoded * 65535.0).round() as usize == i { exact_recovered += 1; }
    }
    println!("linear RGBA16 input_levels={n} working={:?} unique_half_levels={} max_abs_error={max_error:.9} exact_u16_roundtrip={exact_recovered}",
        working.descriptor.format, levels.len());
    assert!(levels.len() < n as usize);
    assert!(exact_recovered < n as usize);
}
