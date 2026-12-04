// SPDX-License-Identifier: MIT
//! Localised copy catalogs with BCP-47 fallback.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{Error, Result};
use crate::fsutil;
use crate::locale::Locale;

#[derive(Clone, Debug, Default)]
pub struct CopyCatalog {
    default_locale: Option<Locale>,
    locales: BTreeMap<String, BTreeMap<String, String>>,
}

impl CopyCatalog {
    pub fn load(dir: &Path, default_locale: &Locale) -> Result<Self> {
        let mut catalog = Self {
            default_locale: Some(default_locale.clone()),
            locales: BTreeMap::new(),
        };
        if !dir.is_dir() {
            return Ok(catalog);
        }
        let entries = std::fs::read_dir(dir).map_err(Error::io_read(dir))?;
        for entry in entries {
            let entry = entry.map_err(Error::io_read(dir))?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let locale = Locale::new(stem)?;
            let text = fsutil::read_to_string(&path)?;
            let table: toml::Value = toml::from_str(&text).map_err(|source| Error::Parse {
                path: path.clone(),
                source: Box::new(source),
            })?;
            let mut flat = BTreeMap::new();
            flatten_toml(&table, "", &mut flat)?;
            catalog.locales.insert(locale.as_str().to_string(), flat);
        }
        Ok(catalog)
    }

    pub fn locales(&self) -> impl Iterator<Item = &String> {
        self.locales.keys()
    }

    pub fn contains_locale(&self, locale: &Locale) -> bool {
        self.locales.contains_key(locale.as_str())
    }

    pub fn keys(&self, locale: &Locale) -> impl Iterator<Item = &String> {
        self.locales
            .get(locale.as_str())
            .into_iter()
            .flat_map(|m| m.keys())
    }

    pub fn has_key(&self, locale: &Locale, key: &str) -> bool {
        self.lookup(locale, key).is_some()
    }

    /// Exact locale, language, project default, language default, then English.
    pub fn lookup(&self, locale: &Locale, key: &str) -> Option<&str> {
        let default = self.default_locale.clone().unwrap_or_else(Locale::english);
        for candidate in locale.fallback_chain(&default) {
            if let Some(value) = self
                .locales
                .get(&candidate)
                .and_then(|table| table.get(key))
            {
                return Some(value);
            }
        }
        None
    }

    /// Resolve a copy key, or pass a literal string through. A literal contains
    /// whitespace, punctuation, or is not a dotted identifier.
    pub fn resolve(&self, locale: &Locale, key_or_literal: &str) -> String {
        if key_or_literal.trim().is_empty() {
            return String::new();
        }
        if is_key(key_or_literal) {
            self.lookup(locale, key_or_literal)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| key_or_literal.to_string())
        } else {
            key_or_literal.to_string()
        }
    }

    pub fn insert(&mut self, locale: &Locale, key: impl Into<String>, value: impl Into<String>) {
        self.locales
            .entry(locale.as_str().to_string())
            .or_default()
            .insert(key.into(), value.into());
    }

    pub fn to_toml(&self, locale: &Locale) -> Result<String> {
        let table = self
            .locales
            .get(locale.as_str())
            .cloned()
            .unwrap_or_default();
        let value = unflatten(&table);
        toml::to_string_pretty(&value).map_err(|source| Error::Serialize {
            what: format!("copy/{}.toml", locale.as_str()),
            source: Box::new(source),
        })
    }

    pub fn save(&self, dir: &Path, locale: &Locale) -> Result<()> {
        let path = dir.join(format!("{}.toml", locale.as_str()));
        let text = self.to_toml(locale)?;
        fsutil::atomic_write(&path, text.as_bytes())
    }
}

pub fn is_key(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 200 {
        return false;
    }
    value.split('.').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
}

fn flatten_toml(
    value: &toml::Value,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
) -> Result<()> {
    match value {
        toml::Value::Table(table) => {
            for (key, value) in table {
                let next = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten_toml(value, &next, out)?;
            }
        }
        toml::Value::String(text) => {
            out.insert(prefix.to_string(), text.clone());
        }
        toml::Value::Integer(value) => {
            out.insert(prefix.to_string(), value.to_string());
        }
        toml::Value::Float(value) => {
            out.insert(prefix.to_string(), value.to_string());
        }
        toml::Value::Boolean(value) => {
            out.insert(prefix.to_string(), value.to_string());
        }
        other => {
            return Err(Error::Invalid(format!(
                "copy key {prefix:?} must be text, not {}",
                other.type_str()
            )));
        }
    }
    Ok(())
}

fn unflatten(table: &BTreeMap<String, String>) -> toml::Value {
    let mut root = toml::map::Map::new();
    for (key, value) in table {
        let parts: Vec<&str> = key.split('.').collect();
        insert_nested(&mut root, &parts, value);
    }
    toml::Value::Table(root)
}

fn insert_nested(table: &mut toml::map::Map<String, toml::Value>, parts: &[&str], value: &str) {
    let Some((first, rest)) = parts.split_first() else {
        return;
    };
    if rest.is_empty() {
        table.insert((*first).to_string(), toml::Value::String(value.to_string()));
        return;
    }
    let entry = table
        .entry((*first).to_string())
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::map::Map::new());
    }
    if let toml::Value::Table(next) = entry {
        insert_nested(next, rest, value);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn recognises_copy_keys_and_literals() {
        assert!(is_key("home.headline"));
        assert!(!is_key("Know your real ping."));
        assert!(!is_key("hello world"));
    }

    #[test]
    fn resolves_fallback_chain() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copy");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(
            copy.join("en-US.toml"),
            "[home]\nheadline = \"See every spike\"\n",
        )
        .unwrap();
        let default = Locale::new("en-US").unwrap();
        let catalog = CopyCatalog::load(&copy, &default).unwrap();
        let de = Locale::new("de-DE").unwrap();
        assert_eq!(catalog.resolve(&de, "home.headline"), "See every spike");
    }

    #[test]
    fn nested_copy_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copy");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(
            copy.join("en-US.toml"),
            "[home]\nheadline = \"Hi\"\nsubheadline = \"There\"\n",
        )
        .unwrap();
        let locale = Locale::new("en-US").unwrap();
        let catalog = CopyCatalog::load(&copy, &locale).unwrap();
        let text = catalog.to_toml(&locale).unwrap();
        assert!(text.contains("[home]"));
        assert!(text.contains("headline = \"Hi\""));
    }
}
