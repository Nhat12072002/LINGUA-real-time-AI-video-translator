//! One name for each accent. The voice library filters by it, so the voices of all
//! providers must have the same.

/// The accent of a locale such as `en-GB`. `None` for a language without different
/// accents, and for an accent that LINGUA has no name for.
pub(crate) fn accent(locale: &str) -> Option<&'static str> {
    Some(match locale.to_lowercase().replace('_', "-").as_str() {
        "en-us" | "es-us" => "American",
        "en-gb" => "British",
        "en-au" => "Australian",
        "en-ca" | "fr-ca" => "Canadian",
        "en-in" => "Indian",
        "en-ie" => "Irish",
        "es-es" | "fr-fr" | "pt-pt" => "European",
        "es-mx" => "Mexican",
        "pt-br" => "Brazilian",
        "de-de" => "German",
        "de-at" => "Austrian",
        "de-ch" | "fr-ch" => "Swiss",
        "nl-nl" => "Dutch",
        "nl-be" | "fr-be" => "Belgian",
        "ar-eg" => "Egyptian",
        "ar-sa" => "Saudi",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_has_one_accent_however_it_is_written() {
        for (locale, want) in [
            ("en-US", Some("American")),
            ("en_us", Some("American")),
            ("en-GB", Some("British")),
            ("en-AU", Some("Australian")),
            ("pt-BR", Some("Brazilian")),
            ("vi-VN", None),
            ("en", None),
        ] {
            assert_eq!(accent(locale), want, "{locale}");
        }
    }
}
