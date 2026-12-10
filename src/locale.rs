//! Русская локаль: нужна только для выбора языка `--help`.
//!
//! Приоритет переменных: `LANGUAGE` → `LC_ALL` → `LC_MESSAGES` → `LANG`.
//! `LANGUAGE` — список через двоеточие, важен первый тег. Пустые значения
//! пропускаются, `C`/`POSIX` считаются нерусскими.

/// Русский ли тег локали: `ru`, `ru_RU.UTF-8`, `ru-RU`, `ru:en`.
#[must_use]
pub fn is_russian_locale(value: &str) -> bool {
    let first = value.split(':').next().unwrap_or("");
    let tag = first
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    tag == "ru" || tag.starts_with("ru_") || tag.starts_with("ru-")
}

/// Русская ли локаль процесса.
#[must_use]
pub fn russian() -> bool {
    for variable in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(variable) {
            if !value.trim().is_empty() {
                return is_russian_locale(&value);
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tags() {
        for value in ["ru", "ru_RU.UTF-8", "ru-RU", "ru:en", "RU_ru@euro"] {
            assert!(is_russian_locale(value), "{value}");
        }
        for value in ["en_US.UTF-8", "C", "POSIX", "en:ru", "", "de_DE"] {
            assert!(!is_russian_locale(value), "{value}");
        }
    }
}
