use ner_color::{ColorInfo, frame::{AlphaMode, CanonicalFrame, FrameDescriptor, PixelFormat}};
use std::collections::HashSet;
fn main() {
    let n = 1024u32;
    let d = FrameDescriptor::tight(n, 1, PixelFormat::Rgba32Float, AlphaMode::Straight, ColorInfo::LINEAR_REC709_FULL).unwrap();
    let mut bytes = Vec::new();
    for i in 0..n {
        let v = 0.25f32 + i as f32 / 4096.0;
        for c in [v, v, v, 1.0] { bytes.extend_from_slice(&c.to_le_bytes()); }
    }
    let src = CanonicalFrame::new(d, bytes).unwrap();
    let half = src.to_working().unwrap();
    let eight = half.to_rgba8_srgb_straight().unwrap();
    let half_levels: HashSet<u16> = half.data.chunks_exact(8).map(|p| u16::from_le_bytes([p[0],p[1]])).collect();
    let eight_levels: HashSet<u8> = eight.data.chunks_exact(4).map(|p| p[0]).collect();
    println!("linear ramp input={n} float32_levels, working={:?} levels={}, delivery={:?} levels={}", half.descriptor.format, half_levels.len(), eight.descriptor.format, eight_levels.len());
    assert_eq!(half.descriptor.format, PixelFormat::Rgba16Float);
    assert!(half_levels.len() > eight_levels.len());
    let d = FrameDescriptor::tight(3, 1, PixelFormat::Rgba32Float, AlphaMode::Straight, ColorInfo::LINEAR_REC709_FULL).unwrap();
    let mut bytes = Vec::new();
    for v in [-0.25f32, 0.5, 2.0] { for c in [v,v,v,1.0] { bytes.extend_from_slice(&c.to_le_bytes()); } }
    let src = CanonicalFrame::new(d, bytes).unwrap();
    let half = src.to_working().unwrap();
    let eight = half.to_rgba8_srgb_straight().unwrap();
    let half_red: Vec<u16> = half.data.chunks_exact(8).map(|p| u16::from_le_bytes([p[0],p[1]])).collect();
    let eight_red: Vec<u8> = eight.data.chunks_exact(4).map(|p| p[0]).collect();
    println!("linear [-0.25, 0.5, 2.0] half_red_bits={half_red:x?} sRGB8_red={eight_red:?}");
    assert_eq!(half_red, vec![0xb400,0x3800,0x4000]);
    assert_eq!(eight_red[0], 0); assert_eq!(eight_red[2], 255);
}
