//! Language registry and Unicode-block fallback detection.

use crate::types::Language;

/// One selectable Whisper language. This is the complete language set exposed
/// by the whisper.cpp models used by the desktop app (large-v3 and small).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WhisperLanguage {
    pub code: &'static str,
    pub name: &'static str,
}

pub const SUPPORTED_LANGUAGES: &[WhisperLanguage] = &[
    WhisperLanguage { code: "af", name: "Afrikaans" },
    WhisperLanguage { code: "am", name: "Amharic" },
    WhisperLanguage { code: "ar", name: "Arabic" },
    WhisperLanguage { code: "as", name: "Assamese" },
    WhisperLanguage { code: "az", name: "Azerbaijani" },
    WhisperLanguage { code: "ba", name: "Bashkir" },
    WhisperLanguage { code: "be", name: "Belarusian" },
    WhisperLanguage { code: "bg", name: "Bulgarian" },
    WhisperLanguage { code: "bn", name: "Bengali" },
    WhisperLanguage { code: "bo", name: "Tibetan" },
    WhisperLanguage { code: "br", name: "Breton" },
    WhisperLanguage { code: "bs", name: "Bosnian" },
    WhisperLanguage { code: "ca", name: "Catalan" },
    WhisperLanguage { code: "cs", name: "Czech" },
    WhisperLanguage { code: "cy", name: "Welsh" },
    WhisperLanguage { code: "da", name: "Danish" },
    WhisperLanguage { code: "de", name: "German" },
    WhisperLanguage { code: "el", name: "Greek" },
    WhisperLanguage { code: "en", name: "English" },
    WhisperLanguage { code: "es", name: "Spanish" },
    WhisperLanguage { code: "et", name: "Estonian" },
    WhisperLanguage { code: "eu", name: "Basque" },
    WhisperLanguage { code: "fa", name: "Persian" },
    WhisperLanguage { code: "fi", name: "Finnish" },
    WhisperLanguage { code: "fo", name: "Faroese" },
    WhisperLanguage { code: "fr", name: "French" },
    WhisperLanguage { code: "gl", name: "Galician" },
    WhisperLanguage { code: "gu", name: "Gujarati" },
    WhisperLanguage { code: "ha", name: "Hausa" },
    WhisperLanguage { code: "haw", name: "Hawaiian" },
    WhisperLanguage { code: "he", name: "Hebrew" },
    WhisperLanguage { code: "hi", name: "Hindi" },
    WhisperLanguage { code: "hr", name: "Croatian" },
    WhisperLanguage { code: "ht", name: "Haitian Creole" },
    WhisperLanguage { code: "hu", name: "Hungarian" },
    WhisperLanguage { code: "hy", name: "Armenian" },
    WhisperLanguage { code: "id", name: "Indonesian" },
    WhisperLanguage { code: "is", name: "Icelandic" },
    WhisperLanguage { code: "it", name: "Italian" },
    WhisperLanguage { code: "ja", name: "Japanese" },
    WhisperLanguage { code: "jw", name: "Javanese" },
    WhisperLanguage { code: "ka", name: "Georgian" },
    WhisperLanguage { code: "kk", name: "Kazakh" },
    WhisperLanguage { code: "km", name: "Khmer" },
    WhisperLanguage { code: "kn", name: "Kannada" },
    WhisperLanguage { code: "ko", name: "Korean" },
    WhisperLanguage { code: "la", name: "Latin" },
    WhisperLanguage { code: "lb", name: "Luxembourgish" },
    WhisperLanguage { code: "ln", name: "Lingala" },
    WhisperLanguage { code: "lo", name: "Lao" },
    WhisperLanguage { code: "lt", name: "Lithuanian" },
    WhisperLanguage { code: "lv", name: "Latvian" },
    WhisperLanguage { code: "mg", name: "Malagasy" },
    WhisperLanguage { code: "mi", name: "Maori" },
    WhisperLanguage { code: "mk", name: "Macedonian" },
    WhisperLanguage { code: "ml", name: "Malayalam" },
    WhisperLanguage { code: "mn", name: "Mongolian" },
    WhisperLanguage { code: "mr", name: "Marathi" },
    WhisperLanguage { code: "ms", name: "Malay" },
    WhisperLanguage { code: "mt", name: "Maltese" },
    WhisperLanguage { code: "my", name: "Myanmar" },
    WhisperLanguage { code: "ne", name: "Nepali" },
    WhisperLanguage { code: "nl", name: "Dutch" },
    WhisperLanguage { code: "nn", name: "Nynorsk" },
    WhisperLanguage { code: "no", name: "Norwegian" },
    WhisperLanguage { code: "oc", name: "Occitan" },
    WhisperLanguage { code: "pa", name: "Punjabi" },
    WhisperLanguage { code: "pl", name: "Polish" },
    WhisperLanguage { code: "ps", name: "Pashto" },
    WhisperLanguage { code: "pt", name: "Portuguese" },
    WhisperLanguage { code: "ro", name: "Romanian" },
    WhisperLanguage { code: "ru", name: "Russian" },
    WhisperLanguage { code: "sa", name: "Sanskrit" },
    WhisperLanguage { code: "sd", name: "Sindhi" },
    WhisperLanguage { code: "si", name: "Sinhala" },
    WhisperLanguage { code: "sk", name: "Slovak" },
    WhisperLanguage { code: "sl", name: "Slovenian" },
    WhisperLanguage { code: "sn", name: "Shona" },
    WhisperLanguage { code: "so", name: "Somali" },
    WhisperLanguage { code: "sq", name: "Albanian" },
    WhisperLanguage { code: "sr", name: "Serbian" },
    WhisperLanguage { code: "su", name: "Sundanese" },
    WhisperLanguage { code: "sv", name: "Swedish" },
    WhisperLanguage { code: "sw", name: "Swahili" },
    WhisperLanguage { code: "ta", name: "Tamil" },
    WhisperLanguage { code: "te", name: "Telugu" },
    WhisperLanguage { code: "tg", name: "Tajik" },
    WhisperLanguage { code: "th", name: "Thai" },
    WhisperLanguage { code: "tk", name: "Turkmen" },
    WhisperLanguage { code: "tl", name: "Tagalog" },
    WhisperLanguage { code: "tr", name: "Turkish" },
    WhisperLanguage { code: "tt", name: "Tatar" },
    WhisperLanguage { code: "uk", name: "Ukrainian" },
    WhisperLanguage { code: "ur", name: "Urdu" },
    WhisperLanguage { code: "uz", name: "Uzbek" },
    WhisperLanguage { code: "vi", name: "Vietnamese" },
    WhisperLanguage { code: "yi", name: "Yiddish" },
    WhisperLanguage { code: "yo", name: "Yoruba" },
    WhisperLanguage { code: "zh", name: "Chinese" },
];

/// Validate a requested language code at the engine boundary.
pub fn is_supported_language(code: &str) -> bool {
    SUPPORTED_LANGUAGES.iter().any(|l| l.code == code)
}

pub fn whisper_language_name(code: &str) -> Option<&'static str> {
    SUPPORTED_LANGUAGES.iter().find(|l| l.code == code).map(|l| l.name)
}

/// Map a detected code to the legacy prompt language. Unknown codes stay
/// English for prompt construction while the code itself remains authoritative.
pub fn legacy_language(code: &str) -> Language {
    match code {
        "hi" => Language::Hi,
        "bn" => Language::Bn,
        "en" => Language::En,
        _ => Language::En,
    }
}

pub fn is_english(token: &str) -> bool {
    token.chars().all(|c| (c as u32) < 128)
}

pub fn is_hindi(token: &str) -> bool {
    token.chars().any(|c| (0x0900..=0x097F).contains(&(c as u32)))
}

pub fn is_bengali(token: &str) -> bool {
    token.chars().any(|c| (0x0980..=0x09FF).contains(&(c as u32)))
}

pub fn detect_language(tokens: &[String]) -> Language {
    if tokens.is_empty() {
        return Language::En;
    }
    let en = tokens.iter().filter(|t| is_english(t)).count();
    let hi = tokens.iter().filter(|t| is_hindi(t)).count();
    let bn = tokens.iter().filter(|t| is_bengali(t)).count();
    let len = tokens.len();

    if en > 0 && hi > 0 && (en as f64 / len as f64) > 0.1 && (hi as f64 / len as f64) > 0.1 {
        return Language::Hinglish;
    }

    // Source tie order: english > hindi > bengali (list order of `max`).
    let counts = [
        (Language::En, en),
        (Language::Hi, hi),
        (Language::Bn, bn),
    ];
    let mut best = counts[0];
    for c in counts.iter().skip(1) {
        if c.1 > best.1 { best = *c; }
    }
    best.0
}

pub fn detect_language_majority(chunks_tokens: &[Vec<String>]) -> Language {
    if chunks_tokens.is_empty() { return Language::En; }
    let mut order: Vec<Language> = Vec::new();
    let mut counts: Vec<(Language, usize)> = Vec::new();
    for tokens in chunks_tokens.iter().filter(|t| !t.is_empty()) {
        let lang = detect_language(tokens);
        if let Some(e) = counts.iter_mut().find(|e| e.0 == lang) {
            e.1 += 1;
        } else {
            order.push(lang);
            counts.push((lang, 1));
        }
    }
    if order.is_empty() { return Language::En; }
    let mut best = (order[0], counts[0].1);
    for (lang, n) in &counts {
        if *n > best.1 { best = (*lang, *n); }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn t006_lang_ascii() {
        assert!(is_english("hello"));
        assert_eq!(detect_language(&ts(&["hello", "world"])), Language::En);
        assert!(is_english(""));
    }

    #[test]
    fn t007_lang_devanagari() {
        assert!(is_hindi("नमस्ते"));
        assert_eq!(detect_language(&ts(&["नमस्ते", "दोस्त"])), Language::Hi);
    }

    #[test]
    fn t008_lang_bengali() {
        assert!(is_bengali("নমস্কার"));
        assert_eq!(detect_language(&ts(&["নমস্কার"])), Language::Bn);
    }

    #[test]
    fn t009_lang_hinglish_ratio() {
        assert_eq!(detect_language(&ts(&["hello", "नमस्ते"])), Language::Hinglish);
    }

    #[test]
    fn t010_lang_tie_priority() {
        assert_eq!(detect_language(&ts(&["ब", "ব"])), Language::Hi);
        assert_eq!(detect_language(&ts(&["a", "ব"])), Language::En);
    }

    #[test]
    fn t011_lang_empty() {
        assert_eq!(detect_language(&[]), Language::En);
    }

    #[test]
    fn t012_lang_majority() {
        assert_eq!(detect_language_majority(&[]), Language::En);
        let data = vec![ts(&["a", "ब"]), ts(&["a", "ब"]), ts(&["নমস্কার"])];
        assert_eq!(detect_language_majority(&data), Language::Hinglish);
    }

    #[test]
    fn t153_parity_language_detection() {
        assert_eq!(detect_language(&ts(&["margin", "क्या", "hai"])), Language::Hinglish);
    }
}
