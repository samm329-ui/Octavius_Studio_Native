//! Parse SRT and WebVTT input before native placement planning.
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ParsedFile {
    pub format: &'static str,
    pub cues: Vec<ParsedCue>,
    pub warnings: Vec<String>,
}

fn timestamp(raw: &str) -> Option<u64> {
    let (clock, fraction) = raw.trim().rsplit_once(['.', ','])?;
    if !(1..=3).contains(&fraction.len()) || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let parts: Vec<_> = clock.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [m, s] => ("0", *m, *s),
        [h, m, s] => (*h, *m, *s),
        _ => return None,
    };
    if hours.is_empty()
        || hours.len() > 4
        || minutes.is_empty()
        || minutes.len() > 2
        || seconds.len() != 2
        || ![hours, minutes, seconds]
            .iter()
            .all(|s| s.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let (h, m, s) = (
        hours.parse::<u64>().ok()?,
        minutes.parse::<u64>().ok()?,
        seconds.parse::<u64>().ok()?,
    );
    if m >= 60 || s >= 60 {
        return None;
    }
    let ms = fraction.parse::<u64>().ok()? * 10u64.pow(3 - fraction.len() as u32);
    Some(((h * 60 + m) * 60 + s) * 1000 + ms)
}

// Decode WebVTT character references once, preserving unknown entities.
fn decode_vtt_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entities = [
            ("&amp;", '&'),
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&nbsp;", '\u{a0}'),
            ("&lrm;", '\u{200e}'),
            ("&rlm;", '\u{200f}'),
        ];
        if let Some((encoded, decoded)) = entities
            .iter()
            .find(|(encoded, _)| rest.starts_with(encoded))
        {
            out.push(*decoded);
            rest = &rest[encoded.len()..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(content: &str) -> Result<ParsedFile, String> {
    if content.len() > 16 * 1024 * 1024 {
        return Err("Caption file exceeds the 16 MB limit.".into());
    }
    let content = content
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let head = content.trim_start();
    let vtt = head
        .strip_prefix("WEBVTT")
        .is_some_and(|tail| tail.is_empty() || tail.starts_with(char::is_whitespace));
    if !vtt && !head.contains("-->") {
        return Ok(ParsedFile {
            format: "srt",
            cues: vec![],
            warnings: vec!["unrecognized caption file".into()],
        });
    }
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    for line in content.lines() {
        if line.is_empty() {
            if !block.is_empty() {
                blocks.push(std::mem::take(&mut block));
            }
        } else {
            // Recover missing SRT separators before a numeric cue index.
            if !vtt
                && line.contains("-->")
                && block.last().is_some_and(|p| {
                    !p.trim().is_empty() && p.trim().bytes().all(|c| c.is_ascii_digit())
                })
                && block.iter().any(|p| p.contains("-->"))
            {
                let id = block.pop().unwrap();
                blocks.push(std::mem::take(&mut block));
                block.push(id);
            }
            block.push(line);
        }
    }
    if !block.is_empty() {
        blocks.push(block);
    }
    let mut result = ParsedFile {
        format: if vtt { "vtt" } else { "srt" },
        cues: vec![],
        warnings: vec![],
    };
    for (index, lines) in blocks.iter().enumerate() {
        let first = lines[0].trim();
        if vtt
            && ["WEBVTT", "NOTE", "STYLE", "REGION"]
                .iter()
                .any(|prefix| first.starts_with(prefix))
        {
            continue;
        }
        let Some(at) = lines.iter().position(|line| line.contains("-->")) else {
            result
                .warnings
                .push(format!("block {}: no timing line, skipped", index + 1));
            continue;
        };
        let (start, end) = lines[at].split_once("-->").unwrap();
        let mut end_parts = end.split_whitespace();
        let start = timestamp(start);
        let end = end_parts.next().and_then(timestamp);
        let (Some(start_ms), Some(mut end_ms)) = (start, end) else {
            result
                .warnings
                .push(format!("block {}: invalid timestamp, skipped", index + 1));
            continue;
        };
        if end_ms <= start_ms {
            result.warnings.push(format!(
                "block {}: end <= start, clamped to 1 ms",
                index + 1
            ));
            end_ms = start_ms + 1;
        }
        let id = at
            .checked_sub(1)
            .map(|i| lines[i].trim().to_owned())
            .filter(|s| !s.is_empty());
        let settings = end_parts.collect::<Vec<_>>().join(" ");
        let text = lines[at + 1..].join("\n");
        let text = if vtt {
            decode_vtt_entities(&text)
        } else {
            text
        };
        result.cues.push(ParsedCue {
            start_ms,
            end_ms,
            text,
            id,
            settings: (!settings.is_empty()).then_some(settings),
        });
        if result.cues.len() > 10_000 {
            return Err("Caption import exceeds the cue limit.".into());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtt_character_references_decode_once() {
        let file = parse("WEBVTT\n\n00:01.000 --> 00:02.000\nA &amp; &lt;B&gt; &amp;lt; &unknown;")
            .unwrap();
        assert_eq!(file.cues[0].text, "A & <B> &lt; &unknown;");
    }

    #[test]
    fn srt_recovers_separators_and_unicode() {
        let file = parse("\u{feff}1\r\n00:00:01,2 --> 00:00:02,345\r\nनमस्ते 🎬\r\n2\r\n00:00:03,000 --> 00:00:03,000\r\nمرحبا").unwrap();
        assert_eq!(file.cues.len(), 2);
        assert_eq!((file.cues[0].start_ms, file.cues[0].end_ms), (1200, 2345));
        assert_eq!(file.cues[0].text, "नमस्ते 🎬");
        assert_eq!(file.cues[1].end_ms, 3001);
        assert_eq!(file.warnings.len(), 1);
    }

    #[test]
    fn vtt_preserves_settings_and_skips_metadata() {
        let file = parse("WEBVTT\n\nNOTE comment\nignored\n\nhello\n00:01.000 --> 00:02.000 align:start\n日本語\nsecond line\n\ninvalid --> 00:99.000\nbad").unwrap();
        assert_eq!(file.format, "vtt");
        assert_eq!(file.cues.len(), 1);
        assert_eq!(file.cues[0].id.as_deref(), Some("hello"));
        assert_eq!(file.cues[0].settings.as_deref(), Some("align:start"));
        assert_eq!(file.cues[0].text, "日本語\nsecond line");
        assert_eq!(file.warnings.len(), 1);
    }
}
