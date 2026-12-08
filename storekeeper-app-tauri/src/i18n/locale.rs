/// List of supported locale codes.
pub(super) const SUPPORTED_LOCALES: &[&str] = &["en", "zh-CN", "ko", "ja"];

/// Default locale used when no match is found.
pub(super) const DEFAULT_LOCALE: &str = "en";

/// Matches a locale string against supported locales.
///
/// Tries exact match first, then language-prefix match (e.g. "en-US" -> "en").
#[must_use]
fn match_supported_locale(locale: &str) -> Option<&'static str> {
    let lower = locale.to_lowercase();

    if let Some(found) = SUPPORTED_LOCALES.iter().find(|l| l.to_lowercase() == lower) {
        return Some(found);
    }

    // Language-prefix match: split on '-' or '_', match base language
    let prefix = lower.split(['-', '_']).next()?;
    SUPPORTED_LOCALES
        .iter()
        .find(|l| l.to_lowercase() == prefix)
        .copied()
}

/// Resolves the effective locale from an optional config override.
///
/// - If `config_language` is `Some`, matches it against supported locales.
/// - If `None`, detects the system locale via `sys_locale`.
/// - Falls back to `"en"` if no match is found.
#[must_use]
pub(crate) fn resolve_locale(config_language: Option<&str>) -> &'static str {
    resolve_locale_with(config_language, sys_locale::get_locale)
}

fn resolve_locale_with(
    config_language: Option<&str>,
    system_locale: impl FnOnce() -> Option<String>,
) -> &'static str {
    if let Some(lang) = config_language {
        if let Some(matched) = match_supported_locale(lang) {
            return matched;
        }
        tracing::warn!(
            language = lang,
            "configured language not supported, falling back to system locale"
        );
    }

    if let Some(sys_locale) = system_locale() {
        if let Some(matched) = match_supported_locale(&sys_locale) {
            tracing::info!(
                system_locale = sys_locale.as_str(),
                resolved = matched,
                "detected system locale"
            );
            return matched;
        }
        tracing::info!(
            system_locale = sys_locale.as_str(),
            "system locale not supported, falling back to default"
        );
    }

    DEFAULT_LOCALE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(locale: &str) -> impl FnOnce() -> Option<String> {
        let locale = locale.to_owned();
        move || Some(locale)
    }

    #[test]
    fn matches_a_supported_locale_in_any_case() {
        assert_eq!(match_supported_locale("zh-cn"), Some("zh-CN"));
        assert_eq!(match_supported_locale("EN"), Some("en"));
    }

    #[test]
    fn matches_a_regional_locale_to_its_language() {
        assert_eq!(match_supported_locale("en-US"), Some("en"));
        assert_eq!(match_supported_locale("ja_JP"), Some("ja"));
        assert_eq!(match_supported_locale("ko-KR"), Some("ko"));
    }

    #[test]
    fn matches_no_locale_for_an_unsupported_language() {
        assert_eq!(match_supported_locale("fr-FR"), None);
        assert_eq!(match_supported_locale(""), None);
    }

    #[test]
    fn a_supported_configured_language_skips_system_detection() {
        let resolved = resolve_locale_with(Some("en-GB"), || {
            panic!("the system locale should not be read")
        });

        assert_eq!(resolved, "en");
    }

    #[test]
    fn an_unsupported_configured_language_falls_back_to_the_system_locale() {
        assert_eq!(resolve_locale_with(Some("fr"), system("ja-JP")), "ja");
    }

    #[test]
    fn no_configured_language_uses_the_system_locale() {
        assert_eq!(resolve_locale_with(None, system("ko-KR")), "ko");
    }

    #[test]
    fn falls_back_to_english_without_a_supported_system_locale() {
        assert_eq!(resolve_locale_with(None, system("fr-FR")), "en");
        assert_eq!(resolve_locale_with(None, || None), "en");
    }
}
