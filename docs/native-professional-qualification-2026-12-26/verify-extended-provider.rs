use ner_decoder::{FrameProvider, GStreamerVideoProvider};
use std::{path::PathBuf, time::Duration};

fn main() {
    let source=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let out=source.parent().unwrap().join("frames");
    std::fs::create_dir_all(&out).unwrap();
    let provider=GStreamerVideoProvider::open_blocking_with_timeout(&source,Duration::from_secs(20)).unwrap();
    for (index,time) in [0.0,40.0,80.0,1500.0,1533.0,1000.0].into_iter().enumerate() {
        match provider.get_canonical_frame(time) {
            Ok(frame)=>{
                println!("audit_vfr_frame {index} {time} {:?}",frame.descriptor.timestamp.and_then(|t|t.to_ms()).unwrap_or(f64::NAN));
                println!("audit_vfr_layout {index} {:?}",frame.format());
                std::fs::write(out.join(format!("{index:02}.rgba")),frame.data).unwrap();
            }
            Err(error)=>println!("audit_vfr_error {index} {time} {error:#}"),
        }
    }
}
