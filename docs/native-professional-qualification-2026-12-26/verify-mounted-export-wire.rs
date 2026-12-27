use std::io::{self, Read};
use ner_protocol::export_config::ExportConfiguration;
use ner_muxer::Mp4Muxer;

fn main() {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let wire: serde_json::Value = serde_json::from_str(&input).unwrap();
    let config: ExportConfiguration = match serde_json::from_value(wire["config"].clone()) {
        Ok(c) => c,
        Err(e) => {
            println!("{}", serde_json::json!({"decodeError":e.to_string()}));
            return;
        }
    };
    let validation = config.validate().err().map(|e| e.to_string());
    let mux = Mp4Muxer::new(config.video.width, config.video.height,
        config.video.frame_rate.round() as u32).try_with_config(&config);
    let result = match mux {
        Ok(m) => serde_json::json!({"videoArgs":m.profile().video_args(),
            "audioArgs":m.profile().audio_args()}),
        Err(e) => serde_json::json!({"muxError":e.to_string()}),
    };
    println!("{}", serde_json::json!({"validationError":validation,
        "renderingProfile":config.rendering_profile.as_str(), "mux":result}));
}
