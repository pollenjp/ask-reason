//! Adapted from op-reason (crates/op-reason-core/src/lang.rs).
//!
//! The language of the window, the toasts, the messages and the log viewer: English unless `ASK_REASON_LANG` says
//! Japanese. `LANG` and the other locale variables do not count.

/// The variable that chooses the language.
pub const ENV_LANG: &str = "ASK_REASON_LANG";

/// English or Japanese.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    /// English (the default).
    #[default]
    En,
    /// Japanese.
    Ja,
}

impl Lang {
    /// `en` or `ja`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }

    /// Any language text: `ja…` (any case) is Japanese, anything else English.
    pub fn from_code(code: &str) -> Lang {
        if code.to_ascii_lowercase().starts_with("ja") {
            Lang::Ja
        } else {
            Lang::En
        }
    }
    /// Exactly `en` or `ja` (a saved choice), anything else → `None`.
    pub fn parse_exact(code: &str) -> Option<Lang> {
        match code {
            "en" => Some(Lang::En),
            "ja" => Some(Lang::Ja),
            _ => None,
        }
    }
}

/// Whether `ASK_REASON_LANG` is set to a non-empty value in `env`.
pub fn env_explicit(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(ENV_LANG).is_some_and(|v| !v.is_empty())
}

/// `ASK_REASON_LANG` when it is set and not empty (`ja…` → Japanese, anything else → English); otherwise `saved` from
/// `settings.json` when present; otherwise English.
pub fn resolve_with_saved(saved: Option<Lang>, env: &dyn Fn(&str) -> Option<String>) -> Lang {
    match env(ENV_LANG).filter(|v| !v.is_empty()) {
        Some(v) => Lang::from_code(&v),
        None => saved.unwrap_or(Lang::En),
    }
}

/// `ASK_REASON_LANG` when it is set and not empty (`ja…` → Japanese, anything else → English); otherwise English.
pub fn resolve(env: &dyn Fn(&str) -> Option<String>) -> Lang {
    resolve_with_saved(None, env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn with(pairs: &[(&str, &str)]) -> Lang {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        resolve(&|k| map.get(k).cloned())
    }

    #[test]
    fn english_unless_ask_reason_lang_says_otherwise() {
        assert_eq!(with(&[]), Lang::En);
        assert_eq!(with(&[("ASK_REASON_LANG", "ja")]), Lang::Ja);
        assert_eq!(with(&[("ASK_REASON_LANG", "JA_jp.UTF-8")]), Lang::Ja);
        assert_eq!(with(&[("ASK_REASON_LANG", "en")]), Lang::En);
        assert_eq!(with(&[("ASK_REASON_LANG", "fr")]), Lang::En);
        assert_eq!(with(&[("ASK_REASON_LANG", "")]), Lang::En);
    }

    #[test]
    fn the_locale_does_not_choose_japanese() {
        for key in ["LANG", "LC_ALL", "LC_MESSAGES"] {
            assert_eq!(with(&[(key, "ja_JP.UTF-8")]), Lang::En, "{key}");
        }
    }

    #[test]
    fn codes() {
        assert_eq!(Lang::En.code(), "en");
        assert_eq!(Lang::Ja.code(), "ja");
        assert_eq!(Lang::from_code("ja-JP"), Lang::Ja);
        assert_eq!(Lang::from_code("de"), Lang::En);
    }
}
