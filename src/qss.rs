//! Разбор QSS/CSS: комментарии, значения свойств и фон панели.
//!
//! Это не полноценный CSS-парсер. Он рассчитан на файлы, которые пишут LXQt,
//! Waybar и swaybar: простые правила, вложенности нет. Селектор можно передать
//! как с открывающей скобкой (`"#BackgroundWidget {"`), так и без неё.

use crate::color::Rgb;

/// Селекторы, которыми Waybar/swaybar задают фон панели.
pub const PANEL_SELECTORS: &[&str] = &["window#waybar", "window.background", "*"];

/// Убрать комментарии `/* ... */` и построчные `// ...`.
///
/// Копирование идёт по символам, а не по байтам: иначе не-ASCII (например,
/// кириллица в `font-family`) превращается в мусор.
#[must_use]
pub fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            match css[i + 2..].find("*/") {
                Some(end) => i += 2 + end + 2,
                None => break,
            }
        } else if bytes[i..].starts_with(b"//") {
            match css[i..].find('\n') {
                Some(end) => i += end,
                None => break,
            }
        } else {
            let c = css[i..]
                .chars()
                .next()
                .expect("i is on a character boundary");
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

/// Первое значение свойства `prop` в правилах с указанными селекторами.
#[must_use]
pub fn color_from_selectors(qss: &str, prop: &str, selectors: &[&str]) -> Option<Rgb> {
    color_from_selectors_with(qss, prop, selectors, Rgb::parse)
}

/// Как [`color_from_selectors`], но значение разрешает вызывающий код:
/// так тема подставляет цвета из `palette(...)`.
///
/// Если значение не разобралось, поиск продолжается: следующее объявление
/// или следующее правило может быть пригодным.
pub fn color_from_selectors_with<F>(
    qss: &str,
    prop: &str,
    selectors: &[&str],
    mut resolve: F,
) -> Option<Rgb>
where
    F: FnMut(&str) -> Option<Rgb>,
{
    let clean = strip_comments(qss);
    for selector in selectors {
        let selector_has_brace = selector.trim_end().ends_with('{');
        let mut rest = clean.as_str();
        while let Some(pos) = rest.find(selector) {
            let after = &rest[pos + selector.len()..];
            let (body, consumed) = if selector_has_brace {
                let Some(end) = after.find('}') else { break };
                (&after[..end], end)
            } else {
                let Some(brace) = after.find('{') else { break };
                let Some(end) = after[brace..].find('}') else {
                    break;
                };
                (&after[brace + 1..brace + end], brace + end)
            };
            for declaration in body.split(';') {
                let Some((name, value)) = declaration.split_once(':') else {
                    continue;
                };
                if name.trim() == prop {
                    if let Some(color) = resolve(value.trim()) {
                        return Some(color);
                    }
                }
            }
            rest = &after[consumed..];
        }
    }
    None
}

/// Фон панели из CSS Waybar/swaybar: первое правило с селектором из
/// [`PANEL_SELECTORS`], где есть `background` или `background-color`.
#[must_use]
pub fn background_from_css(css: &str) -> Option<Rgb> {
    background_from_css_with(css, PANEL_SELECTORS)
}

/// То же, но с явным списком селекторов.
#[must_use]
pub fn background_from_css_with(css: &str, selectors: &[&str]) -> Option<Rgb> {
    let clean = strip_comments(css);
    for selector in selectors {
        let mut rest = clean.as_str();
        while let Some(pos) = rest.find(selector) {
            let after = &rest[pos + selector.len()..];
            let Some(brace) = after.find('{') else { break };
            let before = &rest[..pos];
            let boundary = before
                .rfind(['}', '{', ';', ','])
                .map_or(0, |index| index + 1);
            let prefix = before[boundary..].trim();
            let tail = after[..brace].trim();
            // `window#waybar {` — точное правило; `#foo window#waybar {` —
            // другой селектор, его фон нам не подходит. Запятая после
            // селектора — групповое правило, фон в нём общий.
            if !prefix.is_empty() || (!tail.is_empty() && !tail.contains(',')) {
                rest = after;
                continue;
            }
            let Some(end) = after[brace..].find('}') else {
                break;
            };
            let body = &after[brace + 1..brace + end];
            for declaration in body.split(';') {
                let Some((prop, value)) = declaration.split_once(':') else {
                    continue;
                };
                let prop = prop.trim();
                if prop == "background" || prop == "background-color" {
                    if let Some(color) = Rgb::parse(value) {
                        return Some(color);
                    }
                }
            }
            rest = &after[brace + end..];
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_do_not_break_utf8() {
        let css = "/* комментарий */\n\
                   #BackgroundWidget { font-family: \"Ы\"; } // хвост\n\
                   #B {}\n";
        let clean = strip_comments(css);
        assert!(
            clean.contains("\"Ы\""),
            "не-ASCII вне комментария потерян: {clean:?}"
        );
        assert!(
            !clean.contains("комментарий"),
            "блочный комментарий не удалён"
        );
        assert!(!clean.contains("хвост"), "строчный комментарий не удалён");
        assert!(clean.contains("#B"), "правило после // потеряно: {clean:?}");
    }

    #[test]
    fn selectors_with_and_without_brace() {
        let qss = "/* c */ Plugin > QToolButton { color: #1a1a1a; }\n\
                   LXQtPanel #BackgroundWidget { background: #efefef; }";
        assert_eq!(
            color_from_selectors(qss, "color", &["Plugin > QToolButton"]),
            Some(Rgb::new(26, 26, 26))
        );
        assert_eq!(
            color_from_selectors(qss, "background", &["#BackgroundWidget {"]),
            Some(Rgb::new(239, 239, 239))
        );
    }

    #[test]
    fn unparseable_value_falls_through_to_the_next_one() {
        let qss = "#B { color: transparent; color: #fff; }";
        assert_eq!(
            color_from_selectors(qss, "color", &["#B {"]),
            Some(Rgb::WHITE)
        );
    }

    #[test]
    fn resolver_handles_palette_tokens() {
        let qss = "Plugin > QToolButton { color: palette(window-text); }";
        let color = color_from_selectors_with(qss, "color", &["Plugin > QToolButton"], |value| {
            value
                .strip_prefix("palette(")
                .and_then(|v| v.strip_suffix(')'))
                .map(|role| match role {
                    "window-text" => Rgb::new(1, 2, 3),
                    _ => Rgb::BLACK,
                })
        });
        assert_eq!(color, Some(Rgb::new(1, 2, 3)));
    }

    #[test]
    fn background_uses_the_first_matching_rule() {
        let css = "\
            * { background: #101010; }\n\
            window#waybar { background-color: #efefef; color: #000; }\n";
        assert_eq!(background_from_css(css), Some(Rgb::new(239, 239, 239)));
    }

    #[test]
    fn background_ignores_other_descendant_selectors() {
        let css = "#foo window#waybar { background: #000; }\n\
                   window#waybar { background: #fff; }";
        assert_eq!(background_from_css(css), Some(Rgb::WHITE));
    }

    #[test]
    fn background_skips_transparent_and_gradients() {
        let css = "window#waybar { background: transparent; }\n\
                   window#waybar { background: linear-gradient(#000, #fff); }\n\
                   window#waybar { background: #123456; }";
        assert_eq!(background_from_css(css), Some(Rgb::new(0x12, 0x34, 0x56)));
    }
}
