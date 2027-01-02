//! Structural text edits. Plan against a clone and publish only after all
//! indexed formatting and timing references can be preserved.
use crate::model::{ClipType, Project};
use serde_json::{json, Value};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

const WORD_MAPS: &[&str] = &[
    "wordColors",
    "wordWeights",
    "wordFontFamilies",
    "wordFontStyles",
    "wordDecorations",
    "wordSizes",
    "wordLetterSpacings",
    "wordWordSpacings",
    "wordOpacities",
    "wordTextTransforms",
    "wordTextAligns",
    "wordGradients",
    "wordXs",
    "wordYs",
    "wordRotations",
    "wordScales",
    "wordBackgrounds",
    "wordShadows",
    "wordGlows",
    "wordStrokes",
    "wordOutlines",
    "wordEffects",
    "wordBoxes",
    "wordTransformMap",
    "wordShadowsMap",
    "wordGlowsMap",
    "wordStrokesMap",
    "wordOutlinesMap",
];

pub(crate) fn tokens(text: &str) -> Vec<String> {
    // Keep the existing whitespace-token convention for spaced text. Unicode
    // word boundaries handle scripts commonly written without spaces.
    let no_space_script = text.chars().any(|c| {
        matches!(c as u32,
        0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af | 0x0e00..=0x0e7f)
    });
    if !no_space_script {
        return text.split_whitespace().map(str::to_owned).collect();
    }
    text.split_word_bounds()
        .filter(|part| !part.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn replace_clip_text(project: &mut Project, clip_id: &str, text: &str) -> bool {
    let Some(clip) = project.clips.get(clip_id) else {
        return false;
    };
    if !matches!(clip.clip_type, ClipType::Text | ClipType::Caption) || text.len() > 65536 {
        return false;
    }
    let Some(mut details) = clip.details.as_object().cloned() else {
        return false;
    };
    if details.get("text").and_then(Value::as_str) == Some(text) {
        return false;
    }
    let old = details
        .get("words")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let next = tokens(text);
    if old.len() > 1024 || next.len() > 1024 {
        return false;
    }
    let Some(old_text): Option<Vec<&str>> = old
        .iter()
        .map(|w| w.get("word").and_then(Value::as_str))
        .collect()
    else {
        return false;
    };

    // Repeated tokens whose occurrence count changes can be ambiguous.
    // Reject rather than assigning authored styles to an arbitrary occurrence.
    for word in &old_text {
        let old_count = old_text.iter().filter(|w| *w == word).count();
        let new_count = next.iter().filter(|w| w.as_str() == *word).count();
        if old_count > 1 && new_count > 0 && old_count != new_count {
            return false;
        }
    }
    let mut lcs = vec![vec![0u16; next.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..next.len()).rev() {
            lcs[i][j] = if old_text[i] == next[j] {
                1 + lcs[i + 1][j + 1]
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut mapping = HashMap::<usize, usize>::new();
    while i < old.len() && j < next.len() {
        if old_text[i] == next[j] {
            mapping.insert(i, j);
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    // A single replacement between matched anchors retains its identity.
    let mut anchors: Vec<_> = mapping
        .iter()
        .map(|(&a, &b)| (a as isize, b as isize))
        .collect();
    anchors.sort_unstable();
    anchors.insert(0, (-1, -1));
    anchors.push((old.len() as isize, next.len() as isize));
    for pair in anchors.windows(2) {
        let ((a, b), (c, d)) = (pair[0], pair[1]);
        if c - a == 2 && d - b == 2 {
            let old_index = (a + 1) as usize;
            let new_index = (b + 1) as usize;
            // One-to-one replacements, including punctuation changes.
            mapping.insert(old_index, new_index);
        }
    }

    for &key in WORD_MAPS {
        let Some(map) = details.get(key).and_then(Value::as_object) else {
            continue;
        };
        let mut remapped = serde_json::Map::new();
        for (index, value) in map {
            let Ok(index) = index.parse::<usize>() else {
                return false;
            };
            let Some(&new_index) = mapping.get(&index) else {
                return false;
            };
            remapped.insert(new_index.to_string(), value.clone());
        }
        details.insert(key.into(), Value::Object(remapped));
    }
    if let Some(indices) = details.get("animatedWordIndices").and_then(Value::as_array) {
        let mut remapped = Vec::new();
        for index in indices {
            let Some(old_index) = index.as_u64().and_then(|n| usize::try_from(n).ok()) else {
                return false;
            };
            let Some(&new_index) = mapping.get(&old_index) else {
                return false;
            };
            remapped.push(json!(new_index));
        }
        details.insert("animatedWordIndices".into(), Value::Array(remapped));
    }
    // Word-specific keyframe tracks may encode indices in property names.
    // Refuse index-changing edits until those targets can be remapped.
    if mapping.iter().any(|(a, b)| a != b) || mapping.len() != old.len() {
        if project
            .keyframes_by_clip
            .get(clip_id)
            .and_then(Value::as_object)
            .is_some_and(|tracks| tracks.keys().any(|key| key.to_lowercase().contains("word")))
        {
            return false;
        }
    }
    let mut words = vec![Value::Null; next.len()];
    for (&old_index, &new_index) in &mapping {
        let mut word = old[old_index].clone();
        let Some(obj) = word.as_object_mut() else {
            return false;
        };
        obj.insert("word".into(), json!(next[new_index]));
        words[new_index] = word;
    }
    // Do not discard authored word metadata when a word is removed.
    for (index, word) in old.iter().enumerate() {
        if !mapping.contains_key(&index)
            && word.as_object().is_some_and(|obj| {
                obj.keys()
                    .any(|k| !matches!(k.as_str(), "word" | "start" | "end" | "spacesBefore"))
            })
        {
            return false;
        }
    }
    let (from, to) = (clip.display.from, clip.display.to);
    if !from.is_finite() || !to.is_finite() || to <= from {
        return false;
    }
    let mut pos = 0;
    while pos < words.len() {
        if !words[pos].is_null() {
            pos += 1;
            continue;
        }
        let start_index = pos;
        while pos < words.len() && words[pos].is_null() {
            pos += 1;
        }
        let start = if start_index == 0 {
            from
        } else {
            let Some(t) = words[start_index - 1].get("end").and_then(Value::as_f64) else {
                return false;
            };
            t
        };
        let end = if pos == words.len() {
            to
        } else {
            let Some(t) = words[pos].get("start").and_then(Value::as_f64) else {
                return false;
            };
            t
        };
        if !start.is_finite() || !end.is_finite() || end <= start {
            return false;
        }
        let count = (pos - start_index) as f64;
        for k in start_index..pos {
            let a = start + (end - start) * (k - start_index) as f64 / count;
            let b = start + (end - start) * (k - start_index + 1) as f64 / count;
            words[k] = json!({"word": next[k], "start": a, "end": b});
        }
    }
    let mut breaks = Vec::new();
    let mut count = 0;
    for line in text.split('\n').take(text.matches('\n').count()) {
        count += tokens(line).len();
        if count > 0 {
            breaks.push(count);
        }
    }
    details.insert("text".into(), json!(text));
    details.insert("words".into(), Value::Array(words));
    details.insert("lineBreaks".into(), json!(breaks));
    // Durable dirty marker: caption regeneration must never overwrite text
    // the user has edited, even if words re-tokenize to the same string.
    details.insert("manuallyEdited".into(), Value::Bool(true));
    project.clips.get_mut(clip_id).unwrap().details = Value::Object(details);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::create_empty_project;

    fn project() -> Project {
        let mut p = create_empty_project("text");
        let mut clip = crate::reducer::text::make_text_clip("t", 0.0, true);
        clip.id = "c".into();
        clip.details = json!({
            "text":"hello world",
            "words":[{"word":"hello","start":0,"end":1000},
                     {"word":"world","start":2000,"end":3000}],
            "wordColors":{"1":"#ff0000"}, "animatedWordIndices":[1]
        });
        p.clips.insert("c".into(), clip);
        p
    }

    #[test]
    fn insertion_remaps_styles_and_preserves_timing() {
        let mut p = project();
        assert!(replace_clip_text(&mut p, "c", "hello new world"));
        let d = &p.clips["c"].details;
        assert_eq!(d["words"][2]["start"], 2000);
        assert_eq!(d["wordColors"]["2"], "#ff0000");
        assert_eq!(d["animatedWordIndices"], json!([2]));
        assert_eq!(d["words"][1]["start"], 1000.0);
    }

    #[test]
    fn punctuation_preserves_word_identity_and_deletion_rejects_authored_style() {
        let mut p = project();
        assert!(replace_clip_text(&mut p, "c", "hello world!"));
        assert_eq!(p.clips["c"].details["wordColors"]["1"], "#ff0000");
        let before = p.clone();
        assert!(!replace_clip_text(&mut p, "c", "hello"));
        assert_eq!(p, before);
    }

    #[test]
    fn unicode_clusters_and_duplicate_ambiguity() {
        let mut p = project();
        assert!(replace_clip_text(&mut p, "c", "hello 👩‍👩‍👧‍👦 world"));
        assert_eq!(p.clips["c"].details["words"][1]["word"], "👩‍👩‍👧‍👦");
        p.clips.get_mut("c").unwrap().details = json!({
            "text":"go go", "words":[{"word":"go","start":0,"end":100},
                {"word":"go","start":100,"end":200}], "wordColors":{"1":"red"}
        });
        let before = p.clone();
        assert!(!replace_clip_text(&mut p, "c", "go"));
        assert_eq!(p, before);
    }
}
