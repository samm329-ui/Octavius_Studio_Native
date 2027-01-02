//! Test-only helpers for the adopted media crates.
use std::path::PathBuf;
use std::sync::OnceLock;

/// Return the local FFmpeg executable when it can be started.
pub fn ffmpeg_or_skip(test: &str) -> Option<PathBuf> {
    let executable = std::env::var_os("CRAFT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    match std::process::Command::new(&executable).arg("-version").output() {
        Ok(result) if result.status.success() => Some(executable),
        _ => {
            eprintln!("{test}: FFmpeg unavailable, skipping oracle comparison");
            None
        }
    }
}

/// Writable, process-specific directory for generated test media.
pub fn fixtures_dir(name: &str) -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    let root = ROOT.get_or_init(|| {
        let path = std::env::temp_dir().join(format!("craft-media-tests-{}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create test fixture directory");
        path
    });
    let path = root.join(name);
    std::fs::create_dir_all(&path).expect("create test fixture subdirectory");
    path
}

/// Bounded, deterministic boundary variations for the existing media tests.
pub mod hostile {
    pub fn divisor() -> usize {
        std::env::var("CRAFT_HOSTILE_DIVISOR")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1)
    }

    pub fn hammer<F, R>(label: &str, seed: &[u8], rounds: usize, mut check: F)
    where
        F: FnMut(&[u8]) -> R,
    {
        let _ = check(seed);
        if seed.is_empty() {
            return;
        }
        let offset = label.bytes().fold(0usize, |a, b| a.wrapping_add(b as usize));
        for round in 0..rounds.div_ceil(divisor()) {
            let index = offset.wrapping_add(round / 4) % seed.len();
            let mut sample = seed.to_vec();
            match round % 4 {
                0 => sample.truncate(index),
                1 => sample[index] = 0,
                2 => sample[index] = u8::MAX,
                _ => sample[index] ^= 1 << ((round / 4) % 8),
            }
            let _ = check(&sample);
        }
    }
}

/// Synthetic VMD fixtures used by the existing demuxer tests.
pub mod vmd {
    pub struct Audio {
        pub sample_rate: u16,
        pub frame_length: i16,
        pub buffers: u16,
        pub flags: u16,
    }

    pub struct Spec {
        pub width: u16,
        pub height: u16,
        pub left: u16,
        pub top: u16,
        pub audio: Option<Audio>,
    }

    impl Spec {
        pub fn new(width: u16, height: u16) -> Self {
            Self { width, height, left: 0, top: 0, audio: None }
        }
    }

    pub struct Frame {
        kind: u8,
        flags: u8,
        rect: [u16; 4],
        data: Vec<u8>,
    }

    impl Frame {
        pub fn video(rect: [u16; 4], new_palette: bool, data: Vec<u8>) -> Self {
            Self { kind: 2, flags: if new_palette { 2 } else { 0 }, rect, data }
        }

        pub fn audio(flags: u8, data: Vec<u8>) -> Self {
            Self { kind: 1, flags, rect: [0; 4], data }
        }
    }

    pub fn build(spec: &Spec, blocks: &[Vec<Frame>]) -> Vec<u8> {
        let mut bytes = vec![0; 816];
        let put16 = |b: &mut [u8], at: usize, n: u16| b[at..at + 2].copy_from_slice(&n.to_le_bytes());
        let put32 = |b: &mut [u8], at: usize, n: u32| b[at..at + 4].copy_from_slice(&n.to_le_bytes());
        let per_block = blocks.first().map_or(0, Vec::len);
        assert!(blocks.iter().all(|b| b.len() == per_block));
        put16(&mut bytes, 0, 814);
        put16(&mut bytes, 6, blocks.len().try_into().expect("block count"));
        put16(&mut bytes, 8, spec.top);
        put16(&mut bytes, 10, spec.left);
        put16(&mut bytes, 12, spec.width);
        put16(&mut bytes, 14, spec.height);
        put16(&mut bytes, 18, per_block.try_into().expect("frame count"));
        put32(&mut bytes, 20, 816);
        for (i, byte) in bytes[28..796].iter_mut().enumerate() {
            *byte = ((i / 3) % 64) as u8;
        }
        if let Some(audio) = &spec.audio {
            put16(&mut bytes, 16, 0x1000);
            put16(&mut bytes, 804, audio.sample_rate);
            put16(&mut bytes, 806, audio.frame_length as u16);
            put16(&mut bytes, 808, audio.buffers);
            put16(&mut bytes, 810, audio.flags);
        }
        let mut offsets = Vec::new();
        let mut records = Vec::new();
        for block in blocks {
            let mut offset = [0u8; 6];
            offset[2..].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
            offsets.extend_from_slice(&offset);
            for frame in block {
                let mut record = [0u8; 16];
                record[0] = frame.kind;
                put32(&mut record, 2, frame.data.len().try_into().expect("frame size"));
                if frame.kind == 1 {
                    record[6] = frame.flags;
                } else {
                    for (i, coordinate) in frame.rect.iter().enumerate() {
                        put16(&mut record, 6 + i * 2, *coordinate);
                    }
                    record[15] = frame.flags;
                }
                records.extend_from_slice(&record);
                bytes.extend_from_slice(&frame.data);
            }
        }
        let toc = bytes.len().try_into().expect("fixture size");
        put32(&mut bytes, 812, toc);
        bytes.extend_from_slice(&offsets);
        bytes.extend_from_slice(&records);
        bytes
    }
}
