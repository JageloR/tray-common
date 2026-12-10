# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project follows [Semantic Versioning](https://semver.org/).

English | [Русский](CHANGELOG.ru.md)

## [Unreleased]

## [0.1.1] - 2026-12-10

### Fixed

- The published package no longer includes local private planning notes. The
  crate contents are limited by an explicit `include` whitelist; there are no
  code changes.

## [0.1.0] - 2026-12-09

First release.

### Added

- `color`: `Rgb`, CSS/QSS colour parsing (`#rgb`, `#rrggbb`, `rgb(...)`,
  `rgba(...)`), Qt `@Variant(...)` QColor, WCAG luminance/contrast and
  `foreground_on`.
- `qss`: UTF-8-safe CSS comment stripping, property lookup in selected rules
  (including selectors written with `{`), and Waybar/swaybar panel background
  parsing.
- `ini`: reading a key from a section of an LXQt config or palette.
- `xdg`: XDG config/data directories, first existing system file, and `~`
  expansion. Values are read once; tests inject a temporary `Xdg` instead of
  changing process environment.
- `theme`: `Theme` with `ColorMode::{Theme, Auto, Fixed}`, LXQt
  QSS/palette/theme resolution, Waybar and swaybar backgrounds, running-panel
  preference, icon colour and watch directories. The optional LXQt theme name
  is a value (`with_name`), not a thread-local.
- `watch`: inotify watch with re-arming after each event. `spawn` sets the
  initial watches synchronously and returns `io::Result<Watcher>`; the thread
  lives until process exit.
- `singleton`: `flock`-based `InstanceLock`, `lock_path`, `acquire` and
  `owner`.
- `locale`: `is_russian_locale` and `russian` with the priority
  `LANGUAGE` → `LC_ALL` → `LC_MESSAGES` → `LANG`.
- Tests for colour/QSS/INI parsing, XDG path precedence, theme lookup,
  inotify events and lock contention.
- `README.md`, `README.ru.md`, this changelog and the release/migration rules.

### Notes

- Linux only: inotify, `/proc` and `flock`.
- MSRV is 1.87, the lower of the two applications.
- The only runtime dependency is `libc`.
- The crate is statically linked into the applications; it is not a system
  shared library and has no AUR package of its own.

## Notes

- `0.1.0` was published with private planning notes in the package; `0.1.1`
  fixes the package contents.
- A small TOML helper is worth adding only if a third application needs it; the
  config schemas are intentionally not shared.
