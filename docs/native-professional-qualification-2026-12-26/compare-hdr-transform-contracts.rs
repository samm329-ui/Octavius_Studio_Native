use ner_color::{ColorPipeline, ColorSpace, InputTransform, Range, Transfer, WorkingSpace, to_linear};

fn main() {
    for (space, working, transfer) in [
        (ColorSpace::Rec2100Pq, WorkingSpace::Rec2100Pq, Transfer::Pq),
        (ColorSpace::Rec2100Hlg, WorkingSpace::Rec2100Hlg, Transfer::Hlg),
    ] {
        let transform = InputTransform::new(space, Range::Full,
            &ColorPipeline { working, wide_gamut: false, auto_tone_map: false }, None);
        for v in [0.5, 0.75, 1.0] {
            println!("{transfer:?} signal={v} canonical_channel={} hdr_transform={:?}",
                to_linear(v, transfer), transform.convert([v; 3]));
        }
    }
}
