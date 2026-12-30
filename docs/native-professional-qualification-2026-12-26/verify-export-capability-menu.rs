fn main() -> Result<(), Box<dyn std::error::Error>> {
    let caps = ner_muxer::capabilities::snapshot()?;
    for (codec, encoder) in &caps.video_encoders {
        println!("encoder\t{codec}\t{encoder}");
    }
    if let Some(codecs) = caps.codecs_by_container.get("mov") {
        for codec in codecs { println!("mov\t{codec}"); }
    }
    Ok(())
}
