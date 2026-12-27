use ner_decoder::{class_for_path_or_content, DetectionSource, MediaClass};
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    for (name, expected_class, expected_source) in [
        ("same.wav", MediaClass::Audio, DetectionSource::Extension),
        ("same.mp4", MediaClass::Video, DetectionSource::Extension),
        ("same.bin", MediaClass::Audio, DetectionSource::Magic),
    ] {
        let (class, source) = class_for_path_or_content(&dir.join(name));
        println!("{name} class={} source={}", class.as_str(), source.as_str());
        assert_eq!((class, source), (expected_class, expected_source));
    }
}
