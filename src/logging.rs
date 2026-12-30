use chrono::Local;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

pub struct Logger {
    path: PathBuf,
    max_bytes: u64,
    enabled: AtomicBool,
    lock: Mutex<()>,
}

impl Logger {
    pub fn new(path: PathBuf, max_bytes: u64, enabled: bool) -> Self {
        Self {
            path,
            max_bytes: max_bytes.max(1024),
            enabled: AtomicBool::new(enabled),
            lock: Mutex::new(()),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    pub fn log(&self, level: LogLevel, component: &str, message: &str) {
        if !self.enabled.load(Ordering::Acquire) {
            return;
        }

        let Ok(_guard) = self.lock.lock() else {
            return;
        };

        let _ = self.write_line_inner(level, component, message);
    }

    fn write_line_inner(&self, level: LogLevel, component: &str, message: &str) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        if let Ok(meta) = fs::metadata(&self.path) {
            if meta.len() >= self.max_bytes {
                let backup = rotated_path(&self.path);
                let _ = fs::remove_file(&backup);
                let _ = fs::rename(&self.path, &backup);
            }
        }

        let mut file: File = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;

        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        writeln!(
            file,
            "[{timestamp}] [{}] [{component}] {message}",
            level.as_str()
        )?;
        Ok(())
    }

    pub fn flush_if_unlocked(&self) {
        if let Ok(_guard) = self.lock.try_lock() {
            if let Ok(file) = OpenOptions::new().append(true).open(&self.path) {
                let _ = file.sync_data();
            }
        }
    }
}

pub fn rotated_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".1");
    PathBuf::from(os)
}

pub fn default_log_path(game_dir: &Path) -> PathBuf {
    game_dir.join("howa").join("howa.log")
}

static GLOBAL_LOGGER: OnceLock<Logger> = OnceLock::new();

pub fn init_global(path: PathBuf, enabled: bool) {
    let logger = GLOBAL_LOGGER.get_or_init(|| Logger::new(path, MAX_LOG_BYTES, enabled));
    logger.set_enabled(enabled);
}

pub fn set_global_enabled(enabled: bool) {
    if let Some(logger) = GLOBAL_LOGGER.get() {
        logger.set_enabled(enabled);
    }
}

pub fn flush_global_nonblocking() {
    if let Some(logger) = GLOBAL_LOGGER.get() {
        logger.flush_if_unlocked();
    }
}

pub fn info(component: &str, message: impl AsRef<str>) {
    if let Some(logger) = GLOBAL_LOGGER.get() {
        logger.log(LogLevel::Info, component, message.as_ref());
    }
}

pub fn warn(component: &str, message: impl AsRef<str>) {
    if let Some(logger) = GLOBAL_LOGGER.get() {
        logger.log(LogLevel::Warn, component, message.as_ref());
    }
}

pub fn error(component: &str, message: impl AsRef<str>) {
    if let Some(logger) = GLOBAL_LOGGER.get() {
        logger.log(LogLevel::Error, component, message.as_ref());
    }
}
