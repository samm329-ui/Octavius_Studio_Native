//! Read the track's explicit Matroska CodecDelay. No codec defaults are inferred.
use anyhow::{bail, ensure, Context, Result};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

const SEGMENT: u64 = 0x18538067;
const TRACKS: u64 = 0x1654ae6b;
const CLUSTER: u64 = 0x1f43b675;
const TRACK_ENTRY: u64 = 0xae;
const HEADER_LIMIT: u64 = 16 * 1024 * 1024;
const TRACK_LIMIT: u64 = 2 * 1024 * 1024;

pub(super) fn vint<R: Read>(reader: &mut R, id: bool) -> Result<Option<u64>> {
    let mut first = [0u8; 1];
    reader.read_exact(&mut first)?;
    ensure!(first[0] != 0, "invalid EBML integer");
    let length = first[0].leading_zeros() as usize + 1;
    ensure!(
        length <= if id { 4 } else { 8 },
        "invalid EBML integer length"
    );
    let mask = 0x80u8 >> (length - 1);
    let mut value = u64::from(if id { first[0] } else { first[0] & !mask });
    for _ in 1..length {
        reader.read_exact(&mut first)?;
        value = (value << 8) | u64::from(first[0]);
    }
    let unknown = !id && value == (1u64 << (7 * length)) - 1;
    Ok((!unknown).then_some(value))
}

pub(super) fn header<R: Read>(reader: &mut R) -> Result<(u64, Option<u64>)> {
    let id = vint(reader, true)?.context("unknown EBML ID")?;
    Ok((id, vint(reader, false)?))
}

pub(super) fn unsigned(bytes: &[u8]) -> Result<u64> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= 8,
        "invalid EBML unsigned integer"
    );
    Ok(bytes.iter().fold(0u64, |v, b| (v << 8) | u64::from(*b)))
}

fn tracks(bytes: &[u8]) -> Result<Option<u64>> {
    let mut cursor = Cursor::new(bytes);
    let mut audio = Vec::new();
    while cursor.position() < bytes.len() as u64 {
        let (id, size) = header(&mut cursor)?;
        let size = size.context("unknown track element size")?;
        let begin = cursor.position();
        let end = begin.checked_add(size).context("track size overflow")?;
        ensure!(end <= bytes.len() as u64, "truncated track element");
        if id == TRACK_ENTRY {
            let mut entry = Cursor::new(&bytes[begin as usize..end as usize]);
            let (mut kind, mut codec, mut delay) = (None, Vec::new(), 0);
            while entry.position() < size {
                let (field, length) = header(&mut entry)?;
                let length = length.context("unknown track field size")?;
                let from = entry.position();
                let to = from.checked_add(length).context("track field overflow")?;
                ensure!(to <= size, "truncated track field");
                let data = &entry.get_ref()[from as usize..to as usize];
                match field {
                    0x83 => kind = Some(unsigned(data)?),
                    0x86 => codec = data.to_vec(),
                    0x56aa => delay = unsigned(data)?,
                    _ => (),
                }
                entry.set_position(to);
            }
            if kind == Some(2) {
                audio.push((codec, delay));
            }
        }
        cursor.set_position(end);
    }
    let delayed = audio
        .iter()
        .find(|(codec, delay)| codec.starts_with(b"A_AAC") && *delay > 0);
    if let Some((_, delay)) = delayed {
        ensure!(
            audio.len() == 1,
            "AAC CodecDelay with multiple audio tracks is unqualified"
        );
        ensure!(*delay <= 1_000_000_000, "AAC CodecDelay exceeds one second");
        Ok(Some(*delay))
    } else if audio.len() == 1 && audio[0].0.starts_with(b"A_AAC") {
        Ok(Some(0))
    } else {
        Ok(None)
    }
}

pub(super) fn aac_delay(path: &Path) -> Result<Option<u64>> {
    let mut file = std::fs::File::open(path)?;
    let mut in_segment = false;
    loop {
        ensure!(
            file.stream_position()? < HEADER_LIMIT,
            "Matroska track header exceeds scan limit"
        );
        let (id, size) = header(&mut file)?;
        if id == SEGMENT && !in_segment {
            in_segment = true;
            continue;
        }
        if in_segment && id == TRACKS {
            let size = size.context("unknown Tracks size")?;
            ensure!(size <= TRACK_LIMIT, "Matroska Tracks exceeds scan limit");
            let mut bytes = vec![0; size as usize];
            file.read_exact(&mut bytes)?;
            return tracks(&bytes);
        }
        if in_segment && id == CLUSTER {
            bail!("Matroska cluster precedes track metadata");
        }
        let size = size.context("unknown Matroska header size")?;
        let next = file
            .stream_position()?
            .checked_add(size)
            .context("Matroska header overflow")?;
        ensure!(
            next <= HEADER_LIMIT,
            "Matroska track header exceeds scan limit"
        );
        file.seek(SeekFrom::Start(next))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(codec: &[u8], delay: u32) -> Vec<u8> {
        let mut fields = vec![0x83, 0x81, 2, 0x86, 0x80 | codec.len() as u8];
        fields.extend_from_slice(codec);
        fields.extend_from_slice(&[0x56, 0xaa, 0x84]);
        fields.extend_from_slice(&delay.to_be_bytes());
        let mut result = vec![0xae, 0x80 | fields.len() as u8];
        result.extend(fields);
        result
    }

    #[test]
    fn uses_only_explicit_aac_delay() {
        assert_eq!(
            tracks(&entry(b"A_AAC", 21_333_333)).unwrap(),
            Some(21_333_333)
        );
        assert_eq!(tracks(&entry(b"A_AAC", 0)).unwrap(), Some(0));
        assert_eq!(tracks(&entry(b"A_OPUS", 6_500_000)).unwrap(), None);
    }

    #[test]
    fn rejects_ambiguous_and_truncated_tracks() {
        let mut multiple = entry(b"A_AAC", 21_333_333);
        multiple.extend(entry(b"A_AAC", 0));
        assert!(tracks(&multiple).is_err());
        let mut truncated = entry(b"A_AAC", 21_333_333);
        truncated.pop();
        assert!(tracks(&truncated).is_err());
    }
}
