"""Compile verbatim desktop path functions with a minimal job-state stand-in.

Usage: python verify-desktop-export-paths.py <target/debug/deps>
The runtime path derivation and format temp-path implementations are real.
No desktop dialog or application process is started.
"""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[2]
source = (root / 'apps/desktop/src-tauri/src/commands/export.rs').read_text(encoding='utf-8')
deps = Path(sys.argv[1]).resolve()
native = (root / 'rust/export/crates/runtime/src/native_config.rs').as_posix()
format_lib = next(deps.glob('liboctavius_format-*.rlib'))

def section(start, end):
    return source[source.index(start):source.index(end, source.index(start))]

functions = (section('pub(crate) fn export_work_output', '/// Resolve a finished export artifact')
             + section('pub(crate) fn export_artifact_for_job', '/// Promote a staged artifact')
             + section('pub(crate) fn promote_export_file', '#[cfg(test)]'))
prefix = '''
extern crate self as ner_runtime;
extern crate self as octavius_app;
#[path = "NATIVE_PATH"] pub mod native_config;
pub use native_config::NativeDirs;
pub mod export_manager {
    #[derive(Clone,PartialEq,Debug)] pub enum ExportStatus { Done, Running }
    #[derive(Clone)] pub struct Job { pub status: ExportStatus }
}
struct Manager { job: export_manager::Job }
impl Manager { fn get(&self, _: &str) -> Option<&export_manager::Job> { Some(&self.job) } }
struct Queue { manager: Manager }
struct StateLock(Queue);
impl StateLock { fn lock(&self) -> &Queue { &self.0 } }
struct AppState { export: StateLock }
'''.replace('NATIVE_PATH', native)
suffix = '''
fn main() {
    let state=AppState { export: StateLock(Queue { manager: Manager {
        job: export_manager::Job { status: export_manager::ExportStatus::Done } } }) };
    let lookup=export_artifact_for_job(&state,"job-probe").unwrap();
    for requested in ["", "out.mp4", "out.mov", "out.webm", "out.mkv", "out.png", "out.exr", "out.dpx"] {
        let actual=export_work_output(requested,"job-probe");
        println!("requested={requested:?} worker={} save_lookup={} same={}",actual.display(),lookup.display(),actual==lookup);
    }
    let dir=std::path::PathBuf::from(std::env::var_os("TEMP").unwrap()).join("promotion");
    std::fs::create_dir_all(&dir).unwrap();
    let src=dir.join("source.mov"); let dst=dir.join("destination.mov");
    std::fs::write(&src,b"new").unwrap(); std::fs::write(&dst,b"previous").unwrap();
    promote_export_file(&src,&dst).unwrap();
    assert_eq!(std::fs::read(&dst).unwrap(),b"new");
    println!("existing destination replaced with staged bytes");
    let invalid=dir.join("existing-directory"); std::fs::create_dir_all(&invalid).unwrap();
    std::fs::write(invalid.join("sentinel"),b"previous").unwrap();
    assert!(promote_export_file(&src,&invalid).is_err());
    assert_eq!(std::fs::read(invalid.join("sentinel")).unwrap(),b"previous");
    println!("failed rename preserves existing directory contents");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(),3);
    println!("no staging file remains after tested failure");
}
'''
with tempfile.TemporaryDirectory(prefix='octavius-save-path-') as tmp:
    p = Path(tmp)
    (p / 'probe.rs').write_text(prefix + functions + suffix, encoding='utf-8')
    subprocess.run(['rustc', '--edition=2021', str(p / 'probe.rs'), '-o', str(p / 'probe.exe'),
                    '-L', f'dependency={deps}', '--extern', f'octavius_format={format_lib}'], check=True)
    env = os.environ.copy()
    env['TEMP'] = tmp
    env['TMP'] = tmp
    subprocess.run([str(p / 'probe.exe')], env=env, check=True)
