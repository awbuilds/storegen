// SPDX-License-Identifier: MIT
//! BCP-47 helpers: fallback chains and right-to-left detection.

use serde::Serialize;

use crate::error::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Locale(String);

impl Locale {
    pub fn new(tag: &str) -> Result<Self> {
        let trimmed = tag.trim().replace('_', "-");
        let valid = !trimmed.is_empty()
            && trimmed.len() <= 35
            && trimmed.split('-').all(|part| {
                !part.is_empty()
                    && part.len() <= 8
                    && part.chars().all(|c| c.is_ascii_alphanumeric())
            });
        if !valid {
            return Err(Error::Invalid(format!("invalid BCP-47 locale {tag:?}")));
        }
        Ok(Self(trimmed))
    }

    /// Infallible English locale, used as the last copy fallback.
    pub fn english() -> Self {
        Self("en".to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    /// Exact tag, then language, then the project default, then `en`.
    pub fn fallback_chain(&self, default: &Locale) -> Vec<String> {
        let mut chain = vec![self.0.clone()];
        let language = self.language();
        if language != self.0 {
            chain.push(language.to_string());
        }
        if default.0 != self.0 && !chain.iter().any(|v| v == &default.0) {
            chain.push(default.0.clone());
        }
        if default.language() != default.0 && !chain.iter().any(|v| v == default.language()) {
            chain.push(default.language().to_string());
        }
        if !chain.iter().any(|v| v == "en") {
            chain.push("en".to_string());
        }
        chain
    }

    pub fn is_rtl(&self) -> bool {
        matches!(
            self.language(),
            "ar" | "he" | "fa" | "ur" | "ps" | "sd" | "ug" | "yi" | "dv" | "ku" | "ckb"
        )
    }

    /// Locale used by Gradle Play Publisher / Fastlane directory names.
    pub fn store_tag(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Locale {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for Locale {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> serde::Deserialize<'de> for Locale {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn fallback_chain_prefers_exact_then_language_then_default() {
        let default = Locale::new("en-US").unwrap();
        let de = Locale::new("de-DE").unwrap();
        assert_eq!(
            de.fallback_chain(&default),
            vec!["de-DE", "de", "en-US", "en"]
        );
    }

    #[test]
    fn recognises_rtl_languages() {
        assert!(Locale::new("ar-EG").unwrap().is_rtl());
        assert!(Locale::new("he").unwrap().is_rtl());
        assert!(!Locale::new("hi-IN").unwrap().is_rtl());
    }
}
