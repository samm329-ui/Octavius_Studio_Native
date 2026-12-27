use ner_muxer::profiles::{MuxProfile,FormatLabels,containers_for,wire_video,wire_container};
use ner_protocol::messages::{VideoCodec,AudioCodec,Quality,ColorRange};
fn main() {
 for &v in VideoCodec::all() {
  if let Some(containers)=containers_for(v) {
   if let Some(&c)=containers.first() {
    match MuxProfile::new(c,v,AudioCodec::None,Quality::High,ColorRange::Full) {
     Ok(p)=>println!("{}\t{}\t{}\t{}\t{:?}",wire_video(v),wire_container(c),p.extension(),p.is_sequence(),p.video_args()),
     Err(e)=>eprintln!("REJECT {:?}: {e}",v),
    }
   }
  }
 }
}
