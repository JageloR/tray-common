//! Защита от второго экземпляра через `flock`.
//!
//! Блокировку снимает ядро при завершении процесса, поэтому протухших файлов
//! не бывает. Путь не зависит от того, откуда запущен бинарник:
//! `$XDG_RUNTIME_DIR/<app>.lock`, а без него — `/tmp/<app>-<uid>.lock`.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// Открытый и заблокированный файл. Держите значение живым: закрытие файла
/// снимает блокировку.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

/// Путь lock-файла для приложения.
#[must_use]
pub fn lock_path(app: &str) -> PathBuf {
    let name = format!("{app}.lock");
    match std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|dir| !dir.trim().is_empty())
    {
        Some(dir) => Path::new(&dir).join(name),
        // Общий /tmp: имя с uid, иначе пользователи блокировали бы друг друга.
        None => std::env::temp_dir().join(format!("{app}-{}.lock", unsafe { libc::geteuid() })),
    }
}

/// `Ok(Some)` — блокировка наша, `Ok(None)` — занято другим экземпляром,
/// `Err` — файл недоступен, тогда приложение может работать без защиты.
pub fn acquire(path: &Path) -> io::Result<Option<InstanceLock>> {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        return match error.kind() {
            io::ErrorKind::WouldBlock => Ok(None),
            _ => Err(error),
        };
    }
    let _ = file.set_len(0);
    let _ = writeln!(file, "{}", std::process::id());
    Ok(Some(InstanceLock { _file: file }))
}

/// pid из lock-файла — только для сообщения о дубле.
#[must_use]
pub fn owner(path: &Path) -> Option<String> {
    let pid = std::fs::read_to_string(path).ok()?;
    let pid = pid.trim();
    (!pid.is_empty()).then(|| pid.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tray-common-lock-{name}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn second_instance_is_rejected() {
        let dir = temp_dir("second");
        let path = dir.join("app.lock");
        let first = acquire(&path)
            .expect("открытие lock-файла")
            .expect("первый экземпляр берёт блокировку");
        assert!(
            matches!(acquire(&path), Ok(None)),
            "второй экземпляр не должен её взять"
        );
        let pid = std::process::id().to_string();
        assert_eq!(owner(&path).as_deref(), Some(pid.as_str()));

        drop(first);
        assert!(
            matches!(acquire(&path), Ok(Some(_))),
            "после завершения блокировка свободна"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_directory_is_an_error_not_busy() {
        let dir = temp_dir("missing");
        let path = dir.join("gone/app.lock");
        assert!(
            acquire(&path).is_err(),
            "нет каталога — это ошибка, а не «занято»"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
