use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, Container, ExportSettings, VideoCodec}};
use ner_muxer::Mp4Muxer;

fn main() {
    let settings = ExportSettings { width:1920, height:1080, fps:24, fps_num:24, fps_den:1, ..Default::default() };
    let mut config = ExportConfiguration::from_settings(&settings,1920,1080);
    config.video.codec = VideoCodec::H265;
    config.video.profile = Some("High".into());
    config.video.level = Some("4.2".into());
    println!("config_validation={:?}", config.validate());
    match Mp4Muxer::new(1920,1080,24).try_with_config(&config) {
        Ok(muxer) => {
            let args = muxer.profile().video_args();
            println!("resolved_video_args={args:?}");
            assert!(args.windows(2).any(|pair| pair == ["-profile:v", "High"]));
            assert!(args.windows(2).any(|pair| pair == ["-level", "4.2"]));
        },
        Err(error) => panic!("configuration was rejected: {error:#}"),
    }
    let mut depth = config.clone();
    depth.video.bit_depth = Some(10);
    let mut pixel = config.clone();
    pixel.video.pixel_format = Some("yuv420p10le".into());
    let mut hdr = config.clone();
    hdr.processing.hdr = true;
    let mut matrix = config.clone();
    matrix.processing.matrix = Some("bt709".into());
    for (name, request) in [("10-bit depth",depth),("10-bit pixel format",pixel),
                             ("HDR",hdr),("explicit matrix",matrix)] {
        let result = request.validate();
        println!("request={name} validation={result:?}");
        assert!(result.is_err(), "{name} unexpectedly accepted");
    }
    let mut pcm = config.clone();
    pcm.container = Container::Mov;
    pcm.video.codec = VideoCodec::H264;
    pcm.audio.enabled = true;
    pcm.audio.codec = AudioCodec::Pcm;
    let mut previous = None;
    for depth in [16,24,32] {
        pcm.audio.bit_depth = Some(depth);
        let muxer = Mp4Muxer::new(1920,1080,24).try_with_config(&pcm).unwrap();
        let args = muxer.profile().audio_args();
        println!("requested_pcm_depth={depth} audio_args={args:?}");
        if let Some(prior) = previous.as_ref() { assert_eq!(prior,&args); }
        previous = Some(args);
    }
}
