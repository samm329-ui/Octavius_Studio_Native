use ner_decoder::{FrameProvider, ImageProvider, StreamingVideoProvider, PixelFormat, SourceDecodeInfo};
use std::path::Path;
fn main() {
    for fmt in ["rgba", "yuv444p10le", "gbrp16le", "rgb48le", "rgba64le", "gbrpf32le", "p010le"] {
        println!("format={fmt} classified_bits={}", SourceDecodeInfo::bit_depth_from_pixel_format(fmt));
    }
    for arg in std::env::args().skip(1) {
        let p = Path::new(&arg);
        let provider: Box<dyn FrameProvider> = if ["png", "exr", "tiff", "tif", "dpx", "hdr"].iter().any(|e| p.extension().unwrap() == *e) {
            Box::new(ImageProvider::open(p).unwrap())
        } else { Box::new(StreamingVideoProvider::open_blocking(p).unwrap()) };
        println!("{} source_bits={:?} dimensions={:?}", arg, provider.canonical_source_bits(), provider.dimensions());
        let legacy = provider.get_frame(0.0).unwrap();
        let mut legacy_values = std::collections::HashSet::new();
        for px in legacy.data.chunks_exact(4) { legacy_values.insert(px[0]); }
        println!("legacy bytes={} distinct_red={}", legacy.data.len(), legacy_values.len());
        assert!(legacy_values.len() <= 256);
        match provider.get_canonical_frame(0.0) {
            Ok(c) => {
                let mut values = std::collections::HashSet::new();
                match c.descriptor.format {
                    PixelFormat::Rgba16 => for px in c.data.chunks_exact(8) { values.insert(u16::from_le_bytes([px[0],px[1]])); },
                    PixelFormat::Rgba8 => for px in c.data.chunks_exact(4) { values.insert(u16::from(px[0])); },
                    _ => panic!("unexpected format"),
                }
                println!("canonical format={:?} bytes={} distinct_red={}", c.descriptor.format, c.data.len(), values.len());
                if p.file_name().unwrap() == "rgb16.png" {
                    assert_eq!(provider.canonical_source_bits(), None);
                    assert_eq!(values.len(), 256);
                }
                if p.file_name().unwrap() == "yuv10.mkv" {
                    assert_eq!(c.descriptor.format, PixelFormat::Rgba16);
                    assert!(values.len() > 256);
                }
            },
            Err(e) => println!("canonical error={e}"),
        }
    }
}
