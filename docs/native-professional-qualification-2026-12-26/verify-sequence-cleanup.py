"""Exercise the production sequence listing and cleanup functions on temp files."""
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[2]
source = (root / 'rust/export/crates/muxer/src/lib.rs').read_text(encoding='utf-8')
functions = source[source.index('pub fn sequence_files('):source.index('impl Mp4Muxer {\n    /// Begin streaming a picture sequence')]
test = r'''
use std::{fs,path::{Path,PathBuf}};
fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let pattern=dir.join("shot-%06d.png");
    for name in ["shot-000000.png","shot-000001.png","shot-notes.png","shot-000002png","other.png"] {
        fs::write(dir.join(name),name).unwrap();
    }
    let listed=sequence_files(&pattern,"png");
    println!("listed={:?}",listed.iter().map(|p|p.file_name().unwrap()).collect::<Vec<_>>());
    assert_eq!(listed.len(),2);
    remove_sequence_files(&pattern,"png");
    assert!(dir.join("shot-notes.png").exists());
    assert!(dir.join("shot-000002png").exists());
    assert!(dir.join("other.png").exists());
    println!("cleanup removed only matching frames; unrelated files retained");
}
'''
with tempfile.TemporaryDirectory(prefix='octavius-sequence-cleanup-') as tmp:
    p = Path(tmp)
    (p / 'probe.rs').write_text(functions + test, encoding='utf-8')
    subprocess.run(['rustc', '--edition=2021', str(p / 'probe.rs'), '-o', str(p / 'probe.exe')], check=True)
    fixture = p / 'fixture'
    fixture.mkdir()
    subprocess.run([str(p / 'probe.exe'), str(fixture)], check=True)
