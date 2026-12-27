use ner_decoder::{FrameProvider, ImageProvider, StreamingVideoProvider, PixelFormat};
use std::{path::Path, collections::HashSet};
fn main() {
    for arg in std::env::args().skip(1) {
        let p=Path::new(&arg);
        let provider: Box<dyn FrameProvider> = if p.extension().unwrap()=="png" { Box::new(ImageProvider::open(p).unwrap()) } else { Box::new(StreamingVideoProvider::open_blocking(p).unwrap()) };
        let f=provider.get_canonical_frame(0.0).unwrap();
        let alpha: Vec<u16> = match f.descriptor.format {
            PixelFormat::Rgba8 => f.data.chunks_exact(4).map(|p| u16::from(p[3])*257).collect(),
            PixelFormat::Rgba16 => f.data.chunks_exact(8).map(|p| u16::from_le_bytes([p[6],p[7]])).collect(),
            _ => panic!("unexpected format"),
        };
        let levels: HashSet<_> = alpha.iter().copied().collect();
        println!("{arg} declared={:?} format={:?} alpha_levels={} min={} max={} first={} middle={} last={}",provider.canonical_source_bits(),f.descriptor.format,levels.len(),alpha.iter().min().unwrap(),alpha.iter().max().unwrap(),alpha[0],alpha[alpha.len()/2+512],alpha[1023]);
        assert_eq!(*alpha.iter().min().unwrap(),0);
        assert!(*alpha.iter().max().unwrap() >= 65000);
    }
}
