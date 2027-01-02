//! Sample-grid anchors for single-track, unlaced AAC-LC in Matroska.
//! Only block headers are read. Unsupported timing structures are rejected.
use super::matroska_delay::{header, unsigned, vint};
use anyhow::{bail, ensure, Context, Result};
use std::collections::VecDeque;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

const MAX_BLOCKS: usize = 2_000_000;
const MAX_RUNS: usize = 4096;

#[derive(Debug)]
struct Run {
    raw_ns: u64,
    source_sample: u64,
    blocks: u64,
}

#[derive(Debug)]
pub(super) struct Timeline {
    pub rate: u32,
    width: u64,
    tick_ns: u64,
    runs: Vec<Run>,
}

fn rounded_samples(ns: u64, rate: u32) -> u64 {
    ((u128::from(ns) * u128::from(rate) + 500_000_000) / 1_000_000_000) as u64
}

impl Timeline {
    fn expected(&self, run: &Run, blocks: u64) -> u64 {
        run.raw_ns.saturating_add(
            (u128::from(blocks) * u128::from(self.width) * 1_000_000_000 / u128::from(self.rate))
                as u64,
        )
    }

    /// Locate a decoded AAC frame using the nearest block on its run's grid.
    pub fn sample_at(&self, time: u64, frames: usize) -> Result<u64> {
        ensure!(
            frames as u64 == self.width,
            "AAC decoder changed frame size"
        );
        let index = self
            .runs
            .partition_point(|r| r.raw_ns <= time.saturating_add(self.tick_ns / 2));
        let run = self
            .runs
            .get(index.saturating_sub(1))
            .context("empty AAC timeline")?;
        let delta = time.abs_diff(run.raw_ns);
        ensure!(
            time.saturating_add(self.tick_ns) >= run.raw_ns,
            "AAC timestamp precedes run"
        );
        let denominator = u128::from(self.width) * 1_000_000_000;
        let block =
            ((u128::from(delta) * u128::from(self.rate) + denominator / 2) / denominator) as u64;
        ensure!(block < run.blocks, "AAC frame outside indexed run");
        ensure!(
            self.expected(run, block).abs_diff(time)
                <= self.tick_ns + 1_000_000_000 / u64::from(self.rate),
            "AAC frame timestamp does not match indexed run"
        );
        Ok(run
            .source_sample
            .saturating_add(block.saturating_mul(self.width)))
    }

    /// Return the next known silence interval in decoder sample coordinates.
    pub fn gap_covering(&self, sample: u64) -> Option<(u64, u64)> {
        self.runs.windows(2).find_map(|pair| {
            let end = pair[0]
                .source_sample
                .saturating_add(pair[0].blocks.saturating_mul(self.width));
            let next = pair[1].source_sample;
            (end <= sample && sample < next).then_some((end, next))
        })
    }
}

struct Reader {
    file: BufReader<std::fs::File>,
    pos: u64,
}
impl Read for Reader {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(bytes)?;
        self.pos += n as u64;
        Ok(n)
    }
}
impl Reader {
    fn skip_to(&mut self, end: u64) -> Result<()> {
        ensure!(end >= self.pos, "backward Matroska element");
        let distance = i64::try_from(end - self.pos)?;
        self.file.seek_relative(distance)?;
        self.pos = end;
        Ok(())
    }
    fn element(&mut self, limit: u64) -> Result<(u64, u64)> {
        let (id, size) = header(self)?;
        let end = self
            .pos
            .checked_add(size.context("unknown Matroska element size")?)
            .context("Matroska element overflow")?;
        ensure!(end <= limit, "Matroska element exceeds parent");
        Ok((id, end))
    }
    fn read_metadata(&mut self, end: u64, max: usize) -> Result<Vec<u8>> {
        let size = usize::try_from(end.checked_sub(self.pos).context("invalid element size")?)?;
        ensure!(size <= max, "Matroska metadata exceeds limit");
        let mut bytes = vec![0; size];
        self.read_exact(&mut bytes)?;
        Ok(bytes)
    }
    fn number(&mut self, end: u64) -> Result<u64> {
        unsigned(&self.read_metadata(end, 8)?)
    }
}

fn fields(bytes: &[u8]) -> Result<Vec<(u64, &[u8])>> {
    let mut cursor = std::io::Cursor::new(bytes);
    let mut result = Vec::new();
    while cursor.position() < bytes.len() as u64 {
        let (id, size) = header(&mut cursor)?;
        let start = cursor.position();
        let end = start
            .checked_add(size.context("unknown metadata size")?)
            .context("metadata overflow")?;
        ensure!(end <= bytes.len() as u64, "truncated metadata");
        result.push((id, &bytes[start as usize..end as usize]));
        cursor.set_position(end);
    }
    Ok(result)
}

fn track(bytes: &[u8]) -> Result<(u64, u32, u64)> {
    let mut audio = Vec::new();
    for (id, entry) in fields(bytes)? {
        if id != 0xae {
            continue;
        }
        let f = fields(entry)?;
        let get = |id| f.iter().find(|(key, _)| *key == id).map(|(_, v)| *v);
        if get(0x83).map(unsigned).transpose()? != Some(2) {
            continue;
        }
        ensure!(
            get(0x23314f).is_none() && get(0x537f).is_none(),
            "AAC track timestamp transform unqualified"
        );
        let number = unsigned(get(0xd7).context("missing track number")?)?;
        let codec = get(0x86).context("missing codec ID")?;
        let config = get(0x63a2).context("missing AAC configuration")?;
        ensure!(
            codec.starts_with(b"A_AAC") && config.len() >= 2,
            "unqualified AAC configuration"
        );
        let object = config[0] >> 3;
        let frequency = ((config[0] & 7) << 1) | (config[1] >> 7);
        let rates = [
            96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
        ];
        ensure!(
            object == 2 && (frequency as usize) < rates.len(),
            "only AAC-LC with indexed sample rate is qualified"
        );
        let width = if config[1] & 4 != 0 { 960 } else { 1024 };
        audio.push((number, rates[frequency as usize], width));
    }
    ensure!(audio.len() == 1, "AAC timeline requires one audio track");
    Ok(audio[0])
}

fn block(reader: &mut Reader, end: u64, track: u64, cluster: u64) -> Result<Option<u64>> {
    let number = vint(reader, false)?.context("unknown block track")?;
    if number != track {
        reader.skip_to(end)?;
        return Ok(None);
    }
    let mut info = [0; 3];
    reader.read_exact(&mut info)?;
    ensure!(
        reader.pos <= end && info[2] & 6 == 0,
        "laced AAC blocks are unqualified"
    );
    let relative = i16::from_be_bytes([info[0], info[1]]);
    let timestamp = i128::from(cluster) + i128::from(relative);
    ensure!(
        timestamp >= 0 && timestamp <= i128::from(u64::MAX),
        "invalid AAC block timestamp"
    );
    reader.skip_to(end)?;
    Ok(Some(timestamp as u64))
}

fn scan(path: &Path, delay: u64, cancel: &dyn Fn() -> bool) -> Result<Timeline> {
    let file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    let mut r = Reader {
        file: BufReader::with_capacity(256 * 1024, file),
        pos: 0,
    };
    let mut scale = 1_000_000u64;
    let mut spec = None;
    let mut timeline: Option<Timeline> = None;
    let mut count = 0usize;
    while r.pos < length {
        let (id, size) = header(&mut r)?;
        if id == 0x18538067 {
            let segment_end = size
                .and_then(|s| r.pos.checked_add(s))
                .unwrap_or(length)
                .min(length);
            while r.pos < segment_end {
                if cancel() {
                    bail!("AAC timeline indexing cancelled");
                }
                let (id, end) = r.element(segment_end)?;
                match id {
                    0x1549a966 => {
                        let info = r.read_metadata(end, 1024 * 1024)?;
                        for (key, data) in fields(&info)? {
                            if key == 0x2ad7b1 {
                                scale = unsigned(data)?;
                            }
                        }
                        ensure!(
                            scale > 0 && scale <= 1_000_000_000,
                            "unsupported timestamp scale"
                        );
                    }
                    0x1654ae6b => {
                        spec = Some(track(&r.read_metadata(end, 2 * 1024 * 1024)?)?);
                    }
                    0x1f43b675 => {
                        let (number, rate, width) = spec.context("cluster before AAC tracks")?;
                        let t = timeline.get_or_insert_with(|| Timeline {
                            rate,
                            width,
                            tick_ns: scale,
                            runs: Vec::new(),
                        });
                        let mut cluster = None;
                        while r.pos < end {
                            count += 1;
                            ensure!(
                                count <= MAX_BLOCKS,
                                "Matroska AAC index exceeds block limit"
                            );
                            if count % 4096 == 0 && cancel() {
                                bail!("AAC timeline indexing cancelled");
                            }
                            let (key, next) = r.element(end)?;
                            let stamp = match key {
                                0xe7 => {
                                    cluster = Some(r.number(next)?);
                                    None
                                }
                                0xa3 => block(
                                    &mut r,
                                    next,
                                    number,
                                    cluster.context("missing cluster timestamp")?,
                                )?,
                                0xa0 => {
                                    let mut stamp = None;
                                    let mut padding = false;
                                    while r.pos < next {
                                        let (field, field_end) = r.element(next)?;
                                        if field == 0xa1 {
                                            stamp = block(
                                                &mut r,
                                                field_end,
                                                number,
                                                cluster.context("missing cluster timestamp")?,
                                            )?;
                                        } else {
                                            if field == 0x75a2 {
                                                padding = true;
                                            }
                                            r.skip_to(field_end)?;
                                        }
                                    }
                                    ensure!(
                                        !padding || stamp.is_none(),
                                        "AAC discard padding is unqualified"
                                    );
                                    stamp
                                }
                                _ => {
                                    r.skip_to(next)?;
                                    None
                                }
                            };
                            if let Some(ticks) = stamp {
                                let raw =
                                    ticks.checked_mul(scale).context("AAC timestamp overflow")?;
                                let new_run = if let Some(run) = t.runs.last() {
                                    let expected = t.expected(run, run.blocks);
                                    let tolerance = scale + 1_000_000_000 / u64::from(rate);
                                    if raw.abs_diff(expected) <= tolerance {
                                        false
                                    } else {
                                        ensure!(
                                            raw > expected,
                                            "overlapping AAC timestamps are unqualified"
                                        );
                                        true
                                    }
                                } else {
                                    true
                                };
                                if new_run {
                                    ensure!(
                                        t.runs.len() < MAX_RUNS,
                                        "too many AAC discontinuities"
                                    );
                                    let sample = if t.runs.is_empty() {
                                        rounded_samples(raw, rate)
                                    } else {
                                        // Matroska demuxers express CodecDelay in timestamp ticks.
                                        let rounded_delay =
                                            ((delay + scale / 2) / scale).saturating_mul(scale);
                                        rounded_samples(raw.saturating_sub(rounded_delay), rate)
                                            .saturating_add(rounded_samples(delay, rate))
                                    };
                                    if let Some(previous) = t.runs.last() {
                                        ensure!(
                                            sample
                                                >= previous.source_sample.saturating_add(
                                                    previous.blocks.saturating_mul(width)
                                                ),
                                            "overlapping AAC sample runs are unqualified"
                                        );
                                    }
                                    t.runs.push(Run {
                                        raw_ns: raw,
                                        source_sample: sample,
                                        blocks: 0,
                                    });
                                }
                                t.runs.last_mut().unwrap().blocks += 1;
                            }
                        }
                    }
                    _ => r.skip_to(end)?,
                }
                ensure!(r.pos == end, "Matroska index element mismatch");
            }
            break;
        }
        let end = r
            .pos
            .checked_add(size.context("unknown EBML header size")?)
            .context("header overflow")?;
        ensure!(end <= length, "truncated EBML header");
        r.skip_to(end)?;
    }
    let t = timeline.context("no AAC blocks found")?;
    ensure!(!t.runs.is_empty(), "no AAC blocks found");
    Ok(t)
}

type CacheEntry = (PathBuf, u64, Option<SystemTime>, u64, Arc<Timeline>);
static CACHE: OnceLock<Mutex<VecDeque<CacheEntry>>> = OnceLock::new();

pub(super) fn get(path: &Path, delay: u64, cancel: &dyn Fn() -> bool) -> Result<Arc<Timeline>> {
    let meta = std::fs::metadata(path)?;
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok(), delay);
    let cache = CACHE.get_or_init(Default::default);
    {
        let mut entries = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("AAC index cache poisoned"))?;
        if let Some(i) = entries
            .iter()
            .position(|e| e.0 == key.0 && e.1 == key.1 && e.2 == key.2 && e.3 == key.3)
        {
            let entry = entries.remove(i).unwrap();
            let result = Arc::clone(&entry.4);
            entries.push_back(entry);
            return Ok(result);
        }
    }
    let began = std::time::Instant::now();
    let index = Arc::new(scan(path, delay, cancel)?);
    if std::env::var_os("OCTAVIUS_GST_TIMESTAMP_TRACE").is_some() {
        eprintln!(
            "gst-aac-index elapsed_ms={:.3} rate={} frame_samples={} runs={:?}",
            began.elapsed().as_secs_f64() * 1000.0,
            index.rate,
            index.width,
            index.runs.iter().take(32).collect::<Vec<_>>()
        );
    }
    let after = std::fs::metadata(path)?;
    ensure!(
        after.len() == key.1 && after.modified().ok() == key.2,
        "file changed while indexing"
    );
    let mut entries = cache
        .lock()
        .map_err(|_| anyhow::anyhow!("AAC index cache poisoned"))?;
    entries.push_back((key.0, key.1, key.2, key.3, Arc::clone(&index)));
    while entries.len() > 16 {
        entries.pop_front();
    }
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeks_use_the_post_gap_grid() {
        let timeline = Timeline {
            rate: 44_100,
            width: 1024,
            tick_ns: 1_000_000,
            runs: vec![
                Run {
                    raw_ns: 0,
                    source_sample: 0,
                    blocks: 2585,
                },
                Run {
                    raw_ns: 62_043_000_000,
                    source_sample: 2_736_106,
                    blocks: 100,
                },
            ],
        };
        assert_eq!(timeline.sample_at(62_043_000_000, 1024).unwrap(), 2_736_106);
        assert_eq!(timeline.sample_at(62_066_000_000, 1024).unwrap(), 2_737_130);
        assert!(timeline.sample_at(62_066_000_000, 512).is_err());
        assert_eq!(
            timeline.gap_covering(2_647_040),
            Some((2_647_040, 2_736_106))
        );
        assert_eq!(timeline.gap_covering(2_736_106), None);
    }
}
