use ner_decoder::{FrameProvider, ImageProvider, PixelFormat};
use std::path::Path;

fn main() {
    for arg in std::env::args().skip(1) {
        let provider = ImageProvider::open(Path::new(&arg)).unwrap();
        let legacy = provider.get_frame(0.0).unwrap();
        let canonical = provider.get_canonical_frame(0.0).unwrap();
        let pixels: Vec<_> = legacy.data.chunks_exact(4).take(4)
            .map(|p| [p[0],p[1],p[2],p[3]]).collect();
        println!("file={} source_bits={:?} canonical={:?} first_rgba8={:?}",
            arg, provider.canonical_source_bits(), canonical.descriptor.format, pixels);
        assert_eq!(provider.canonical_source_bits(), None);
        assert_eq!(canonical.descriptor.format, PixelFormat::Rgba8);
        assert_eq!(pixels[0], [0,128,255,64]);
        assert_eq!(pixels[1], [255,0,128,128]);
    }
}
