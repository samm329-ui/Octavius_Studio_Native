use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, ExportSettings},
    rendering_profile::RenderingProfile, snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use ner_snapshot::ProjectState;
use octavius_playback::audio_session::AudioSession;
use serde_json::json;
use std::{path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};
use tokio_util::sync::CancellationToken;

#[test]
#[ignore]
fn preview_precision_edit_probe() {
    use crate::preview_pipeline::{build_snapshot,render_frame_cancellable};
    use octavius_core::{model::{create_empty_project,Project,Clip,MediaAsset,TrackType},
        commands::EditorCommand,time::FrameRate,reduce};
    use octavius_playback::scene::PreviewRenderContext;
    struct TraceProvider(Arc<dyn FrameProvider>);
    impl FrameProvider for TraceProvider {
        fn dimensions(&self)->(u32,u32) { self.0.dimensions() }
        fn get_frame(&self,t:f64)->anyhow::Result<ner_decoder::VideoFrame> { self.0.get_frame(t) }
        fn canonical_source_bits(&self)->Option<u8> { self.0.canonical_source_bits() }
        fn decoded_color(&self)->ner_decoder::DecodedColorMetadata { self.0.decoded_color() }
        fn get_canonical_frame(&self,t:f64)->anyhow::Result<ner_decoder::CanonicalFrame> {
            let result=self.0.get_canonical_frame(t);
            println!("precision_render_provider requested_ms={t:.6} timestamp={:?}",
                result.as_ref().ok().and_then(|f|f.descriptor.timestamp));
            result
        }
    }
    let dir=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_MIXED_DIR").unwrap());
    let source=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_SOURCE").unwrap());
    use ner_decoder::FrameProvider;
    for warm in [false,true] {
        let provider=ner_decoder::GStreamerVideoProvider::open_blocking_with_timeout(&source,Duration::from_secs(20)).unwrap();
        if warm {
            let zero=provider.get_canonical_frame(0.0);
            println!("precision_provider_warm success={}",zero.is_ok());
        }
        match provider.get_canonical_frame(1500.0) {
            Ok(frame)=>{
                println!("precision_provider_request warm={warm} timestamp={:?} format={:?}",
                    frame.descriptor.timestamp,frame.format());
                if frame.format()==ner_decoder::PixelFormat::Rgba16 {
                    let rgba:Vec<u8>=frame.data.chunks_exact(2).map(|b|{
                        let v=u16::from_le_bytes([b[0],b[1]]) as u32;
                        ((v+128)/257) as u8
                    }).collect();
                    std::fs::write(dir.join(format!("preview-provider-{warm}.rgba")),rgba).unwrap();
                }
            },
            Err(e)=>println!("precision_provider_failure warm={warm} error={e:#}"),
        }
    }
    let mut project=create_empty_project("precision edit audit");
    for sequence in project.sequences.values_mut() {
        sequence.canvas.width=640; sequence.canvas.height=360; sequence.fps=30.0; sequence.timebase=None;
    }
    let track=project.tracks.values().find(|t|t.track_type==TrackType::Video).unwrap().id.clone();
    let asset:MediaAsset=serde_json::from_value(json!({"id":"precision-asset","name":"source",
        "kind":"video","nativePath":source,"storageMode":"linked","duration":2.0,"fps":30.0})).unwrap();
    project.media_assets.push(asset);
    let clip:Clip=serde_json::from_value(json!({"id":"precision-clip","type":"video","trackId":track,
        "assetId":"precision-asset","display":{"from":0.0,"to":2000.0},"trim":{"from":0.0,"to":2000.0},
        "details":{"src":source,"nativePath":source,"width":640,"height":360}})).unwrap();
    project.tracks.get_mut(&track).unwrap().clip_ids.push("precision-clip".into());
    project.clips.insert("precision-clip".into(),clip);
    let render=|project:Project,time_ms:f64,label:&str,warm:bool| {
        let media=crate::media_providers::MediaProviderCache::new(dir.clone());
        let mut snapshot=build_snapshot(Arc::new(project),&media,Duration::from_secs(20),
            Some(Arc::new(ner_renderer::FontStore::new()))).unwrap();
        assert!(snapshot.complete);
        snapshot.providers=Arc::new(snapshot.providers.iter().map(|(key,provider)|
            (key.clone(),Arc::new(TraceProvider(provider.clone())) as Arc<dyn FrameProvider>)).collect());
        let mut ctx=PreviewRenderContext::new_live_preview_shared(Default::default());
        ctx.set_readback_enabled(true); ctx.set_rendering_profile(RenderingProfile::Rgba16FloatQuality);
        if warm {
            let result=render_frame_cancellable(&mut ctx,&snapshot,0.0,640,360,30.0,
                FrameRate::from_f64(30.0),&Arc::new(AtomicBool::new(false)),1.0);
            println!("precision_edit_warm label={label} success={}",matches!(result,Ok(Some(_))));
        }
        println!("precision_edit_request label={label} time_ms={time_ms:.3}");
        let result=render_frame_cancellable(&mut ctx,&snapshot,time_ms,640,360,30.0,
            FrameRate::from_f64(30.0),&Arc::new(AtomicBool::new(false)),1.0);
        let (frame,timing)=match result {
            Ok(Some(pair))=>pair,
            other=>{println!("precision_edit_failure label={label} result={:?}",other.err().map(|e|format!("{e:#}"))); return None;}
        };
        assert_eq!(timing.backend.as_str(),"gpu");
        assert!(frame.skipped_sources.is_empty());
        assert_eq!(frame.rgba.len(),640*360*4);
        std::fs::write(dir.join(format!("preview-{label}.rgba")),&frame.rgba).unwrap();
        println!("precision_edit_render label={label} time_ms={time_ms:.3} backend={}",timing.backend.as_str());
        Some(frame.rgba)
    };
    let zero=render(project.clone(),0.0,"zero",false);
    let cold=render(project.clone(),1500.0,"before",false);
    let warmed=render(project.clone(),1500.0,"warmed",true);
    assert!(reduce(&mut project,EditorCommand::SplitClip {
        clipId:"precision-clip".into(),splitTimeMs:1000.0,temporaryIds:None
    }));
    let tail=project.clips.values().find(|c|c.display.from==1000.0).expect("split tail").id.clone();
    assert!(reduce(&mut project,EditorCommand::MoveClip {clipId:tail.clone(),newStart:1200.0,newTrackId:None}));
    println!("precision_edit_tail id={tail} display={:?} trim={:?}",project.clips[&tail].display,project.clips[&tail].trim);
    let after=render(project.clone(),1700.0,"after",true);
    let saved=serde_json::to_vec(&project).unwrap();
    let reopened:Project=serde_json::from_slice(&saved).unwrap();
    let restored=render(reopened,1700.0,"reopened",true);
    let mae=|a:&[u8],b:&[u8]| a.iter().zip(b).map(|(x,y)|(*x as f64-*y as f64).abs()).sum::<f64>()/a.len() as f64;
    if let (Some(before),Some(after),Some(restored))=(warmed,after,restored) {
        println!("precision_edit_compare warmed_before_after_mae={:.6} after_reopen_mae={:.6} cold_available={}",mae(&before,&after),mae(&after,&restored),cold.is_some());
    } else { panic!("one or more warmed renders failed; zero_available={}",zero.is_some()); }
}

#[test]
#[ignore]
fn preview_precision_probe() {
    use crate::preview_pipeline::{build_snapshot,render_frame_fast,render_frame_cancellable,FastPathCache,FastTickOutcome};
    use octavius_core::model::{create_empty_project,Clip,MediaAsset,TrackType};
    use octavius_core::time::FrameRate;
    use octavius_playback::{fast_path::compile_fast_plan,scene::PreviewRenderContext};
    let dir=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_MIXED_DIR").unwrap());
    let source=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_SOURCE").unwrap());
    let mut project=create_empty_project("precision preview audit");
    for sequence in project.sequences.values_mut() {
        sequence.canvas.width=640; sequence.canvas.height=360; sequence.fps=30.0; sequence.timebase=None;
    }
    let track=project.tracks.values().find(|t|t.track_type==TrackType::Video).unwrap().id.clone();
    let asset:MediaAsset=serde_json::from_value(json!({"id":"precision-asset","name":"source",
        "kind":"video","nativePath":source,"storageMode":"linked","duration":2.0,"fps":30.0})).unwrap();
    project.media_assets.push(asset);
    let clip:Clip=serde_json::from_value(json!({"id":"precision-clip","type":"video","trackId":track,
        "assetId":"precision-asset","display":{"from":0.0,"to":2000.0},"trim":{"from":0.0,"to":2000.0},
        "details":{"src":source,"nativePath":source,"width":640,"height":360}})).unwrap();
    project.tracks.get_mut(&track).unwrap().clip_ids.push("precision-clip".into());
    project.clips.insert("precision-clip".into(),clip);
    let project=Arc::new(project);
    let fast_media=crate::media_providers::MediaProviderCache::new(dir.clone());
    let generic_media=crate::media_providers::MediaProviderCache::new(dir);
    let fonts=Arc::new(ner_renderer::FontStore::new());
    let fast=build_snapshot(project.clone(),&fast_media,Duration::from_secs(20),Some(fonts.clone())).unwrap();
    let generic=build_snapshot(project,&generic_media,Duration::from_secs(20),Some(fonts)).unwrap();
    println!("precision_snapshot complete={} providers={} generic_complete={}",fast.complete,fast.providers.len(),generic.complete);
    assert!(fast.complete && generic.complete,"source unavailable to production preview");
    let plan=compile_fast_plan(&fast.state,640,360).expect("fixture must be fast-path eligible");
    let provider=fast.providers.get(&plan.provider_key).or_else(||fast.providers.get(&plan.src)).unwrap();
    println!("precision_provider canonical_source_bits={:?} dimensions={:?}",provider.canonical_source_bits(),provider.dimensions());
    provider.set_loop_range(Some((0.0,2000.0)));
    provider.prime_for_consumer(&plan.provider_key,0.0);
    let deadline=Instant::now()+Duration::from_secs(10);
    let frame=loop {
        if let Some(frame)=provider.try_get_frame_for(&plan.provider_key,0.0) { break frame; }
        assert!(Instant::now()<deadline,"no live frame returned");
        std::thread::sleep(Duration::from_millis(10));
    };
    let usable=ner_decoder::is_usable_frame(&frame);
    println!("precision_frame pts_ms={:.3} bytes={} expected_rgba8={} expected_rgba16={} usable={} synthetic={}",
        frame.pts_ms,frame.data.len(),640*360*4,640*360*8,usable,frame.synthetic);
    let cancel=Arc::new(AtomicBool::new(false));
    let mut cache=FastPathCache::new();
    let (mut holds,mut presented,mut fallback)=(0,0,0);
    for tick in 0..32 {
        let outcome=match render_frame_fast(&mut cache,&fast,0.0,640,360,30.0,640,360,&cancel,0,None,
            Default::default(),Some((0.0,2000.0))) {
            FastTickOutcome::Presented(_)=>{presented+=1;"presented"},
            FastTickOutcome::HoldLast=>{holds+=1;"hold"},
            FastTickOutcome::Fallback=>{fallback+=1;"fallback"},
        };
        if tick==0 || tick>=29 { println!("precision_fast tick={tick} outcome={outcome}"); }
    }
    println!("precision_fast_totals holds={holds} presented={presented} fallback={fallback}");
    for profile in [RenderingProfile::Rgba8Fast,RenderingProfile::Rgba16FloatQuality] {
        let mut ctx=PreviewRenderContext::new_live_preview_shared(Default::default());
        ctx.set_readback_enabled(true);
        ctx.set_rendering_profile(profile);
        match render_frame_cancellable(&mut ctx,&generic,0.0,640,360,30.0,FrameRate::from_f64(30.0),&cancel,1.0) {
            Ok(Some((frame,timing)))=>{
                std::fs::write(std::path::Path::new(&std::env::var_os("OCTAVIUS_AUDIT_MIXED_DIR").unwrap())
                    .join(format!("preview-{profile:?}.rgba")),&frame.rgba).unwrap();
                println!("precision_generic profile={profile:?} backend={} bytes={} skipped={:?}",
                    timing.backend.as_str(),frame.rgba.len(),frame.skipped_sources)
            },
            Ok(None)=>println!("precision_generic profile={profile:?} cancelled"),
            Err(error)=>println!("precision_generic profile={profile:?} error={error:#}"),
        }
        println!("precision_drop_begin context={profile:?}");
        drop(ctx);
        println!("precision_drop_end context={profile:?}");
    }
    println!("precision_drop_begin generic_snapshot");
    drop(generic);
    println!("precision_drop_end generic_snapshot");
    println!("precision_drop_begin fast_snapshot");
    drop(fast);
    println!("precision_drop_end fast_snapshot");
    println!("precision_drop_begin generic_cache");
    drop(generic_media);
    println!("precision_drop_end generic_cache");
    println!("precision_drop_begin fast_cache");
    drop(fast_media);
    println!("precision_drop_end fast_cache");
}

#[test]
#[ignore]
fn preview_composition_probe() {
    use crate::preview_pipeline::{build_snapshot, render_frame_cancellable};
    use octavius_playback::scene::PreviewRenderContext;
    use octavius_core::model::{create_empty_project, Clip, MediaAsset, TrackType};
    use octavius_core::time::FrameRate;
    use std::io::{Read,Seek,SeekFrom};
    let dir=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_MIXED_DIR").unwrap());
    let source=dir.join("source.mp4");
    let mut project=create_empty_project("composition audit");
    for sequence in project.sequences.values_mut() {
        sequence.canvas.width=640; sequence.canvas.height=360;
        sequence.fps=30.0; sequence.timebase=None;
    }
    let track=project.tracks.values().find(|t| t.track_type==TrackType::Video).unwrap().id.clone();
    let asset:MediaAsset=serde_json::from_value(json!({"id":"preview-asset","name":"source.mp4",
        "kind":"video","nativePath":source,"storageMode":"linked","duration":4.0,"fps":30.0})).unwrap();
    project.media_assets.push(asset);
    let clip:Clip=serde_json::from_value(json!({"id":"preview-clip","type":"video","trackId":track,
        "assetId":"preview-asset","display":{"from":0.0,"to":4000.0},"trim":{"from":0.0,"to":4000.0},
        "details":{"src":source,"nativePath":source,"width":640,"height":360}})).unwrap();
    project.tracks.get_mut(&track).unwrap().clip_ids.push("preview-clip".into());
    project.clips.insert("preview-clip".into(),clip);
    let cpu_media=crate::media_providers::MediaProviderCache::new(dir.clone());
    let gpu_media=crate::media_providers::MediaProviderCache::new(dir.clone());
    let project=Arc::new(project);
    let fonts=Arc::new(ner_renderer::FontStore::new());
    let cpu=build_snapshot(project.clone(),&cpu_media,Duration::from_secs(20),Some(fonts.clone())).unwrap();
    let gpu=build_snapshot(project.clone(),&gpu_media,Duration::from_secs(20),Some(fonts.clone())).unwrap();
    let fast_media=crate::media_providers::MediaProviderCache::new(dir.clone());
    let mut fast=build_snapshot(project,&fast_media,Duration::from_secs(20),Some(fonts)).unwrap();
    assert!(cpu.complete && gpu.complete);
    let mut cpu_ctx=PreviewRenderContext::new();
    let mut gpu_ctx=PreviewRenderContext::new_live_preview_shared(Default::default());
    gpu_ctx.set_readback_enabled(true);
    let cancel=Arc::new(AtomicBool::new(false));
    let mut reference=std::fs::File::open(dir.join("reference.rgba")).unwrap();
    let mae=|a:&[u8],b:&[u8]| {
        assert_eq!(a.len(),b.len());
        a.iter().zip(b).map(|(x,y)| (*x as f64-*y as f64).abs()).sum::<f64>()/a.len() as f64
    };
    let mut cpu_frames=Vec::new();
    for index in [0usize,30,60,90] {
        let ms=index as f64*1000.0/30.0;
        let render=|ctx:&mut PreviewRenderContext,snapshot:&crate::preview_pipeline::RenderSnapshot| {
            render_frame_cancellable(ctx,snapshot,ms,640,360,30.0,FrameRate::from_f64(30.0),&cancel,1.0)
                .unwrap().expect("render cancelled")
        };
        let (a,at)=render(&mut cpu_ctx,&cpu);
        let (b,bt)=render(&mut gpu_ctx,&gpu);
        assert!(a.skipped_sources.is_empty() && b.skipped_sources.is_empty());
        assert_eq!(a.rgba.len(),640*360*4); assert_eq!(b.rgba.len(),640*360*4);
        assert_eq!(bt.backend.as_str(),"gpu");
        reference.seek(SeekFrom::Start((index*640*360*4) as u64)).unwrap();
        let mut raw=vec![0u8;640*360*4]; reference.read_exact(&mut raw).unwrap();
        println!("composition_compare frame={index} time_ms={ms:.3} cpu={} gpu={} cpu_gpu_mae={:.6} cpu_reference_mae={:.6} gpu_reference_mae={:.6}",
            at.backend.as_str(),bt.backend.as_str(),mae(&a.rgba,&b.rgba),mae(&a.rgba,&raw),mae(&b.rgba,&raw));
        cpu_frames.push((index,a.rgba));
    }
    use crate::preview_pipeline::{render_frame_fast, FastPathCache, FastTickOutcome};
    use ner_decoder::FrameProvider;
    struct TraceProvider {
        inner:Arc<dyn FrameProvider>,
        requests:Arc<std::sync::Mutex<Vec<(f64,Option<f64>)>>>,
    }
    impl FrameProvider for TraceProvider {
        fn dimensions(&self)->(u32,u32) { self.inner.dimensions() }
        fn get_frame(&self,t:f64)->anyhow::Result<ner_decoder::VideoFrame> { self.inner.get_frame(t) }
        fn try_get_frame_for(&self,key:&str,t:f64)->Option<ner_decoder::VideoFrame> {
            let result=self.inner.try_get_frame_for(key,t);
            self.requests.lock().unwrap().push((t,result.as_ref().map(|f|f.pts_ms)));
            result
        }
        fn prime_for_consumer(&self,key:&str,t:f64) { self.inner.prime_for_consumer(key,t); }
        fn set_loop_range(&self,r:Option<(f64,f64)>) { self.inner.set_loop_range(r); }
        fn duration_ms(&self)->f64 { self.inner.duration_ms() }
    }
    let requests=Arc::new(std::sync::Mutex::new(Vec::new()));
    let providers=fast.providers.iter().map(|(k,v)| {
        let traced:Arc<dyn FrameProvider>=Arc::new(TraceProvider{inner:v.clone(),requests:requests.clone()});
        (k.clone(),traced)
    }).collect();
    fast.providers=Arc::new(providers);
    let mut cache=FastPathCache::new();
    let mut presented=0;
    for (index,expected) in cpu_frames {
        let ms=index as f64*1000.0/30.0;
        for (key,provider) in fast.providers.iter() {
            provider.prime_for_consumer(key,ms);
        }
        std::thread::sleep(Duration::from_millis(350));
        match render_frame_fast(&mut cache,&fast,ms,640,360,30.0,640,360,&cancel,0,None,Default::default(),None) {
            FastTickOutcome::Presented(p)=>{
                presented+=1;
                reference.seek(SeekFrom::Start((index*640*360*4) as u64)).unwrap();
                let mut raw=vec![0u8;640*360*4]; reference.read_exact(&mut raw).unwrap();
                println!("fast_compare frame={index} outcome=presented fast_generic_cpu_mae={:.6} fast_reference_mae={:.6} provider_requests={:?}",
                    mae(&p.frame.rgba,&expected),mae(&p.frame.rgba,&raw),requests.lock().unwrap());
            }
            FastTickOutcome::HoldLast=>println!("fast_compare frame={index} outcome=hold"),
            FastTickOutcome::Fallback=>println!("fast_compare frame={index} outcome=fallback"),
        }
        requests.lock().unwrap().clear();
    }
    assert!(presented>0,"fast path did not present any comparable frame");
}

#[test]
#[ignore]
fn preview_identity_probe() {
    use ner_decoder::{FrameProvider, GStreamerVideoProvider};
    let dir=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_MIXED_DIR").unwrap());
    let path=dir.join("source.mp4");
    let live=Arc::new(GStreamerVideoProvider::open_blocking_with_timeout(&path,Duration::from_secs(15)).unwrap());
    let (tx,rx)=std::sync::mpsc::sync_channel::<f64>(1);
    let worker={
        let live=live.clone();
        std::thread::spawn(move || {
            while let Ok(t)=rx.recv() { live.prime_for_consumer("audit-clip",t); }
        })
    };
    tx.send(0.0).unwrap();
    let start=Instant::now();
    let mut hits=0; let mut misses=0; let mut max_pts_error=0.0_f64; let mut samples=Vec::new();
    for i in 0..120 {
        let deadline=start+Duration::from_secs_f64(i as f64/30.0);
        if Instant::now()<deadline { std::thread::sleep(deadline-Instant::now()); }
        let requested=i as f64*1000.0/30.0;
        match live.try_get_frame_for("audit-clip",requested) {
            Some(frame)=>{
                assert!(!frame.synthetic && frame.data.len()==640*360*4);
                hits+=1;
                max_pts_error=max_pts_error.max((frame.pts_ms-requested).abs());
                if hits%4==0 && samples.len()<12 { samples.push((requested,frame)); }
            }
            None=>{
                misses+=1;
                let _=tx.try_send(requested);
            }
        }
    }
    drop(tx); worker.join().unwrap(); drop(live);
    println!("provider_live hits={hits} misses={misses} max_abs_pts_error_ms={max_pts_error:.3} sampled_hits={}",samples.len());
    assert!(hits>0 && !samples.is_empty(),"no comparable live frames");
    use std::io::{Read, Seek, SeekFrom};
    let mut reference=std::fs::File::open(dir.join("reference.rgba")).unwrap();
    let frame_bytes=640*360*4;
    assert_eq!(reference.metadata().unwrap().len(),120*frame_bytes as u64);
    for (requested,frame) in samples {
        let read_frame=|file:&mut std::fs::File,index:usize| {
            file.seek(SeekFrom::Start((index*frame_bytes) as u64)).unwrap();
            let mut data=vec![0u8;frame_bytes]; file.read_exact(&mut data).unwrap(); data
        };
        let requested_index=(requested*30.0/1000.0).round() as usize;
        let pts_index=((frame.pts_ms*30.0/1000.0).round() as usize).min(119);
        let mae=|data:&[u8]| data.iter().zip(&frame.data)
            .map(|(a,b)| (*a as f64-*b as f64).abs()).sum::<f64>()/frame.data.len() as f64;
        let requested_mae=mae(&read_frame(&mut reference,requested_index));
        let pts_mae=mae(&read_frame(&mut reference,pts_index));
        println!("provider_compare requested_ms={requested:.3} live_pts_ms={:.3} requested_index={requested_index} pts_index={pts_index} requested_rgba_mae={requested_mae:.6} pts_rgba_mae={pts_mae:.6}",frame.pts_ms);
    }
    // Deliberately let the decoder buffer at zero before requesting a distant
    // target. A loop range enables the production replay memo policy.
    let looped=GStreamerVideoProvider::open_blocking_with_timeout(&path,Duration::from_secs(15)).unwrap();
    looped.set_loop_range(Some((0.0,4000.0)));
    looped.prime_for_consumer("loop-audit",0.0);
    std::thread::sleep(Duration::from_millis(250));
    let target=3000.0;
    let first=looped.try_get_frame_for("loop-audit",target);
    if let Some(first)=first {
        looped.prime_for_consumer("loop-audit",target);
        std::thread::sleep(Duration::from_millis(250));
        let repeated=looped.try_get_frame_for("loop-audit",target);
        let blocking=looped.get_frame(target).unwrap();
        println!("provider_loop_replay target_ms={target:.3} first_pts_ms={:.3} repeated_pts_ms={:?} same_payload={:?}",
            first.pts_ms,repeated.as_ref().map(|f|f.pts_ms),repeated.as_ref().map(|f|f.data==first.data));
        println!("provider_loop_blocking target_ms={target:.3} blocking_pts_ms={:.3} same_payload={}",
            blocking.pts_ms,blocking.data==first.data);
    } else { println!("provider_loop_replay target_ms={target:.3} first=not_ready"); }
}

fn preview_worker(dir: PathBuf, stop: Arc<AtomicBool>, ready: std::sync::mpsc::SyncSender<()>) {
    use crate::preview_pipeline::{build_snapshot, render_frame_cancellable};
    use octavius_playback::scene::PreviewRenderContext;
    use octavius_core::model::{create_empty_project, Clip, MediaAsset, TrackType};
    use octavius_core::time::FrameRate;
    let mut project=create_empty_project("preview resource audit");
    if std::env::var_os("OCTAVIUS_AUDIT_MATCH_PREVIEW_GEOMETRY").is_some() {
        for sequence in project.sequences.values_mut() {
            sequence.canvas.width=640; sequence.canvas.height=360;
            sequence.fps=30.0; sequence.timebase=None;
        }
    }
    let track=project.tracks.values().find(|t| t.track_type==TrackType::Video).unwrap().id.clone();
    let source=dir.join("source.mp4");
    let asset:MediaAsset=serde_json::from_value(json!({"id":"preview-asset","name":"source.mp4",
        "kind":"video","nativePath":source,"storageMode":"linked","duration":4.0,"fps":30.0})).unwrap();
    project.media_assets.push(asset);
    let clip:Clip=serde_json::from_value(json!({"id":"preview-clip","type":"video","trackId":track,
        "assetId":"preview-asset","display":{"from":0.0,"to":4000.0},"trim":{"from":0.0,"to":4000.0},
        "details":{"src":source,"nativePath":source}})).unwrap();
    project.tracks.get_mut(&track).unwrap().clip_ids.push("preview-clip".into());
    project.clips.insert("preview-clip".into(),clip);
    let media=crate::media_providers::MediaProviderCache::new(dir);
    let snapshot=build_snapshot(Arc::new(project),&media,Duration::from_secs(20),Some(Arc::new(ner_renderer::FontStore::new()))).unwrap();
    assert!(snapshot.complete && !snapshot.providers.is_empty(), "preview source did not open");
    let live=std::env::var_os("OCTAVIUS_AUDIT_LIVE_PREVIEW").is_some();
    let mut ctx=if live {
        let mut ctx=PreviewRenderContext::new_live_preview_shared(Default::default());
        ctx.set_live_nonblocking(true);
        ctx.set_readback_enabled(true);
        ctx
    } else { PreviewRenderContext::new() };
    println!("preview_policy={} live_nonblocking={live}",ctx.gpu_policy().as_str());
    let cancel=stop.clone();
    ready.send(()).unwrap();
    let period=Duration::from_secs_f64(1.0/30.0);
    let mut deadline=Instant::now();
    let mut latencies=Vec::new(); let mut slow_frames=Vec::new(); let mut skipped=0usize; let mut late=0usize;
    let mut backends=std::collections::BTreeMap::new();
    let mut frame=0usize;
    while !stop.load(Ordering::Acquire) {
        let now=Instant::now();
        if now<deadline { std::thread::sleep(deadline-now); }
        if stop.load(Ordering::Acquire) { break; }
        let started=Instant::now();
        ctx.set_live_tick(frame as u64);
        let time_ms=(frame%120) as f64*1000.0/30.0;
        let result=render_frame_cancellable(&mut ctx,&snapshot,time_ms,640,360,30.0,
            FrameRate::from_f64(30.0),&cancel,1.0).unwrap();
        if let Some((rendered,timing))=result {
            *backends.entry(timing.backend.as_str()).or_insert(0usize)+=1;
            assert!(rendered.skipped_sources.is_empty(), "preview skipped a source");
            assert_eq!(rendered.rgba.len(),640*360*4);
            latencies.push(started.elapsed().as_secs_f64()*1000.0);
            slow_frames.push((*latencies.last().unwrap(),frame,time_ms,timing));
            if Instant::now()>deadline+period { late+=1; }
        }
        frame+=1; deadline+=period;
        while deadline<Instant::now() { deadline+=period; frame+=1; skipped+=1; }
    }
    latencies.sort_by(f64::total_cmp);
    slow_frames.sort_by(|a,b| b.0.total_cmp(&a.0));
    assert!(!latencies.is_empty());
    let percentile=|p:f64| latencies[((latencies.len()-1) as f64*p).round() as usize];
    println!("preview_frames={} skipped_ticks={skipped} late_frames={late} render_p50_ms={:.3} render_p95_ms={:.3} render_p99_ms={:.3}",
        latencies.len(),percentile(0.50),percentile(0.95),percentile(0.99));
    println!("preview_backends={backends:?}");
    for (wall,frame,time_ms,timing) in slow_frames.iter().take(5) {
        println!("preview_slow frame={frame} time_ms={time_ms:.3} wall_ms={wall:.3} timing={timing:?}");
    }
}

async fn export(dir: &Path, index: usize) {
    let settings = ExportSettings { width:640, height:360, fps:30, fps_num:30, fps_den:1,
        audio:AudioCodec::None, rendering_profile:RenderingProfile::Rgba8Fast, ..Default::default() };
    let config = ExportConfiguration::from_settings(&settings,640,360);
    let snapshot: ExportSnapshot = serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,"id":"mixed-device-audit",
        "fps":30,"width":640,"height":360,"duration_ms":4000,"start_frame":0,"end_frame":120,"total_frames":120,
        "tracks":[{"id":"v1","type":"video","clip_ids":["a"]}],
        "clips":[{"id":"a","name":"a","type":"video","track_id":"v1",
          "display":{"from":0,"to":4000},"trim":{"from":0,"to":4000},
          "details":{"src":dir.join("source.mp4").to_string_lossy()}}]})).unwrap();
    let state = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let input = PipelineInput { job_id:format!("mixed-device-{index}"), snapshot, state,
        settings:config.to_settings(), config:Some(config), assets_dir:dir.to_owned(),
        output_path:dir.join(format!("output-{index}.mp4")), diagnostic:false, matte_provider:None };
    let start=Instant::now();
    let result=run_export_job(input,&NullSink,&CancellationToken::new()).await;
    println!("export index={index} ms={} result={result:?}",start.elapsed().as_millis());
    assert!(result.is_ok());
}

#[test]
#[ignore]
fn mixed_device_workload() {
    tauri::async_runtime::block_on(async {
    let dir=PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_MIXED_DIR").unwrap());
    let mode=std::env::var("OCTAVIUS_AUDIT_MIXED_MODE").unwrap();
    let mixed=mode=="mixed" || mode=="mixed-preview";
    let preview=mode=="preview" || mode=="mixed-preview";
    let snapshot=serde_json::from_value(json!({"version":1,"evaluator_version":1,"scene_revision":1,
        "id":"silent-mixed-device","fps":30.0,"width":640,"height":360,"duration_ms":60000.0,
        "start_frame":0,"end_frame":1800,"total_frames":1800,"tracks":[{"id":"a1","type":"audio"}],
        "clips":[{"id":"silence","type":"audio","track_id":"a1","display":{"from":0.0,"to":60000.0},
          "trim":{"from":0.0,"to":60000.0},"details":{"src":dir.join("silence.wav"),
          "nativePath":dir.join("silence.wav"),"volume":100.0}}]})).unwrap();
    let mut session=AudioSession::create_from_snapshot(snapshot,&dir,0.0).unwrap();
    let stop=Arc::new(AtomicBool::new(false));
    let preview_worker=if preview {
        let (ready_tx,ready_rx)=std::sync::mpsc::sync_channel(1);
        let stop=stop.clone(); let dir=dir.clone();
        let worker=std::thread::spawn(move || preview_worker(dir,stop,ready_tx));
        ready_rx.recv_timeout(Duration::from_secs(30)).unwrap(); Some(worker)
    } else { None };
    let wave=if mixed {
        let stop=stop.clone(); let path=dir.join("wave.wav");
        Some(std::thread::spawn(move || {
            let mut passes=0;
            let cancelled=||stop.load(Ordering::Acquire);
            while !cancelled() {
                match ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform(&path,0.0,60.0,1000,&cancelled) {
                    Ok(level)=>{assert!(!level.buckets.is_empty());passes+=1;},
                    Err(_) if cancelled()=>break,
                    Err(e)=>panic!("waveform failed: {e}"),
                }
            }
            passes
        }))
    } else { None };
    session.play();
    let start=Instant::now();
    let exports=if mixed {
        let stop=stop.clone(); let dir=dir.clone();
        Some(tokio::spawn(async move {
            let mut count=0;
            while !stop.load(Ordering::Acquire) { export(&dir,count).await; count+=1; }
            count
        }))
    } else { None };
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(250));
        let stats=session.stream_stats();
        println!("sample wall_ms={} playhead_ms={:.3} clock_ms={:?} device={} callbacks={} underruns={} buffering={}",
            start.elapsed().as_millis(),session.playhead_ms(),session.clock_playhead_ms(),stats.device_status,
            stats.callback_count,stats.underruns,stats.buffering);
    }
    let stats=session.stream_stats(); session.pause(); stop.store(true,Ordering::Release);
    if let Some(worker)=preview_worker { worker.join().unwrap(); }
    if let Some(wave)=wave {println!("waveform_passes={}",wave.join().unwrap());}
    if let Some(exports)=exports {println!("completed_exports={}",exports.await.unwrap());}
    println!("device_status={} callbacks={} underruns={} counters={:?}",stats.device_status,stats.callback_count,
        stats.underruns,ner_runtime::profile::counter_snapshot());
    assert_eq!(stats.device_status,1); assert!(stats.callback_count>0);
    });
}
