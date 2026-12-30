use ner_muxer::profiles::MuxProfile;
use ner_protocol::messages::{Container,VideoCodec,AudioCodec,Quality,ColorRange};
fn main() {
 let p=MuxProfile::new(Container::Mov,VideoCodec::ProresRaw,AudioCodec::Pcm,Quality::High,ColorRange::Full).unwrap();
 for a in p.video_args() {println!("{a}");}
}
