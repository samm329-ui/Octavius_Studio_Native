//! Native caption placement and word fitting.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceMapping {
    pub trim_from_ms: f64,
    pub trim_to_ms: Option<f64>,
    pub speed_factor: f64,
    pub reverse: Option<bool>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputWord {
    pub text: String,
    pub start_ms: f64,
    pub end_ms: f64,
    pub bold: Option<bool>,
    pub alignment: Option<String>,
    pub timing_confidence: Option<f64>,
    pub speaker: Option<i64>,
    pub speaker_overlap: Option<bool>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Layer {
    pub words: Vec<InputWord>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionPlanRequest {
    pub layers: Vec<Layer>,
    pub words_per_line: usize,
    pub timeline_offset_ms: f64,
    pub source_mapping: Option<SourceMapping>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub word: String,
    pub start_ms: f64,
    pub end_ms: f64,
    pub is_power: bool,
    pub is_keyword: bool,
    pub alignment: Option<String>,
    pub timing_confidence: Option<f64>,
    pub speaker: Option<i64>,
    pub speaker_overlap: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct Caption {
    pub id: String,
    pub from: f64,
    pub to: f64,
    pub text: String,
    pub words: Vec<Word>,
}
#[derive(Debug, Clone)]
pub struct Range {
    pub from: f64,
    pub to: f64,
    pub shift: f64,
    pub min_duration: f64,
}
pub fn resolve_ranges(input: &[(f64, f64, f64)], gap: f64) -> Vec<Range> {
    let mut out: Vec<Range> = Vec::new();
    for &(a, b, min) in input {
        let (mut from, mut to) = ((a + 0.5).floor(), (b + 0.5).floor());
        let min = min.round().max(1.0);
        if to < from {
            std::mem::swap(&mut from, &mut to);
        }
        to = to.max(from + min);
        let mut shift = 0.0;
        if let Some(prev) = out.last_mut() {
            if from < prev.to + gap {
                let end = from - gap;
                if prev.from < from && end >= prev.from + prev.min_duration {
                    prev.to = end;
                } else {
                    shift = prev.to + gap - from;
                    from += shift;
                    to += shift;
                }
            }
        }
        out.push(Range {
            from,
            to,
            shift,
            min_duration: min,
        });
    }
    out
}
pub fn plan(req: CaptionPlanRequest) -> Result<Vec<Caption>, String> {
    if !req.timeline_offset_ms.is_finite() {
        return Err("Invalid caption timeline offset".into());
    }
    if let Some(m) = &req.source_mapping {
        if !m.trim_from_ms.is_finite()
            || !m.speed_factor.is_finite()
            || m.speed_factor <= 0.0
            || m.trim_to_ms
                .is_some_and(|t| !t.is_finite() || t <= m.trim_from_ms)
        {
            return Err("Invalid caption source mapping".into());
        }
    }
    let map = |t: f64| match &req.source_mapping {
        Some(m) if m.reverse == Some(true) && m.trim_to_ms.is_some() => {
            req.timeline_offset_ms + (m.trim_to_ms.unwrap() - t) / m.speed_factor
        }
        Some(m) => req.timeline_offset_ms + (t - m.trim_from_ms) / m.speed_factor,
        None => req.timeline_offset_ms + t,
    };
    let mut lines: Vec<Vec<Word>> = Vec::new();
    let limit = req.words_per_line.clamp(1, 8);
    for layer in req.layers {
        let mut words = Vec::new();
        for w in layer.words {
            if w.text.trim().is_empty() || !w.start_ms.is_finite() || !w.end_ms.is_finite() {
                continue;
            }
            if let Some(m) = &req.source_mapping {
                if let Some(end) = m.trim_to_ms {
                    if w.start_ms < m.trim_from_ms || w.end_ms > end {
                        continue;
                    }
                }
            }
            let (mut a, mut b) = (map(w.start_ms), map(w.end_ms));
            if b < a {
                std::mem::swap(&mut a, &mut b);
            }
            b = b.max(a + 1.0);
            words.push(Word {
                word: w.text,
                start_ms: a,
                end_ms: b,
                is_power: w.bold.unwrap_or(false),
                is_keyword: w.bold.unwrap_or(false),
                alignment: w.alignment,
                timing_confidence: w.timing_confidence,
                speaker: w.speaker,
                speaker_overlap: w.speaker_overlap.unwrap_or(false),
            });
        }
        words.sort_by(|a, b| {
            a.start_ms
                .total_cmp(&b.start_ms)
                .then(a.end_ms.total_cmp(&b.end_ms))
        });
        let mut line: Vec<Word> = Vec::new();
        for word in words {
            if !line.is_empty()
                && (line.len() >= limit || word.start_ms - line.last().unwrap().end_ms >= 500.0)
            {
                lines.push(std::mem::take(&mut line));
            }
            line.push(word);
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines.sort_by(|a, b| {
        a[0].start_ms
            .total_cmp(&b[0].start_ms)
            .then(a[0].end_ms.total_cmp(&b[0].end_ms))
    });
    let ranges: Vec<_> = lines
        .iter()
        .map(|line| {
            (
                line.iter()
                    .map(|w| w.start_ms)
                    .fold(f64::INFINITY, f64::min),
                line.iter()
                    .map(|w| w.end_ms)
                    .fold(f64::NEG_INFINITY, f64::max),
                120.0_f64.max(line.len() as f64 * 20.0),
            )
        })
        .collect();
    let ranges = resolve_ranges(&ranges, 20.0);
    let mut out = Vec::new();
    let mut previous = f64::NEG_INFINITY;
    for (line, range) in lines.into_iter().zip(ranges) {
        let mut cursor = range.from.max(previous + 1.0);
        let mut words = Vec::new();
        for mut w in line {
            let mut start = (w.start_ms + range.shift).max(cursor).round();
            let end = (w.end_ms + range.shift)
                .max(start + 20.0)
                .round()
                .min(range.to);
            if start >= end {
                start = cursor.max(end - 20.0);
            }
            if start >= end || start >= range.to {
                continue;
            }
            w.start_ms = start;
            w.end_ms = end;
            cursor = end + 1.0;
            words.push(w);
        }
        if words.is_empty() {
            continue;
        }
        let text = words
            .iter()
            .map(|w| w.word.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        out.push(Caption {
            id: uuid::Uuid::new_v4().to_string(),
            from: range.from,
            to: range.to,
            text,
            words,
        });
        previous = range.to;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(layers: serde_json::Value, limit: usize, offset: f64) -> CaptionPlanRequest {
        serde_json::from_value(json!({
            "layers": layers, "wordsPerLine": limit, "timelineOffsetMs": offset
        }))
        .unwrap()
    }
    fn layer(words: &[(&str, i32, i32)]) -> serde_json::Value {
        json!({"words": words.iter().map(|(text, start, end)|
            json!({"text":text,"startMs":start,"endMs":end})).collect::<Vec<_>>()})
    }
    fn check(clips: &[Caption]) {
        for pair in clips.windows(2) {
            assert!(pair[0].to < pair[1].from);
        }
        for c in clips {
            assert!(c.to > c.from);
            for w in &c.words {
                assert!(w.start_ms >= c.from && w.end_ms <= c.to && w.end_ms > w.start_ms);
            }
            for pair in c.words.windows(2) {
                assert!(pair[0].end_ms < pair[1].start_ms);
            }
        }
    }
    #[test]
    fn preserves_layers_silence_and_word_limit() {
        let clips = plan(request(
            json!([
                layer(&[
                    ("Hello", 0, 300),
                    ("there", 300, 500),
                    ("World", 3000, 3300)
                ]),
                layer(&[("a", 4000, 4100), ("b", 4100, 4200), ("c", 4200, 4300)])
            ]),
            2,
            10000.0,
        ))
        .unwrap();
        assert_eq!(
            clips.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            vec!["Hello there", "World", "a b", "c"]
        );
        assert_eq!(clips[0].from, 10000.0);
        check(&clips);
    }
    #[test]
    fn overlapping_and_out_of_order_words_are_fitted() {
        let clips = plan(request(
            json!([
                layer(&[("late", 500, 700), ("early", 100, 300), ("zero", 700, 700)]),
                layer(&[("overlap", 650, 900), ("tail", 900, 1200)])
            ]),
            3,
            0.0,
        ))
        .unwrap();
        assert!(!clips.is_empty());
        check(&clips);
    }
    #[test]
    fn maps_trim_speed_and_reverse() {
        let mut req = request(
            json!([layer(&[
                ("before", 0, 500),
                ("inside", 2000, 3000),
                ("after", 6000, 7000)
            ])]),
            3,
            10000.0,
        );
        req.source_mapping = Some(SourceMapping {
            trim_from_ms: 1000.0,
            trim_to_ms: Some(5000.0),
            speed_factor: 2.0,
            reverse: Some(false),
        });
        let clips = plan(req.clone()).unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!((clips[0].from, clips[0].to), (10500.0, 11000.0));
        req.source_mapping.as_mut().unwrap().reverse = Some(true);
        let clips = plan(req).unwrap();
        assert_eq!((clips[0].from, clips[0].to), (11000.0, 11500.0));
        check(&clips);
    }
    #[test]
    fn rejects_invalid_mapping_and_resolves_overlaps() {
        let mut req = request(json!([]), 3, 0.0);
        req.timeline_offset_ms = f64::NAN;
        assert!(plan(req).is_err());
        let ranges = resolve_ranges(&[(0.0, 1000.0, 120.0), (990.0, 2000.0, 120.0)], 20.0);
        assert_eq!(ranges[0].to, 970.0);
        let ranges = resolve_ranges(&[(0.0, 100.0, 120.0), (50.0, 300.0, 120.0)], 20.0);
        assert!(ranges[1].from > ranges[0].to && ranges[1].shift > 0.0);
    }
}
