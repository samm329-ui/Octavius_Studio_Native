//! Content-hash an asset on disk. Native mirror of `media/storage/hashing.ts`
//! `hashFile` (uses `crypto.subtle.digest('SHA-256', ...)` in the browser).
//! The runtime audio mixer already resolves `runtime://sha256:<hash>` assets
//! against `assets_dir/<hash>` + extension fallbacks; this writer produces
//! the `<hash>` half of that contract.
//!
//! Streaming over 64 KiB blocks (never the whole file in RAM) on top of the
//! `sha2` crate — the previous hand-rolled implementation fed one byte at a
//! time through a bit-counting loop and turned hashing a 200 MB asset into
//! multiple seconds of CPU on the calling thread.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256 as Sha256Inner};

/// Streaming SHA-256 over the file contents.
pub fn sha256_of_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256Inner::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).with_context(|| "read")?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Compatibility shim kept for existing unit tests: the canonical 64-char
/// hex digest, via the `sha2` crate.
pub struct Sha256 {
    inner: Sha256Inner,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            inner: Sha256Inner::new(),
        }
    }

    pub fn update(&mut self, chunk: &[u8]) {
        self.inner.update(chunk);
    }

    pub fn hex_digest(self) -> String {
        format!("{:x}", self.inner.finalize())
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_string_digest_is_known_constant() {
        let h = Sha256::new().hex_digest();
        assert_eq!(
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            h
        );
    }

    #[test]
    fn abc_digest_matches_fips() {
        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            h.hex_digest()
        );
    }

    #[test]
    fn multi_block_update_matches_one_shot() {
        let bytes: Vec<u8> = (0u8..=200).cycle().take(1024).collect();
        let mut once = Sha256::new();
        once.update(&bytes);
        let one = once.hex_digest();

        let mut chunked = Sha256::new();
        for c in bytes.chunks(37) {
            chunked.update(c);
        }
        let two = chunked.hex_digest();
        assert_eq!(one, two);
    }

    #[test]
    fn sha256_of_file_streaming_matches_one_shot() {
        let dir = std::env::temp_dir().join("octavius-sha-file");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bytes.bin");
        std::fs::write(&path, &{
            let mut v = Vec::new();
            for i in 0..(128 * 1024 + 17) {
                v.push((i % 251) as u8);
            }
            v
        })
        .unwrap();
        let hash = sha256_of_file(&path).unwrap();
        assert_eq!(hash.len(), 64);
        // Verify via one-shot equivalent.
        let bytes = std::fs::read(&path).unwrap();
        let mut h = Sha256::new();
        h.update(&bytes);
        assert_eq!(hash, h.hex_digest());
    }
}
