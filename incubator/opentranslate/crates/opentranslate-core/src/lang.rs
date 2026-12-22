use crate::{Error, Result};

pub const LANGS: &[&str] = &[
    "en", "de", "fr", "it", "es", "pt", "nl", "pl", "cs", "sk", "sl", "hr", "hu", "ro", "bg", "el",
    "sv", "da", "fi", "nb", "et", "lv", "lt", "ru", "uk", "tr", "ar", "he", "ja", "ko", "zh",
];

pub fn check(field: &str, code: &str) -> Result<String> {
    let c = code.trim().to_ascii_lowercase();
    if c.is_empty() {
        return Err(Error::required(field));
    }
    if !LANGS.contains(&c.as_str()) {
        return Err(Error::new(
            "unsupported_language",
            format!("{field}: language {c} is not supported"),
        )
        .with("field", field)
        .with("lang", c));
    }
    Ok(c)
}

pub fn pair(src: &str, tgt: &str) -> Result<(String, String)> {
    let s = check("src", src)?;
    let t = check("tgt", tgt)?;
    if s == t {
        return Err(
            Error::new("same_language", "source and target language are the same").with("lang", s),
        );
    }
    Ok((s, t))
}

pub fn deepl_source(code: &str) -> String {
    code.to_ascii_uppercase()
}

pub fn deepl_target(code: &str) -> String {
    match code {
        "en" => "EN-GB".into(),
        "pt" => "PT-PT".into(),
        "zh" => "ZH-HANS".into(),
        c => c.to_ascii_uppercase(),
    }
}

pub fn google(code: &str) -> String {
    match code {
        "zh" => "zh-CN".into(),
        "nb" => "no".into(),
        c => c.into(),
    }
}

pub fn tmx_matches(tag: &str, code: &str) -> bool {
    let t = tag.trim().to_ascii_lowercase();
    t == code
        || t.starts_with(&format!("{code}-"))
        || t.starts_with(&format!("{code}_"))
        || (code == "nb" && (t == "no" || t.starts_with("no-")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks() {
        assert_eq!(pair("EN", "de").unwrap(), ("en".into(), "de".into()));
        assert_eq!(pair("en", "en").unwrap_err().code, "same_language");
        assert_eq!(check("src", "xx").unwrap_err().code, "unsupported_language");
        assert!(tmx_matches("de-CH", "de"));
        assert!(!tmx_matches("deu", "de"));
        assert_eq!(deepl_target("en"), "EN-GB");
    }
}
