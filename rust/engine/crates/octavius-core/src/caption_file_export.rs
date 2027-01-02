//! Plain-text subtitle sidecars. Styling and animation are intentionally
//! omitted from SRT/WebVTT; burned-in captions use the native renderer.
use crate::model::{ClipType, Project};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptionExportFormat {
    Srt,
    Vtt,
}

impl CaptionExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Vtt => "vtt",
        }
    }
}

fn timestamp(ms: u64, format: CaptionExportFormat) -> String {
    let separator = match format {
        CaptionExportFormat::Srt => ',',
        CaptionExportFormat::Vtt => '.',
    };
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        (ms / 60_000) % 60,
        (ms / 1_000) % 60,
        ms % 1_000
    )
}

/// Export selected caption clips, or every caption when no selection is given.
/// Timeline display times are used, so source trims never shift the sidecar.
pub fn serialize(
    project: &Project,
    format: CaptionExportFormat,
    ids: Option<&[String]>,
) -> Result<String, String> {
    if let Some(ids) = ids {
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        if unique.len() != ids.len() {
            return Err("Duplicate caption IDs".into());
        }
    }
    let mut clips: Vec<_> = match ids {
        Some(ids) => ids
            .iter()
            .map(|id| {
                project
                    .clips
                    .get(id)
                    .filter(|c| c.clip_type == ClipType::Caption)
                    .ok_or_else(|| format!("Caption clip not found: {id}"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        None => project
            .clips
            .values()
            .filter(|c| c.clip_type == ClipType::Caption)
            .collect(),
    };
    if clips.is_empty() {
        return Err("No captions to export".into());
    }
    if clips.len() > 10_000 {
        return Err("Too many captions to export".into());
    }
    clips.sort_by(|a, b| {
        a.display
            .from
            .total_cmp(&b.display.from)
            .then(a.display.to.total_cmp(&b.display.to))
            .then(a.id.cmp(&b.id))
    });
    let mut output = match format {
        CaptionExportFormat::Srt => String::new(),
        CaptionExportFormat::Vtt => "WEBVTT\n\n".into(),
    };
    for (index, clip) in clips.iter().enumerate() {
        let (start, end) = (clip.display.from, clip.display.to);
        if !start.is_finite()
            || !end.is_finite()
            || start < 0.0
            || end >= u64::MAX as f64
            || end.round() <= start.round()
        {
            return Err(format!("Invalid caption timing: {}", clip.id));
        }
        let text = clip
            .details
            .get("text")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("Missing caption text: {}", clip.id))?;
        // Blank lines delimit cues in both formats.
        let text = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if text.is_empty() {
            return Err(format!("Empty caption: {}", clip.id));
        }
        let text = match format {
            CaptionExportFormat::Srt => text,
            CaptionExportFormat::Vtt => text
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
        };
        if matches!(format, CaptionExportFormat::Srt) {
            output.push_str(&format!("{}\n", index + 1));
        }
        output.push_str(&format!(
            "{} --> {}\n{}\n\n",
            timestamp(start.round() as u64, format),
            timestamp(end.round() as u64, format),
            text
        ));
        if output.len() > 8_000_000 {
            return Err("Caption export exceeds the size limit".into());
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::create_empty_project;
    use serde_json::json;

    #[test]
    fn native_sidecar_import_roundtrip() {
        let mut source = create_empty_project("source");
        let mut clip = crate::reducer::text::make_text_clip("t", 1200.0, true);
        clip.id = "caption".into();
        clip.display.to = 2400.0;
        clip.details = json!({"text":"नमस्ते & <world> 🎬"});
        source.clips.insert(clip.id.clone(), clip);
        for format in [CaptionExportFormat::Srt, CaptionExportFormat::Vtt] {
            let content = serialize(&source, format, None).unwrap();
            let parsed = crate::caption_file_parse::parse(&content).unwrap();
            assert_eq!(parsed.cues[0].text, "नमस्ते & <world> 🎬");
            let request = serde_json::from_value(json!({
                "cues": parsed.cues, "offsetMs": 0, "trackId": null,
                "sourceName": "captions", "format": parsed.format, "fontSize": 32,
                "fontFamily": "Inter", "fontUrl": "", "scale": 1
            }))
            .unwrap();
            let mut dest = create_empty_project("destination");
            let plan = crate::caption_file_plan::plan(&dest, request).unwrap();
            let id = plan.clip_ids[0].clone();
            for command in plan.commands {
                assert!(crate::reducer::reduce(&mut dest, command));
            }
            let imported = &dest.clips[&id];
            assert_eq!(
                (imported.display.from, imported.display.to),
                (1200.0, 2400.0)
            );
            assert_eq!(imported.details["text"], "नमस्ते & <world> 🎬");
        }
    }

    #[test]
    fn sidecars_use_timeline_order_unicode_and_format_timestamps() {
        let mut p = create_empty_project("captions");
        for (id, start, text) in [("b", 2000.0, "مرحبا 🎬"), ("a", 1000.0, "A & <B>")] {
            let mut c = crate::reducer::text::make_text_clip("t", start, true);
            c.id = id.into();
            c.display.to = start + 750.0;
            c.details = json!({"text":text});
            p.clips.insert(id.into(), c);
        }
        let srt = serialize(&p, CaptionExportFormat::Srt, None).unwrap();
        assert!(srt.starts_with("1\n00:00:01,000 --> 00:00:01,750\nA & <B>"));
        assert!(srt.contains("مرحبا 🎬"));
        let vtt = serialize(&p, CaptionExportFormat::Vtt, None).unwrap();
        assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:01.750\nA &amp; &lt;B&gt;"));
        assert!(serialize(&p, CaptionExportFormat::Srt, Some(&["missing".into()])).is_err());
    }
}
