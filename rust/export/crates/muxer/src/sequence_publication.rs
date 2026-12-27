use std::io;
use std::path::Path;

/// Publish an attempt-owned, complete directory in one filesystem operation.
/// The destination must not exist. On failure the staging directory is cleaned
/// up by its owner and the destination is left untouched.
pub fn publish_sequence_directory(stage: tempfile::TempDir, destination: &Path) -> io::Result<()> {
    rename_directory_noreplace(stage.path(), destination)?;
    // The directory has moved. Do not let TempDir attempt to remove its old name.
    let _ = stage.into_path();
    Ok(())
}

#[cfg(windows)]
fn rename_directory_noreplace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(existing: *const u16, new: *const u16) -> i32;
    }
    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let mut value: Vec<u16> = path.as_os_str().encode_wide().collect();
        if value.contains(&0) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"));
        }
        value.push(0);
        Ok(value)
    }
    let source = wide(source)?;
    let destination = wide(destination)?;
    // MoveFileW fails if the destination already exists and never copies a
    // directory across volumes. The staging directory is a sibling.
    if unsafe { MoveFileW(source.as_ptr(), destination.as_ptr()) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn rename_directory_noreplace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn renameat2(olddirfd: i32, oldpath: *const std::ffi::c_char, newdirfd: i32,
            newpath: *const std::ffi::c_char, flags: u32) -> i32;
    }
    let source = CString::new(source.as_os_str().as_bytes())?;
    let destination = CString::new(destination.as_os_str().as_bytes())?;
    // AT_FDCWD and RENAME_NOREPLACE. Fail closed if the filesystem lacks it.
    if unsafe { renameat2(-100, source.as_ptr(), -100, destination.as_ptr(), 1) } != 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn rename_directory_noreplace(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "atomic directory publication is unavailable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_complete_directory_without_replacing_existing_output() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("sequence");
        let stage = tempfile::tempdir_in(root.path()).unwrap();
        std::fs::write(stage.path().join("0000.png"), b"first").unwrap();
        std::fs::write(stage.path().join("0001.png"), b"second").unwrap();
        publish_sequence_directory(stage, &destination).unwrap();
        assert_eq!(std::fs::read(destination.join("0001.png")).unwrap(), b"second");
        let stage = tempfile::tempdir_in(root.path()).unwrap();
        let old_stage = stage.path().to_owned();
        std::fs::write(stage.path().join("0000.png"), b"replacement").unwrap();
        assert!(publish_sequence_directory(stage, &destination).is_err());
        assert!(!old_stage.exists());
        assert_eq!(std::fs::read(destination.join("0000.png")).unwrap(), b"first");
    }
}
