//! Общие части трей-приложений `tray-idle-inhibitor` и `kb-indicator-rs`.
//!
//! Библиотека намеренно узкая: цвет иконки по теме панели, inotify-хук темы,
//! пути XDG, защита от второго экземпляра и выбор русского языка. Схемы
//! конфигов, отрисовка иконок и работа с Wayland/MPRIS остаются в приложениях.
//!
//! ```
//! use tray_common::{ColorMode, Rgb, Theme, Xdg};
//!
//! let theme = Theme::new(Xdg::from_env(), ColorMode::Theme, Rgb::WHITE);
//! let color = theme.icon_color();
//! assert!(color.r <= 255);
//! ```
//!
//! Библиотека только для Linux: inotify, `/proc` и `flock`.

#![cfg_attr(not(target_os = "linux"), allow(unused))]

#[cfg(not(target_os = "linux"))]
compile_error!("tray-common supports Linux only");

pub mod color;
pub mod ini;
pub mod locale;
pub mod qss;
pub mod singleton;
pub mod theme;
pub mod watch;
pub mod xdg;

pub use color::Rgb;
pub use locale::{is_russian_locale, russian};
pub use singleton::{acquire, lock_path, owner, InstanceLock};
pub use theme::{ColorMode, Theme};
pub use watch::{spawn, Watcher};
pub use xdg::Xdg;
