//! Минимальное чтение INI: `lxqt.conf`, `panel.conf`, файлы палитр LXQt.
//!
//! Полноценный INI-парсер здесь не нужен: файлы LXQt простые, а ошибки
//! разбора не должны ронять программу — неподходящая строка пропускается.

use std::path::Path;

/// Значение `key` из секции `section`. Секции и ключи сравниваются точно,
/// значения обрезаются по краям.
#[must_use]
pub fn value(text: &str, section: &str, key: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            in_section = name.trim() == section;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((name, value)) = line.split_once('=') {
            if name.trim() == key {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

/// То же, но из файла. Отсутствующий или нечитаемый файл — `None`.
#[must_use]
pub fn read(path: &Path, section: &str, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    value(&text, section, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_requested_section_only() {
        let text = "\
# comment
[General]
theme = system
[Palette]
window_color = #ffffff
window_text_color=#101010
";
        assert_eq!(value(text, "General", "theme").as_deref(), Some("system"));
        assert_eq!(
            value(text, "Palette", "window_text_color").as_deref(),
            Some("#101010")
        );
        assert_eq!(value(text, "General", "window_color"), None);
        assert_eq!(value(text, "Missing", "theme"), None);
    }

    #[test]
    fn ignores_comments_and_malformed_lines() {
        let text = "[Palette]\n# comment\nnot a pair\nwindow_color = #abcdef\n";
        assert_eq!(
            value(text, "Palette", "window_color").as_deref(),
            Some("#abcdef")
        );
    }

    #[test]
    fn skips_utf8_bom() {
        let text = "\u{feff}[General]\ntheme = system\n";
        assert_eq!(value(text, "General", "theme").as_deref(), Some("system"));
    }
}
