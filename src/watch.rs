//! Наблюдение за файлами темы через inotify.
//!
//! Таймера нет: изменился файл темы — пришло событие, приложение перечитывает
//! цвет и обновляет иконку, только если он действительно другой.
//!
//! Наблюдение идёт в отдельном потоке: `inotify` блокирующий, а рантайм
//! `current_thread` не должен ждать файловых событий. Поток завершается
//! вместе с процессом; [`Watcher`] можно просто держать в переменной.

use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

/// События, которыми заканчивается сохранение файла: часть редакторов
/// пишет через временный файл и `rename`, часть — через `truncate`+запись.
const MASK: u32 = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE;

/// Живое наблюдение. Поток работает до завершения процесса; значение держит
/// его handle и счётчик открытых каталогов. `Drop` не останавливает поток —
/// отдельного механизма остановки в 0.1 нет.
#[derive(Debug)]
pub struct Watcher {
    _thread: Option<JoinHandle<()>>,
    watched: usize,
}

impl Watcher {
    /// Был ли запущен поток. `false`, если каталогов не было вовсе.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self._thread.is_some()
    }

    /// Сколько каталогов удалось открыть при старте.
    #[must_use]
    pub fn watched(&self) -> usize {
        self.watched
    }
}

/// Запустить наблюдение за каталогами.
///
/// `dirs` вызывается при старте и после каждого события: смена темы может
/// добавить каталог, который иначе остался бы без наблюдения. Пустой список —
/// наблюдать нечего, возвращается неактивный [`Watcher`].
///
/// Ошибки запуска (`inotify_init1`, ни одного доступного каталога, поток не
/// создался) возвращаются вызывающему: приложение само решает, писать ли в
/// журнал и продолжать ли без хука. Ошибки повторной установки наблюдений
/// после события не фатальны и игнорируются — старые наблюдения продолжают
/// работать.
pub fn spawn(
    dirs: impl Fn() -> Vec<PathBuf> + Send + 'static,
    notify: impl Fn() + Send + 'static,
) -> io::Result<Watcher> {
    let initial = dirs();
    if initial.is_empty() {
        return Ok(Watcher {
            _thread: None,
            watched: 0,
        });
    }

    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let watched = add_watches(&fd, &initial);
    if watched == 0 {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no theme directory could be watched",
        ));
    }

    let thread = std::thread::Builder::new()
        .name("tray-theme-watch".into())
        .spawn(move || run(fd, dirs, notify))?;
    Ok(Watcher {
        _thread: Some(thread),
        watched,
    })
}

fn run(fd: OwnedFd, dirs: impl Fn() -> Vec<PathBuf>, notify: impl Fn()) {
    let mut buf = [0u8; 8192];
    loop {
        let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            // Сигнал (например, SIGHUP) прерывает read; это не повод бросать
            // наблюдение и оставаться без событий темы до перезапуска.
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if n == 0 {
            break;
        }
        notify();
        // Смена темы могла добавить каталог: пересобираем наблюдения.
        let _ = add_watches(&fd, &dirs());
        // Одно сохранение даёт пачку событий; даём им собраться, чтобы
        // не перечитывать тему несколько раз подряд.
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Добавляет наблюдения за каталогами; уже открытые повторно не дублируются.
fn add_watches(fd: &OwnedFd, dirs: &[PathBuf]) -> usize {
    let mut watched = 0;
    for dir in dirs {
        let Ok(path) = CString::new(dir.as_os_str().as_encoded_bytes()) else {
            continue;
        };
        if unsafe { libc::inotify_add_watch(fd.as_raw_fd(), path.as_ptr(), MASK) } >= 0 {
            watched += 1;
        }
    }
    watched
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tray-common-watch-{name}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn file_change_sends_event() {
        let dir = temp_dir("event");
        let (tx, rx) = mpsc::channel();
        let watch_dir = dir.clone();
        let watcher = spawn(
            move || vec![watch_dir.clone()],
            move || {
                let _ = tx.send(());
            },
        )
        .expect("наблюдение должно запуститься");
        assert!(watcher.is_active());
        assert_eq!(watcher.watched(), 1);

        std::fs::write(dir.join("lxqt.conf"), "theme = x\n").unwrap();
        rx.recv_timeout(Duration::from_secs(5))
            .expect("inotify не сообщил об изменении файла");
        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_list_is_not_an_error() {
        let watcher = spawn(Vec::<PathBuf>::new, || {}).expect("пустой список — не ошибка");
        assert!(!watcher.is_active());
        assert_eq!(watcher.watched(), 0);
    }

    #[test]
    fn missing_directory_is_an_error() {
        let dir = temp_dir("missing");
        let missing = dir.join("does-not-exist");
        let result = spawn(move || vec![missing.clone()], || {});
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
