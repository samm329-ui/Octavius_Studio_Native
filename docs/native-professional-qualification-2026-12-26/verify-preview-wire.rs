// Use the current native header writer without building the desktop shell.
#[path = "../../apps/desktop/src-tauri/src/preview_identity.rs"]
mod preview_identity;
use preview_identity::{write_header, FramePublishIdentity, PreviewContextKind, FLAG_GPU_READBACK};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new fixture directory"));
    std::fs::create_dir(&dir).unwrap();
    for (w, h, seed) in [(1u32, 1u32, 3u32), (7, 3, 19), (31, 17, 71)] {
        let identity = FramePublishIdentity { kind: PreviewContextKind::PausedStill, context_id: 23,
            generation: 7, revision: 42, frame_index: 1234, timestamp_us: -123456 };
        let mut bytes = Vec::new();
        write_header(&mut bytes, w, h, FLAG_GPU_READBACK, &identity, 99);
        for i in 0..w*h*4 { bytes.push(((i * 17 + seed) % 256) as u8); }
        std::fs::write(dir.join(format!("{w}x{h}-{seed}.orpv")), bytes).unwrap();
    }
}
