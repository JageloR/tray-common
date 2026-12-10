//! Цвет иконки по теме панели.
//!
//! Приоритет:
//!   1. цвет шрифта активной темы LXQt для панели (панель рисует им подписи,
//!      значит он читаем на её фоне): qss `Plugin > QToolButton` → `LXQtPanel` →
//!      `#BackgroundWidget` → палитра темы `window_text_color`;
//!   2. если шрифт не определён — чёрный/белый по яркости фона панели (порог 0.4);
//!   3. нет фона — белый.
//!
//! Фон панели берётся у **реально запущенной** панели: `lxqt-panel` или Waybar
//! (`XDG_CURRENT_DESKTOP` может описывать сессию, а не панель). Если не удалось
//! определить запущенную панель, остаётся порядок Waybar → swaybar → LXQt.

use crate::color::Rgb;
use crate::ini;
use crate::qss;
use crate::xdg::Xdg;
use std::fs;
use std::path::{Path, PathBuf};

/// Откуда брать цвет иконки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    /// Цвет шрифта темы; если его нет — по контрасту с фоном.
    Theme,
    /// Всегда чёрный/белый по контрасту с фоном.
    Auto,
    /// Всегда заданный цвет.
    Fixed,
}

/// Настройки выбора цвета и привязанные к ним пути XDG.
#[derive(Clone, Debug)]
pub struct Theme {
    xdg: Xdg,
    mode: ColorMode,
    fixed: Rgb,
    name: Option<String>,
}

impl Theme {
    #[must_use]
    pub fn new(xdg: Xdg, mode: ColorMode, fixed: Rgb) -> Self {
        Self {
            xdg,
            mode,
            fixed,
            name: None,
        }
    }

    /// Явное имя темы LXQt; `None` — взять из `lxqt.conf`.
    #[must_use]
    pub fn with_name(mut self, name: Option<String>) -> Self {
        self.set_name(name);
        self
    }

    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name.and_then(|name| {
            let name = name.trim();
            (!name.is_empty()).then(|| name.to_string())
        });
    }

    #[must_use]
    pub fn xdg(&self) -> &Xdg {
        &self.xdg
    }

    #[must_use]
    pub fn mode(&self) -> ColorMode {
        self.mode
    }

    #[must_use]
    pub fn fixed(&self) -> Rgb {
        self.fixed
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Имя темы: явное из конфига приложения или `[General] theme` в
    /// `lxqt.conf`.
    #[must_use]
    pub fn theme_name(&self) -> Option<String> {
        if let Some(name) = &self.name {
            return Some(name.clone());
        }
        let path = self.xdg.config_path("lxqt/lxqt.conf");
        let theme = ini::read(&path, "General", "theme")?;
        let theme = theme.trim();
        (!theme.is_empty()).then(|| theme.to_string())
    }

    /// `lxqt-panel.qss` активной темы, если он есть в каталогах данных.
    #[must_use]
    pub fn lxqt_panel_qss(&self) -> Option<PathBuf> {
        let theme = self.theme_name()?;
        let rel = Path::new("lxqt/themes").join(theme).join("lxqt-panel.qss");
        self.xdg
            .data_paths(rel)
            .into_iter()
            .find(|path| path.is_file())
    }

    /// Файл палитры активной темы. Имя темы может быть в нижнем регистре,
    /// а файл — с заглавной, поэтому сравнение без учёта регистра.
    #[must_use]
    pub fn lxqt_palette_file(&self) -> Option<PathBuf> {
        let theme = self.theme_name()?.to_lowercase();
        for dir in self.xdg.data_paths("lxqt/palettes") {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().to_lowercase() == theme {
                    return Some(entry.path());
                }
            }
        }
        None
    }

    /// Цвет роли палитры (`window-text`, `window`, …) из файла темы или из
    /// `[Palette]` в `lxqt.conf`.
    #[must_use]
    pub fn palette_color(&self, role: &str) -> Option<Rgb> {
        let key = palette_role_to_key(role)?;
        if let Some(file) = self.lxqt_palette_file() {
            if let Some(raw) = ini::read(&file, "Palette", key) {
                if let Some(color) = Rgb::parse(&raw) {
                    return Some(color);
                }
            }
        }
        let lxqt = self.xdg.config_path("lxqt/lxqt.conf");
        let raw = ini::read(&lxqt, "Palette", key)?;
        Rgb::parse(&raw)
    }

    /// Цвет шрифта активной темы LXQt.
    #[must_use]
    pub fn lxqt_font_color(&self) -> Option<Rgb> {
        if let Some(qss) = self
            .lxqt_panel_qss()
            .and_then(|path| fs::read_to_string(path).ok())
        {
            if let Some(color) =
                qss::color_from_selectors_with(&qss, "color", &["Plugin > QToolButton"], |value| {
                    self.qss_color(value)
                })
            {
                return Some(color);
            }
            if let Some(color) =
                qss::color_from_selectors_with(&qss, "color", &["LXQtPanel {"], |value| {
                    self.qss_color(value)
                })
            {
                return Some(color);
            }
            if let Some(color) =
                qss::color_from_selectors_with(&qss, "color", &["#BackgroundWidget {"], |value| {
                    self.qss_color(value)
                })
            {
                return Some(color);
            }
        }
        let file = self.lxqt_palette_file()?;
        let raw = ini::read(&file, "Palette", "window_text_color")?;
        Rgb::parse(&raw)
    }

    /// Фон активной темы LXQt: qss `#BackgroundWidget`, затем палитра
    /// `window_color`.
    #[must_use]
    pub fn lxqt_theme_background(&self) -> Option<Rgb> {
        if let Some(qss) = self
            .lxqt_panel_qss()
            .and_then(|path| fs::read_to_string(path).ok())
        {
            for prop in ["background", "background-color"] {
                if let Some(color) =
                    qss::color_from_selectors_with(&qss, prop, &["#BackgroundWidget {"], |value| {
                        self.qss_color(value)
                    })
                {
                    return Some(color);
                }
            }
        }
        let file = self.lxqt_palette_file()?;
        let raw = ini::read(&file, "Palette", "window_color")?;
        Rgb::parse(&raw)
    }

    /// Фон LXQt: тема, затем `panel.conf`, затем палитра `lxqt.conf`.
    #[must_use]
    pub fn lxqt_background(&self) -> Option<Rgb> {
        if let Some(color) = self.lxqt_theme_background() {
            return Some(color);
        }
        let panel = self.xdg.config_path("lxqt/panel.conf");
        if let Some(raw) = ini::read(&panel, "panel1", "background-color") {
            if let Some(color) = parse_lxqt_color(&raw) {
                return Some(color);
            }
        }
        let lxqt = self.xdg.config_path("lxqt/lxqt.conf");
        let raw = ini::read(&lxqt, "Palette", "window_color")?;
        parse_lxqt_color(&raw)
    }

    /// Фон Waybar из `waybar/style.css`.
    #[must_use]
    pub fn waybar_background(&self) -> Option<Rgb> {
        let css = fs::read_to_string(self.xdg.config_path("waybar/style.css")).ok()?;
        qss::background_from_css(&css)
    }

    /// Фон swaybar из `sway/bar`.
    #[must_use]
    pub fn swaybar_background(&self) -> Option<Rgb> {
        let text = fs::read_to_string(self.xdg.config_path("sway/bar")).ok()?;
        text.lines().find_map(|line| {
            let value = line.trim_start().strip_prefix("background")?.trim();
            let value = value.strip_prefix(':').unwrap_or(value).trim();
            Rgb::parse(value)
        })
    }

    /// Фон панели, которая действительно запущена.
    #[must_use]
    pub fn panel_background(&self) -> Option<Rgb> {
        let lxqt_running = process_running("lxqt-panel");
        let waybar_running = process_running("waybar");
        let prefer_lxqt = lxqt_running || (!waybar_running && desktop_contains("lxqt"));

        if prefer_lxqt {
            self.lxqt_background()
                .or_else(|| self.waybar_background())
                .or_else(|| self.swaybar_background())
        } else {
            self.waybar_background()
                .or_else(|| self.swaybar_background())
                .or_else(|| self.lxqt_background())
        }
    }

    /// Итоговый цвет иконки.
    #[must_use]
    pub fn icon_color(&self) -> Rgb {
        match self.mode {
            ColorMode::Fixed => self.fixed,
            ColorMode::Theme => self.lxqt_font_color().unwrap_or_else(|| {
                self.panel_background()
                    .map_or(Rgb::TEXT_ON_DARK, Rgb::foreground_on)
            }),
            ColorMode::Auto => self
                .panel_background()
                .map_or(Rgb::TEXT_ON_DARK, Rgb::foreground_on),
        }
    }

    /// Каталоги, изменение файлов в которых может сменить цвет иконки.
    /// Для [`ColorMode::Fixed`] список пуст: цвет не зависит от темы.
    #[must_use]
    pub fn watch_dirs(&self) -> Vec<PathBuf> {
        if self.mode == ColorMode::Fixed {
            return Vec::new();
        }
        let mut dirs: Vec<PathBuf> = ["lxqt", "waybar", "sway"]
            .iter()
            .map(|rel| self.xdg.config_path(rel))
            .collect();
        if let Some(dir) = self
            .lxqt_panel_qss()
            .and_then(|path| path.parent().map(Path::to_path_buf))
        {
            dirs.push(dir);
        }
        if let Some(dir) = self
            .lxqt_palette_file()
            .and_then(|path| path.parent().map(Path::to_path_buf))
        {
            dirs.push(dir);
        }
        dirs.retain(|path| path.is_dir());
        dirs.sort();
        dirs.dedup();
        dirs
    }

    fn qss_color(&self, raw: &str) -> Option<Rgb> {
        let value = raw.trim();
        if let Some(inner) = value.strip_prefix("palette(") {
            if let Some(role) = inner.strip_suffix(')') {
                return self.palette_color(role);
            }
        }
        Rgb::parse(value)
    }
}

fn palette_role_to_key(role: &str) -> Option<&'static str> {
    match role.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "text" => Some("text_color"),
        "window" => Some("window_color"),
        "windowtext" => Some("window_text_color"),
        "base" => Some("base_color"),
        "highlight" => Some("highlight_color"),
        "highlightedtext" => Some("highlighted_text_color"),
        "tooltipbase" => Some("tooltip_base_color"),
        "tooltiptext" => Some("tooltip_text_color"),
        "link" => Some("link_color"),
        "linkvisited" => Some("link_visited_color"),
        _ => None,
    }
}

fn parse_lxqt_color(raw: &str) -> Option<Rgb> {
    Rgb::parse_qt_variant(raw).or_else(|| Rgb::parse(raw))
}

fn process_running(name: &str) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let Ok(comm) = fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        if comm.trim() == name {
            return true;
        }
    }
    false
}

fn desktop_contains(needle: &str) -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|value| value.to_ascii_lowercase().contains(needle))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Temp {
        root: PathBuf,
    }

    impl Temp {
        fn new(name: &str) -> Self {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "tray-common-theme-{name}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn xdg(&self) -> Xdg {
            Xdg::new(self.root.clone())
        }

        fn config(&self, rel: &str, text: &str) {
            let path = self.root.join(".config").join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn data(&self, rel: &str, text: &str) {
            let path = self.root.join(".local/share").join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn theme_name_comes_from_config_or_override() {
        let temp = Temp::new("name");
        temp.config("lxqt/lxqt.conf", "[General]\ntheme = system\n");
        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        assert_eq!(theme.theme_name().as_deref(), Some("system"));

        let theme = theme.with_name(Some("other".into()));
        assert_eq!(theme.theme_name().as_deref(), Some("other"));

        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        assert_eq!(
            theme.with_name(Some("  ".into())).theme_name().as_deref(),
            Some("system")
        );
    }

    #[test]
    fn font_color_from_qss() {
        let temp = Temp::new("qss");
        temp.config("lxqt/lxqt.conf", "[General]\ntheme = system\n");
        temp.data(
            "lxqt/themes/system/lxqt-panel.qss",
            "Plugin > QToolButton { color: #1a1a1a; }\n",
        );
        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        assert_eq!(theme.icon_color(), Rgb::new(26, 26, 26));
    }

    #[test]
    fn font_color_falls_back_to_palette() {
        let temp = Temp::new("palette");
        temp.config("lxqt/lxqt.conf", "[General]\ntheme = system\n");
        temp.data(
            "lxqt/themes/system/lxqt-panel.qss",
            "Plugin > QToolButton { background: #fff; }\n",
        );
        temp.data(
            "lxqt/palettes/system",
            "[Palette]\nwindow_text_color = #abcdef\n",
        );
        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        assert_eq!(theme.icon_color(), Rgb::new(0xab, 0xcd, 0xef));
    }

    #[test]
    fn qss_palette_token_is_resolved() {
        let temp = Temp::new("token");
        temp.config("lxqt/lxqt.conf", "[General]\ntheme = system\n");
        temp.data(
            "lxqt/themes/system/lxqt-panel.qss",
            "Plugin > QToolButton { color: palette(window-text); }\n",
        );
        temp.data(
            "lxqt/palettes/system",
            "[Palette]\nwindow_text_color = #010203\n",
        );
        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        assert_eq!(theme.icon_color(), Rgb::new(1, 2, 3));
    }

    #[test]
    fn theme_override_changes_the_qss_directory() {
        let temp = Temp::new("override");
        temp.config("lxqt/lxqt.conf", "[General]\ntheme = system\n");
        temp.data(
            "lxqt/themes/system/lxqt-panel.qss",
            "Plugin > QToolButton { color: #ff0000; }\n",
        );
        temp.data(
            "lxqt/themes/other/lxqt-panel.qss",
            "Plugin > QToolButton { color: #0000ff; }\n",
        );
        let theme =
            Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK).with_name(Some("other".into()));
        assert_eq!(theme.icon_color(), Rgb::new(0, 0, 255));
    }

    #[test]
    fn auto_uses_waybar_background() {
        let temp = Temp::new("waybar");
        temp.config(
            "waybar/style.css",
            "window#waybar { background: #f0f0f0; }\n",
        );
        let theme = Theme::new(temp.xdg(), ColorMode::Auto, Rgb::BLACK);
        assert_eq!(theme.icon_color(), Rgb::TEXT_ON_LIGHT);
    }

    #[test]
    fn theme_mode_falls_back_to_panel_background() {
        let temp = Temp::new("fallback");
        temp.config(
            "lxqt/lxqt.conf",
            "[General]\ntheme = tray-common-test-fallback\n",
        );
        temp.data(
            "lxqt/themes/tray-common-test-fallback/lxqt-panel.qss",
            "Plugin > QToolButton { background: #fff; }\n",
        );
        temp.config(
            "waybar/style.css",
            "window#waybar { background: #101010; }\n",
        );
        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        assert_eq!(
            theme.icon_color(),
            Rgb::TEXT_ON_DARK,
            "font={:?} panel={:?}",
            theme.lxqt_font_color(),
            theme.panel_background()
        );
    }

    #[test]
    fn swaybar_background_is_parsed() {
        let temp = Temp::new("sway");
        temp.config("sway/bar", "bar {\n    background #101010\n}\n");
        let theme = Theme::new(temp.xdg(), ColorMode::Auto, Rgb::BLACK);
        assert_eq!(theme.swaybar_background(), Some(Rgb::new(0x10, 0x10, 0x10)));
    }

    #[test]
    fn fixed_ignores_the_theme() {
        let temp = Temp::new("fixed");
        let theme = Theme::new(temp.xdg(), ColorMode::Fixed, Rgb::new(1, 2, 3));
        assert_eq!(theme.icon_color(), Rgb::new(1, 2, 3));
        assert!(theme.watch_dirs().is_empty());
    }

    #[test]
    fn watch_dirs_include_existing_theme_directories() {
        let temp = Temp::new("watch");
        temp.config("lxqt/lxqt.conf", "[General]\ntheme = system\n");
        temp.config("waybar/style.css", "");
        temp.config("sway/bar", "");
        temp.data(
            "lxqt/themes/system/lxqt-panel.qss",
            "Plugin > QToolButton { color: #000; }\n",
        );
        temp.data("lxqt/palettes/system", "[Palette]\nwindow_color = #fff\n");
        let theme = Theme::new(temp.xdg(), ColorMode::Theme, Rgb::BLACK);
        let dirs = theme.watch_dirs();
        for expected in [
            temp.root.join(".config/lxqt"),
            temp.root.join(".config/waybar"),
            temp.root.join(".config/sway"),
            temp.root.join(".local/share/lxqt/themes/system"),
            temp.root.join(".local/share/lxqt/palettes"),
        ] {
            assert!(
                dirs.contains(&expected),
                "нет каталога {}",
                expected.display()
            );
        }
    }
}
