# tray-common

Shared Linux helpers for two small tray applications:
[`tray-idle-inhibitor`](https://github.com/JageloR/tray-idle-inhibitor) and
[`kb-indicator-rs`](https://github.com/JageloR/kb-indicator-rs).

English | [Русский](README.ru.md)

Status: **0.1.0 in development, not published yet.** The API is 0.x and may
change between minor versions. See [CHANGELOG.md](CHANGELOG.md) and
[Планы к следующему релизу.txt](Планы%20к%20следующему%20релизу.txt).

## Why this crate exists

Both applications need the same small pieces of Linux desktop plumbing:

- read the panel background and text colour from LXQt QSS/palette files,
  Waybar CSS and swaybar config;
- choose a readable icon colour from that background;
- watch theme files with inotify and re-read the colour only when something
  changed;
- find XDG config/data paths and expand `~/…`;
- keep a second instance from starting (`flock`);
- decide whether `--help` should be Russian.

Keeping two copies of that logic means every fix has to be made twice. This
crate is the common denominator; it is not a framework and does not own the
applications' configuration, icons or event loops.

## Scope

| Module | What it does |
| --- | --- |
| `color` | `Rgb`, CSS/QSS colour parsing, `@Variant(...)` QColor, WCAG luminance/contrast, `foreground_on`. |
| `ini` | Read a key from a section of `lxqt.conf`, `panel.conf` or an LXQt palette. |
| `qss` | Strip CSS comments, find a property in selected rules, read a Waybar/swaybar panel background. |
| `xdg` | XDG config/data directories, first existing system file, `~` expansion. |
| `theme` | `Theme`: LXQt theme/palette/QSS, Waybar, swaybar, panel preference, icon colour, watch directories. |
| `watch` | `spawn`: inotify watch with re-arming after each event; returns `io::Result<Watcher>`. |
| `singleton` | `lock_path`, `acquire`, `owner`: `flock`-based single-instance lock. |
| `locale` | `is_russian_locale`, `russian`: `LANGUAGE` → `LC_ALL` → `LC_MESSAGES` → `LANG`. |

Public re-exports: `Rgb`, `ColorMode`, `Theme`, `Xdg`, `Watcher`,
`InstanceLock`, `acquire`, `lock_path`, `owner`, `russian`,
`is_russian_locale`.

Colour parsing understands `#rgb`, `#rrggbb`, `rgb(...)`, `rgba(...)` and Qt
`@Variant(...)` QColor. Named CSS colours and 8-digit alpha forms are not
resolved; the themes used by the applications write hex or `rgb(...)`.

## What is deliberately not shared

- Configuration structs, defaults, validation and TOML layer merging. The two
  applications have different keys and different error policies.
- Icon drawing, fonts, image formats and ARGB conversion. The crate returns an
  `Rgb`; the application decides how to paint it.
- Wayland, keyboard layout, MPRIS, logind, tray menus and argument parsing.
- Logging. Library functions return `Option` or `io::Result`; the application
  writes the journal message.
- Application names and lock-file names. `lock_path("app")` is generic.

## Usage

```toml
[dependencies]
tray-common = "0.1"
```

```rust
use tray_common::{ColorMode, Rgb, Theme, Xdg};

let theme = Theme::new(Xdg::from_env(), ColorMode::Theme, Rgb::WHITE)
    .with_name(config.color.theme.clone());

let icon_color = theme.icon_color();
let dirs = theme.watch_dirs();
```

The icon colour is chosen in this order:

1. `ColorMode::Fixed` — the configured colour.
2. `ColorMode::Theme` — the LXQt theme's panel font colour (`Plugin >
   QToolButton` → `LXQtPanel` → `#BackgroundWidget` → palette
   `window_text_color`); if that is not defined, fall back to the panel
   background; if there is no background, white.
3. `ColorMode::Auto` — black/white by the panel background; no theme font.

The panel background is taken from the panel that is actually running
(`lxqt-panel` or `waybar` in `/proc`); `XDG_CURRENT_DESKTOP` is only a
tie-breaker. Without a running panel the order is Waybar → swaybar → LXQt.

Watching is deliberately separate from the colour logic:

```rust
use std::sync::mpsc;

let (tx, rx) = mpsc::channel();
let watch_theme = theme.clone();
let watcher = tray_common::watch::spawn(
    move || watch_theme.watch_dirs(),
    move || {
        let _ = tx.send(());
    },
)?;
// Keep `watcher` alive. The thread lives until the process exits.
```

`spawn` sets the initial watches before it returns, so a file written right
after the call is not lost. It returns `Err` when inotify cannot be
initialised or, when the list is non-empty, no directory could be watched; the application can log that and
continue with `SIGHUP` as a manual fallback. Re-arming after an event is
best-effort and does not stop an existing watch.

## Build and test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo doc --no-deps
```

The inotify test needs Linux. `cargo test` also runs the doctest from
`src/lib.rs`.

The crate declares `rust-version = "1.87"` (the lower of the two
applications). The local development toolchain may be newer; CI or a release
check should build with 1.87 before tagging. Do not use language or standard
library features newer than 1.87 without bumping both applications first.

## How the applications depend on it

### The short version

A Rust library is a **compile-time source dependency**, not a system shared
library. `tray-common` is compiled into each application binary and statically
linked. There is no `tray-common.so` at runtime, no `depends=tray-common` in
AUR, and no need to install the library separately before installing an
application.

`cargo install tray-common` is not the installation mechanism: the crate has no
binary, and installing a library into a system prefix is not how Cargo
resolves dependencies. What matters is the crate source in the Cargo registry
(or a path/git/vendored source) and the version in `Cargo.lock`.

### Recommended: crates.io

1. Publish `tray-common` to crates.io.
2. In each application: `tray-common = "0.1"` and commit `Cargo.lock`.
3. AUR builds the application from its tag tarball; `cargo fetch --locked`
   downloads `tray-common` from crates.io during `prepare()`. The application's
   `source=()` and `sha256sums=()` still contain only the application tarball.
4. The binary embeds the library code. Running the application does not need
   the crate installed.

This keeps the AUR package self-contained from the user's point of view and
gives Cargo a checksum for the library through `Cargo.lock`.

### During development: path dependency

While changing the library and an application together, point the application
at the working copy. Keep this out of release commits:

```toml
[dependencies]
tray-common = { path = "../tray-common", version = "0.1" }
```

or, if the committed manifest must stay on the registry version, use a
temporary `[patch.crates-io]` block:

```toml
[patch.crates-io]
tray-common = { path = "../tray-common" }
```

A path dependency outside the application tarball **will not resolve** in an
AUR build. Before tagging, remove the path/patch, run `cargo update -p
tray-common`, and verify with a clean clone:

```sh
cargo build --release --locked
cargo test --locked
```

### AUR

The application's `PKGBUILD` does not change its dependency list. The existing
pattern is enough:

```sh
prepare() {
  cd "$srcdir/$pkgname-$pkgver"
  cargo fetch --locked --target "$CARCH-unknown-linux-gnu"
}

build() {
  cd "$srcdir/$pkgname-$pkgver"
  cargo build --frozen --release --locked
}
```

`makedepends=('cargo')` remains; `depends` does not gain `tray-common`.
`cargo fetch` retrieves the crate into the build user's Cargo cache, and
`--frozen --locked` prevents a silent version change.

### "The dependency is already installed" — what that means

| What is present | Does Cargo use it? |
| --- | --- |
| Crate source in `~/.cargo/registry`, matching `Cargo.lock` | Yes; Cargo can reuse the unpacked source. A clean chroot has its own cache and will fetch again. |
| `cargo install tray-common` | No. That installs binaries; this crate has none. |
| Distro package containing a Rust `.rlib` | No. Cargo does not resolve system `.rlib` files. |
| Distro package containing a C-ABI `.so` | No. These applications do not link such a library. |
| `vendor/` directory inside the application source, with source replacement | Yes, with `--offline`; the application tarball must include it. |

If an application is already installed and only `tray-common` was updated, the
installed binary does **not** change. Rebuild and reinstall the application.
Because the library is statically linked, two applications may safely use
different `tray-common` versions at the same time.

### Alternatives and why they are not the default

- **Git dependency pinned to a tag or revision.** Works, and AUR can fetch it,
  but the source is outside the application tarball and outside crates.io
  checksums. Use only as a temporary bridge before the first crates.io release.
- **Vendoring (`cargo vendor`) inside each application tarball.** Makes offline
  builds possible, but duplicates the library source in both repositories and
  turns every library fix into two manual vendor updates. Use only for
  air-gapped builds.
- **A workspace/monorepo.** Would make path dependencies natural, but requires
  merging the two application repositories and changing their release/AUR
  layout. Not planned for 0.1.
- **A system shared library with a C ABI.** Rust has no stable ABI; this would
  need `extern "C"`, a `-sys` crate, `pkg-config`, a soname and rebuilds on
  every ABI change. Unnecessary for two Rust binaries. Revisit only if a
  non-Rust consumer appears.

## Versioning and release order

- Semantic Versioning. While the major version is 0, a minor bump may contain
  breaking changes; patch releases are fixes only.
- Applications use `tray-common = "0.1"` (Cargo's caret range: `>=0.1.0,
  <0.2.0`) and commit `Cargo.lock`.
- Release the library first, then the applications:
  1. `tray-common`: update `CHANGELOG`, run tests/clippy, tag `0.1.0`, run
     `cargo publish --dry-run`, then `cargo publish`.
  2. Applications: update the dependency/lock, adapt code, run tests, tag and
     release.
  3. AUR: update the application source checksum; no library package.
- A library patch (`0.1.1`) requires an application rebuild to reach users.
  Update the lock (`cargo update -p tray-common`), then release the application
  or bump its `pkgrel` if only the lock changed.
- Never edit a published version; publish a new patch instead. A bad release
  can be yanked, but users with a lockfile keep it until they update.

## Behaviour changes to expect during migration

The common implementation follows the XDG specification more closely than the
current copies, and it unifies a few differences:

- `XDG_DATA_HOME` defaults to `~/.local/share`; `XDG_DATA_DIRS` defaults to
  `/usr/local/share:/usr/share`. The applications currently add `/usr/share`
  but not the default `~/.local/share` (when `XDG_DATA_HOME` is unset) or
  `/usr/local/share`, so a user-installed LXQt theme may become visible.
- `panel_background` includes swaybar in both applications. `kb-indicator-rs`
  currently has no swaybar fallback.
- `Rgb::parse` rejects `url(...)` and gradients explicitly in both
  applications; `tray-idle-inhibitor` currently accepts some of them as
  unparseable values later.
- `Theme` owns the optional theme name. The thread-local `set_theme` from
  `tray-idle-inhibitor` is replaced by `Theme::with_name(...)`.
- `watch::spawn` returns `io::Result<Watcher>` instead of printing to stderr.
  The application decides how to report a failed watch.
- `locale::russian` checks `LANGUAGE` first, so `LANGUAGE=en:ru` is English
  even when `LANG=ru_RU.UTF-8`.
- Luminance uses `f64`; the applications convert the result to their own
  `f32`/`Rgba` types.

## Design rules

- Linux only (inotify, `/proc`, `flock`).
- No application names, no logging, no global mutable state.
- Prefer `Option`/`io::Result` over panics; malformed theme files are skipped.
- Inject `Xdg`; do not read environment variables inside parsers. Tests use
  temporary directories, not `std::env::set_var`.
- Keep dependencies minimal: `libc` is the only runtime dependency in 0.1.
- Public API is documented and follows SemVer. New modules are added only when
  both applications need them.
- `unsafe` is limited to libc calls (`inotify`, `flock`, `geteuid`).

## Migration plan

1. Publish `tray-common` 0.1.0.
2. Migrate `tray-idle-inhibitor`: replace `theme.rs`, `theme_watch.rs`, the
   lock functions and locale helpers; keep its `Config`; run the full test
   suite and compare icon colours on the available LXQt themes.
3. Migrate `kb-indicator-rs`: replace the theme/QSS functions in `main.rs`,
   the lock functions and locale helpers; keep its `Config` and icon drawing.
4. Release both applications with the dependency and update their AUR
   packages.
5. Remove the duplicated code and tests from both repositories only after the
   migrated versions pass.

The detailed checklist, open questions and release commands are in
[Планы к следующему релизу.txt](Планы%20к%20следующему%20релизу.txt).

## License

MIT. See [LICENSE](LICENSE).
