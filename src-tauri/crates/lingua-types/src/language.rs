use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Language {
    /// LINGUA code. Providers map it to their own code.
    pub code: &'static str,
    pub name: &'static str,
    pub native_name: &'static str,
    /// ISO 3166 country used for the flag icon, when one country is a fair choice.
    pub flag: Option<&'static str>,
    pub rtl: bool,
}

const fn lang(
    code: &'static str,
    name: &'static str,
    native_name: &'static str,
    flag: Option<&'static str>,
) -> Language {
    Language { code, name, native_name, flag, rtl: false }
}

const fn rtl(
    code: &'static str,
    name: &'static str,
    native_name: &'static str,
    flag: Option<&'static str>,
) -> Language {
    Language { code, name, native_name, flag, rtl: true }
}

/// Every language LINGUA knows. The first 17 are the guaranteed set, the rest
/// depend on the selected provider.
pub const LANGUAGES: &[Language] = &[
    lang("vi", "Vietnamese", "Tiếng Việt", Some("VN")),
    lang("en", "English", "English", Some("US")),
    lang("zh-Hans", "Chinese (Simplified)", "简体中文", Some("CN")),
    lang("zh-Hant", "Chinese (Traditional)", "繁體中文", Some("TW")),
    lang("ja", "Japanese", "日本語", Some("JP")),
    lang("ko", "Korean", "한국어", Some("KR")),
    lang("th", "Thai", "ไทย", Some("TH")),
    lang("fr", "French", "Français", Some("FR")),
    lang("de", "German", "Deutsch", Some("DE")),
    lang("es", "Spanish", "Español", Some("ES")),
    lang("pt", "Portuguese", "Português", Some("BR")),
    lang("it", "Italian", "Italiano", Some("IT")),
    lang("ru", "Russian", "Русский", Some("RU")),
    rtl("ar", "Arabic", "العربية", Some("SA")),
    lang("hi", "Hindi", "हिन्दी", Some("IN")),
    lang("id", "Indonesian", "Bahasa Indonesia", Some("ID")),
    lang("ms", "Malay", "Bahasa Melayu", Some("MY")),
    lang("nl", "Dutch", "Nederlands", Some("NL")),
    lang("pl", "Polish", "Polski", Some("PL")),
    lang("tr", "Turkish", "Türkçe", Some("TR")),
    lang("uk", "Ukrainian", "Українська", Some("UA")),
    lang("cs", "Czech", "Čeština", Some("CZ")),
    lang("sv", "Swedish", "Svenska", Some("SE")),
    lang("da", "Danish", "Dansk", Some("DK")),
    lang("fi", "Finnish", "Suomi", Some("FI")),
    lang("no", "Norwegian", "Norsk", Some("NO")),
    lang("el", "Greek", "Ελληνικά", Some("GR")),
    lang("hu", "Hungarian", "Magyar", Some("HU")),
    lang("ro", "Romanian", "Română", Some("RO")),
    lang("bg", "Bulgarian", "Български", Some("BG")),
    lang("sk", "Slovak", "Slovenčina", Some("SK")),
    lang("hr", "Croatian", "Hrvatski", Some("HR")),
    lang("sr", "Serbian", "Српски", Some("RS")),
    lang("lt", "Lithuanian", "Lietuvių", Some("LT")),
    lang("lv", "Latvian", "Latviešu", Some("LV")),
    lang("et", "Estonian", "Eesti", Some("EE")),
    lang("sl", "Slovenian", "Slovenščina", Some("SI")),
    rtl("he", "Hebrew", "עברית", Some("IL")),
    rtl("fa", "Persian", "فارسی", Some("IR")),
    rtl("ur", "Urdu", "اردو", Some("PK")),
    lang("bn", "Bengali", "বাংলা", Some("BD")),
    lang("ta", "Tamil", "தமிழ்", None),
    lang("te", "Telugu", "తెలుగు", None),
    lang("tl", "Filipino", "Filipino", Some("PH")),
    lang("km", "Khmer", "ខ្មែរ", Some("KH")),
    lang("lo", "Lao", "ລາວ", Some("LA")),
    lang("my", "Burmese", "မြန်မာ", Some("MM")),
    lang("yue", "Cantonese", "粵語", Some("HK")),
];

/// Number of leading entries in [`LANGUAGES`] that every release must support.
pub const CORE_LANGUAGE_COUNT: usize = 17;

pub fn find_language(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.code.eq_ignore_ascii_case(code))
}

/// Maps whatever a provider reports ("english", "en-US", "zh", "<|ko|>") to a
/// LINGUA code. Plain Chinese becomes Simplified.
pub fn normalize_language(raw: &str) -> Option<&'static str> {
    let cleaned = raw.trim().trim_matches(|c| matches!(c, '<' | '>' | '|')).replace('_', "-");
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_lowercase();
    match lower.as_str() {
        "zh" | "cmn" | "chinese" | "mandarin" | "zh-cn" | "zh-sg" | "zh-hans-cn" => return Some("zh-Hans"),
        "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant-tw" | "cmn-tw" | "cmn-hant" => return Some("zh-Hant"),
        "nb" | "nn" | "nb-no" | "nynorsk" => return Some("no"),
        "myanmar" => return Some("my"),
        "fil" | "tagalog" => return Some("tl"),
        "iw" => return Some("he"),
        "in" => return Some("id"),
        _ => {}
    }
    if let Some(l) =
        LANGUAGES.iter().find(|l| l.code.eq_ignore_ascii_case(&lower) || l.name.eq_ignore_ascii_case(&lower))
    {
        return Some(l.code);
    }
    let base = lower.split('-').next().unwrap_or(&lower);
    (base != lower).then(|| normalize_language(base)).flatten()
}

/// Letters of a script that has no spaces between words.
pub fn is_dense_script(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0EFF}'      // Thai, Lao
        | '\u{1000}'..='\u{109F}'    // Burmese
        | '\u{1780}'..='\u{17FF}'    // Khmer
        | '\u{3040}'..='\u{30FF}'    // Kana
        | '\u{3400}'..='\u{9FFF}'    // Han
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF66}'..='\u{FF9D}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// True when translating between the two would only repeat the text.
pub fn same_language(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// A language guess made by a recogniser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LanguageGuess {
    pub code: String,
    /// 0 to 1, when the provider reports one.
    pub confidence: Option<f32>,
}

impl LanguageGuess {
    /// Whether somebody may rely on it. A recogniser that tells no confidence did not guess.
    pub fn is_certain(&self) -> bool {
        self.confidence.is_none_or(|confidence| confidence >= 0.85)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_provider_spellings() {
        for (raw, want) in [
            ("english", "en"),
            ("EN-us", "en"),
            ("<|ko|>", "ko"),
            ("zh", "zh-Hans"),
            ("zh_TW", "zh-Hant"),
            ("pt-BR", "pt"),
            ("Vietnamese", "vi"),
            ("nb", "no"),
            ("fil", "tl"),
            ("cmn-TW", "zh-Hant"),
            ("cmn-CN", "zh-Hans"),
            ("Myanmar", "my"),
        ] {
            assert_eq!(normalize_language(raw), Some(want), "{raw}");
        }
        assert_eq!(normalize_language(""), None);
        assert_eq!(normalize_language("xx-unknown"), None);
    }

    #[test]
    fn scripts_without_spaces_are_known() {
        assert!("漢かカ한ไກမក𠮷".chars().filter(|c| is_dense_script(*c)).count() == 8, "all but Korean");
        assert!(!"aé나।، 。".chars().any(is_dense_script));
    }

    #[test]
    fn codes_are_unique() {
        let mut codes: Vec<_> = LANGUAGES.iter().map(|l| l.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), LANGUAGES.len());
        assert_eq!(LANGUAGES[CORE_LANGUAGE_COUNT - 1].code, "ms");
    }
}
