//! A tiny INI reader/writer that stays compatible with Python's `configparser`.
//!
//! The desktop shell has to read and write the very same `config/config.ini`
//! file that the Python worker uses, therefore the parser keeps the original
//! section order and every unknown key so that round-tripping the file never
//! destroys user settings (e.g. `host` / `port` / `debug`).

use std::fmt;

/// Name of the section that `configparser` treats as the global default one.
pub const DEFAULT_SECTION: &str = "DEFAULT";

/// A parsed INI document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ini {
    sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Section {
    name: String,
    entries: Vec<(String, String)>,
}

impl Ini {
    /// Creates an empty document that already contains the `[DEFAULT]` section.
    pub fn new() -> Self {
        let mut ini = Ini::default();
        ini.ensure_section(DEFAULT_SECTION);
        ini
    }

    /// Parses an INI document.
    ///
    /// Unknown syntax is skipped instead of raising an error, mirroring the
    /// forgiving behaviour of `configparser`.
    pub fn parse(text: &str) -> Ini {
        let mut ini = Ini::default();
        ini.ensure_section(DEFAULT_SECTION);

        let mut current = DEFAULT_SECTION.to_string();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }

            if line.starts_with('[') && line.ends_with(']') {
                current = line[1..line.len() - 1].trim().to_string();
                if current.is_empty() {
                    current = DEFAULT_SECTION.to_string();
                }
                ini.ensure_section(&current);
                continue;
            }

            if let Some((key, value)) = split_key_value(line) {
                ini.set(&current, &key, &value);
            }
        }

        ini
    }

    /// Returns the value of `key` inside `section`.
    ///
    /// Falls back to the `[DEFAULT]` section, exactly like `configparser` does.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        if let Some(value) = self.get_in_section(section, key) {
            return Some(value);
        }
        if section != DEFAULT_SECTION {
            self.get_in_section(DEFAULT_SECTION, key)
        } else {
            None
        }
    }

    /// Returns the value of `key` inside `section` without the `[DEFAULT]` fallback.
    pub fn get_in_section(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .find(|s| s.name == section)
            .and_then(|s| s.entries.iter().find(|(k, _)| k == key))
            .map(|(_, v)| v.as_str())
    }

    /// Returns the value of `key` parsed as a boolean.
    pub fn get_bool(&self, section: &str, key: &str) -> Option<bool> {
        self.get(section, key).and_then(parse_bool)
    }

    /// Returns the value of `key` parsed as an integer.
    pub fn get_int(&self, section: &str, key: &str) -> Option<i64> {
        self.get(section, key).and_then(|v| v.trim().parse::<i64>().ok())
    }

    /// Sets (or replaces) `key` inside `section`, creating the section if needed.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        self.ensure_section(section);
        let section = self
            .sections
            .iter_mut()
            .find(|s| s.name == section)
            .expect("section was just created");

        if let Some(entry) = section.entries.iter_mut().find(|(k, _)| k == key) {
            entry.1 = value.to_string();
        } else {
            section.entries.push((key.to_string(), value.to_string()));
        }
    }

    /// Removes `key` from `section`. Returns `true` when something was removed.
    pub fn remove(&mut self, section: &str, key: &str) -> bool {
        if let Some(section) = self.sections.iter_mut().find(|s| s.name == section) {
            let before = section.entries.len();
            section.entries.retain(|(k, _)| k != key);
            return section.entries.len() != before;
        }
        false
    }

    /// Returns the names of every section, in document order.
    pub fn section_names(&self) -> Vec<String> {
        self.sections.iter().map(|s| s.name.clone()).collect()
    }

    /// Returns `true` when the document contains the given section.
    pub fn has_section(&self, section: &str) -> bool {
        self.sections.iter().any(|s| s.name == section)
    }

    fn ensure_section(&mut self, name: &str) {
        if !self.sections.iter().any(|s| s.name == name) {
            self.sections.push(Section {
                name: name.to_string(),
                entries: Vec::new(),
            });
        }
    }
}

impl fmt::Display for Ini {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, section) in self.sections.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            writeln!(f, "[{}]", section.name)?;
            for (key, value) in &section.entries {
                writeln!(f, "{} = {}", key, value)?;
            }
        }
        Ok(())
    }
}

/// Splits `key = value` (or `key: value`) into its two parts.
fn split_key_value(line: &str) -> Option<(String, String)> {
    let index = line.find('=').or_else(|| line.find(':'))?;
    let key = line[..index].trim().to_string();
    let value = line[index + 1..].trim().to_string();
    if key.is_empty() {
        None
    } else {
        Some((key, value))
    }
}

/// Parses the boolean spellings understood by `configparser.getboolean`.
fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "yes" | "true" | "on" => Some(true),
        "0" | "no" | "false" | "off" => Some(false),
        _ => None,
    }
}

/// Formats a boolean the same way Python does (`True` / `False`).
pub fn format_bool(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[DEFAULT]\nhost = localhost\nport = 15050\ndebug = False\n\n[render]\ntemplate_name = 标准水印\n";

    #[test]
    fn parses_sections_and_values() {
        let ini = Ini::parse(SAMPLE);
        assert_eq!(ini.get("DEFAULT", "host"), Some("localhost"));
        assert_eq!(ini.get_int("DEFAULT", "port"), Some(15050));
        assert_eq!(ini.get_bool("DEFAULT", "debug"), Some(false));
        assert_eq!(ini.get("render", "template_name"), Some("标准水印"));
    }

    #[test]
    fn default_section_is_inherited() {
        let ini = Ini::parse(SAMPLE);
        assert_eq!(ini.get("render", "host"), Some("localhost"));
    }

    #[test]
    fn round_trips_unknown_keys() {
        let ini = Ini::parse(SAMPLE);
        let rendered = ini.to_string();
        assert!(rendered.contains("[DEFAULT]"));
        assert!(rendered.contains("host = localhost"));
        assert!(rendered.contains("[render]"));
        assert!(rendered.contains("template_name = 标准水印"));

        let reparsed = Ini::parse(&rendered);
        assert_eq!(reparsed.get("DEFAULT", "host"), Some("localhost"));
        assert_eq!(reparsed.get("render", "template_name"), Some("标准水印"));
    }

    #[test]
    fn set_replaces_existing_values_in_place() {
        let mut ini = Ini::parse(SAMPLE);
        ini.set("DEFAULT", "host", "0.0.0.0");
        let rendered = ini.to_string();
        assert_eq!(rendered.matches("host = ").count(), 1);
        assert!(rendered.contains("host = 0.0.0.0"));
    }

    #[test]
    fn creates_missing_sections() {
        let mut ini = Ini::new();
        ini.set("render", "template_name", "背景模糊");
        assert!(ini.has_section("render"));
        assert_eq!(ini.get("render", "template_name"), Some("背景模糊"));
    }

    #[test]
    fn ignores_comments_and_blank_lines() {
        let ini = Ini::parse("# comment\n; another\n\n[DEFAULT]\nkey = value\n");
        assert_eq!(ini.get("DEFAULT", "key"), Some("value"));
    }

    #[test]
    fn parses_colon_separated_values() {
        let ini = Ini::parse("[DEFAULT]\nhost: localhost\n");
        assert_eq!(ini.get("DEFAULT", "host"), Some("localhost"));
    }

    #[test]
    fn formats_booleans_like_python() {
        assert_eq!(format_bool(true), "True");
        assert_eq!(format_bool(false), "False");
    }

}
