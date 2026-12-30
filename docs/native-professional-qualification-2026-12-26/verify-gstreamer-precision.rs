use ner_decoder::{FrameProvider, GStreamerVideoProvider, CanonicalFetch, PixelFormat};
use std::{path::Path, time::{Duration,Instant}, collections::HashSet};
fn main() {
    for file in std::env::args().skip(1) {
        let p=Path::new(&file);
        let provider=match GStreamerVideoProvider::open_blocking_with_timeout(p,Duration::from_secs(15)) {
            Ok(p)=>p, Err(e)=>{println!("OPEN FAILED {file}: {e:#}"); continue;}
        };
        println!("OPEN {file} source_bits={:?} dimensions={:?} duration_ms={}",provider.canonical_source_bits(),provider.dimensions(),provider.duration_ms());
        match provider.get_canonical_frame(0.0) {
            Ok(f)=>{
                let levels:HashSet<u16>=match f.descriptor.format {
                    PixelFormat::Rgba8=>f.data.chunks_exact(4).map(|p|u16::from(p[0])).collect(),
                    PixelFormat::Rgba16=>f.data.chunks_exact(8).map(|p|u16::from_le_bytes([p[0],p[1]])).collect(),
                    _=>panic!("unexpected format")
                };
                println!("STILL format={:?} levels={}",f.descriptor.format,levels.len());
            }, Err(e)=>println!("STILL FAILED {e:#}")
        }
        provider.prime_for_consumer("audit",0.0);
        let start=Instant::now();
        loop {
            match provider.try_get_canonical_frame_for("audit",0.0) {
                Ok(CanonicalFetch::Frame(f))=>{println!("LIVE format={:?} bytes={} elapsed_ms={}",f.descriptor.format,f.data.len(),start.elapsed().as_millis());break;},
                Ok(CanonicalFetch::NotReady) if start.elapsed()<Duration::from_secs(5)=>std::thread::sleep(Duration::from_millis(20)),
                Ok(other)=>{println!("LIVE unavailable {other:?} elapsed_ms={} diagnostics={:?}",start.elapsed().as_millis(),provider.stream_diagnostics());break;},
                Err(e)=>{println!("LIVE FAILED {e:#}");break;}
            }
        }
    }
}
