//! The languages Translate offers. The page names them in the user's own; the model is told the English name.

pub const ALL: [(&str, &str); 46] = [
    ("ar", "Arabic"),
    ("bg", "Bulgarian"),
    ("bn", "Bengali"),
    ("ca", "Catalan"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("de", "German"),
    ("el", "Greek"),
    ("en", "English"),
    ("en-GB", "British English"),
    ("es", "Spanish"),
    ("es-419", "Latin American Spanish"),
    ("et", "Estonian"),
    ("fa", "Persian"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("fr-CA", "Canadian French"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hr", "Croatian"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("ms", "Malay"),
    ("nb", "Norwegian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("pt-BR", "Brazilian Portuguese"),
    ("pt-PT", "European Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sr", "Serbian"),
    ("sv", "Swedish"),
    ("ta", "Tamil"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
    ("zh-Hans", "Simplified Chinese"),
    ("zh-Hant", "Traditional Chinese"),
];

pub fn name(tag: &str) -> Option<&'static str> {
    ALL.iter().find(|(t, _)| *t == tag).map(|(_, name)| *name)
}
/// The one offered that is nearest to a language as Windows spells it, such as `de-AT`.
pub fn nearest(tag: &str) -> &'static str {
    let tag = tag.replace('_', "-");
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default().to_lowercase();
    let rest: Vec<String> = parts.map(str::to_lowercase).collect();
    let is_in = |regions: &[&str]| rest.iter().any(|r| regions.contains(&r.as_str()));
    match language.as_str() {
        "zh" => return if is_in(&["hant", "tw", "hk", "mo"]) { "zh-Hant" } else { "zh-Hans" },
        "pt" => return if is_in(&["br"]) || rest.is_empty() { "pt-BR" } else { "pt-PT" },
        "no" | "nn" => return "nb",
        "es" if !rest.is_empty() && !is_in(&["es"]) => return "es-419",
        _ => {}
    }
    let exact = ALL.iter().find(|(t, _)| t.eq_ignore_ascii_case(&tag));
    exact.or_else(|| ALL.iter().find(|(t, _)| *t == language)).map_or("en", |(t, _)| t)
}
