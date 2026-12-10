//! Пути XDG и подстановка `~`.
//!
//! Значения читаются один раз в [`Xdg::from_env`]; тесты и повторные запуски
//! могут собрать [`Xdg`] через [`Xdg::new`] и `with_*` — глобальные переменные
//! окружения при этом не трогаются.
//!
//! Спецификация XDG требует абсолютных путей. Относительные значения
//! игнорируются и заменяются значениями по умолчанию; это лучше, чем молча
//! писать конфиг в каталог запуска.

use std::env;
use std::path::{Path, PathBuf};

/// Каталоги XDG, нужные трей-приложениям.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xdg {
    home: Option<PathBuf>,
    config_home: PathBuf,
    config_dirs: Vec<PathBuf>,
    data_home: PathBuf,
    data_dirs: Vec<PathBuf>,
}

impl Xdg {
    /// Прочитать окружение процесса.
    #[must_use]
    pub fn from_env() -> Self {
        let home = env_path("HOME");
        let mut xdg = home
            .as_ref()
            .map_or_else(Self::empty, |home| Self::new(home.clone()));

        if let Some(value) = env_abs("XDG_CONFIG_HOME") {
            xdg.config_home = value;
        }
        if let Some(value) = env_abs("XDG_DATA_HOME") {
            xdg.data_home = value;
        }
        if let Some(dirs) = env_dirs("XDG_CONFIG_DIRS") {
            xdg.config_dirs = dirs;
        }
        if let Some(dirs) = env_dirs("XDG_DATA_DIRS") {
            xdg.data_dirs = dirs;
        }
        xdg.ensure_usr_share();
        xdg
    }

    /// Каталоги по умолчанию для данного домашнего каталога:
    /// `~/.config`, `/etc/xdg`, `~/.local/share`, `/usr/local/share:/usr/share`.
    #[must_use]
    pub fn new(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            config_home: home.join(".config"),
            data_home: home.join(".local/share"),
            config_dirs: vec![PathBuf::from("/etc/xdg")],
            data_dirs: vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share"),
            ],
            home: Some(home),
        }
    }

    /// Без домашнего каталога: пути конфигурации пустые, системные — по
    /// умолчанию. Нужен только для окружений без `HOME`.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            home: None,
            config_home: PathBuf::new(),
            config_dirs: vec![PathBuf::from("/etc/xdg")],
            data_home: PathBuf::new(),
            data_dirs: vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share"),
            ],
        }
    }

    #[must_use]
    pub fn with_config_home(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_home = path.into();
        self
    }

    #[must_use]
    pub fn with_config_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.config_dirs = dirs;
        self
    }

    #[must_use]
    pub fn with_data_home(mut self, path: impl Into<PathBuf>) -> Self {
        self.data_home = path.into();
        self
    }

    #[must_use]
    pub fn with_data_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.data_dirs = dirs;
        self.ensure_usr_share();
        self
    }

    #[must_use]
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    #[must_use]
    pub fn config_home(&self) -> &Path {
        &self.config_home
    }

    #[must_use]
    pub fn config_dirs(&self) -> &[PathBuf] {
        &self.config_dirs
    }

    #[must_use]
    pub fn data_home(&self) -> &Path {
        &self.data_home
    }

    #[must_use]
    pub fn data_dirs(&self) -> &[PathBuf] {
        &self.data_dirs
    }

    /// Путь в пользовательском каталоге конфигурации.
    #[must_use]
    pub fn config_path(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.config_home.join(rel)
    }

    /// Пользовательский файл приложения: `$XDG_CONFIG_HOME/<app>/<file>`.
    #[must_use]
    pub fn user_config(&self, app: &str, file: &str) -> PathBuf {
        self.config_path(Path::new(app).join(file))
    }

    /// Все кандидаты в системных каталогах, в порядке приоритета.
    #[must_use]
    pub fn system_paths(&self, rel: impl AsRef<Path>) -> Vec<PathBuf> {
        let rel = rel.as_ref();
        self.config_dirs.iter().map(|dir| dir.join(rel)).collect()
    }

    /// Первый существующий файл в `$XDG_CONFIG_DIRS`.
    #[must_use]
    pub fn system_file(&self, rel: impl AsRef<Path>) -> Option<PathBuf> {
        self.system_paths(rel)
            .into_iter()
            .find(|path| path.is_file())
    }

    /// Первый существующий системный файл приложения.
    #[must_use]
    pub fn system_config(&self, app: &str, file: &str) -> Option<PathBuf> {
        self.system_file(Path::new(app).join(file))
    }

    /// Все кандидаты в каталогах данных: сначала пользовательский, затем
    /// системные.
    #[must_use]
    pub fn data_paths(&self, rel: impl AsRef<Path>) -> Vec<PathBuf> {
        let rel = rel.as_ref();
        let mut paths = Vec::new();
        if !self.data_home.as_os_str().is_empty() {
            paths.push(self.data_home.join(rel));
        }
        paths.extend(self.data_dirs.iter().map(|dir| dir.join(rel)));
        paths
    }

    /// Первый существующий файл в каталогах данных.
    #[must_use]
    pub fn data_file(&self, rel: impl AsRef<Path>) -> Option<PathBuf> {
        self.data_paths(rel).into_iter().find(|path| path.is_file())
    }

    /// Раскрыть `~` и `~/…` в домашний каталог. `~user/…` не поддерживается
    /// и возвращается как есть.
    #[must_use]
    pub fn expand_home(&self, value: &str) -> PathBuf {
        let value = value.trim();
        if value == "~" {
            if let Some(home) = &self.home {
                return home.clone();
            }
        }
        if let Some(rest) = value.strip_prefix("~/") {
            if let Some(home) = &self.home {
                return home.join(rest);
            }
        }
        PathBuf::from(value)
    }

    fn ensure_usr_share(&mut self) {
        let usr_share = Path::new("/usr/share");
        if !self.data_dirs.iter().any(|dir| dir.as_path() == usr_share) {
            self.data_dirs.push(usr_share.to_path_buf());
        }
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    let value = env::var_os(key)?;
    (!value.is_empty()).then(|| PathBuf::from(value))
}

fn env_abs(key: &str) -> Option<PathBuf> {
    env_path(key).filter(|path| path.is_absolute())
}

fn env_dirs(key: &str) -> Option<Vec<PathBuf>> {
    let raw = env::var_os(key)?;
    let dirs: Vec<PathBuf> = env::split_paths(&raw)
        .filter(|path| !path.as_os_str().is_empty() && path.is_absolute())
        .collect();
    (!dirs.is_empty()).then_some(dirs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "tray-common-xdg-{name}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_follow_the_specification() {
        let xdg = Xdg::new("/home/u");
        assert_eq!(
            xdg.config_path("lxqt/lxqt.conf"),
            PathBuf::from("/home/u/.config/lxqt/lxqt.conf")
        );
        assert_eq!(
            xdg.user_config("app", "config.toml"),
            PathBuf::from("/home/u/.config/app/config.toml")
        );
        assert_eq!(
            xdg.data_paths("lxqt/palettes"),
            vec![
                PathBuf::from("/home/u/.local/share/lxqt/palettes"),
                PathBuf::from("/usr/local/share/lxqt/palettes"),
                PathBuf::from("/usr/share/lxqt/palettes"),
            ]
        );
    }

    #[test]
    fn system_file_is_the_first_existing_one() {
        let root = temp_dir("system");
        let one = root.join("one");
        let two = root.join("two");
        std::fs::create_dir_all(one.join("app")).unwrap();
        std::fs::create_dir_all(two.join("app")).unwrap();
        std::fs::write(two.join("app/config.toml"), "x = 1\n").unwrap();

        let xdg = Xdg::new(root.clone()).with_config_dirs(vec![one, two.clone()]);
        assert_eq!(
            xdg.system_config("app", "config.toml"),
            Some(two.join("app/config.toml"))
        );
        assert_eq!(xdg.system_config("app", "missing.toml"), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expand_home_only_understands_the_current_user() {
        let xdg = Xdg::new("/home/u");
        assert_eq!(xdg.expand_home("~"), PathBuf::from("/home/u"));
        assert_eq!(xdg.expand_home("~/a/b"), PathBuf::from("/home/u/a/b"));
        assert_eq!(xdg.expand_home("~other/a"), PathBuf::from("~other/a"));
        assert_eq!(xdg.expand_home("rel/a"), PathBuf::from("rel/a"));
    }

    #[test]
    fn empty_has_no_user_paths() {
        let xdg = Xdg::empty();
        assert_eq!(xdg.home(), None);
        assert_eq!(
            xdg.config_path("app/config.toml"),
            PathBuf::from("app/config.toml")
        );
        assert_eq!(
            xdg.data_paths("x"),
            vec![
                PathBuf::from("/usr/local/share/x"),
                PathBuf::from("/usr/share/x"),
            ]
        );
    }
}
