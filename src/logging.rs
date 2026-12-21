//! 文件日志：追加写 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`，写失败静默忽略，不影响主流程。
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

struct FileLogger {
    file: Mutex<File>,
    started: Instant,
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let elapsed_ms = self.started.elapsed().as_millis();
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(
                file,
                "{} [+{:>6} ms] {:<5} {}",
                format_timestamp(now),
                elapsed_ms,
                record.level(),
                record.args()
            );
            let _ = file.flush();
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

pub(crate) fn default_log_path() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir)
            .join("FloatLite")
            .join("logs")
            .join("floatlite.log"),
        _ => std::env::temp_dir().join("floatlite.log"),
    }
}

/// 初始化文件日志。日志只写本地文件，不包含密钥或 IPC 原始内容。
pub(crate) fn init(path: Option<PathBuf>, started: Instant) -> Result<PathBuf, String> {
    let path = path.unwrap_or_else(default_log_path);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("创建日志目录 {} 失败：{err}", parent.display()))?;
        }
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|err| format!("打开日志文件 {} 失败：{err}", path.display()))?;
    log::set_boxed_logger(Box::new(FileLogger {
        file: Mutex::new(file),
        started,
    }))
    .map_err(|err| format!("安装日志记录器失败：{err}"))?;
    log::set_max_level(LevelFilter::Info);
    Ok(path)
}

fn format_timestamp(duration: Duration) -> String {
    let secs = duration.as_secs();
    let millis = duration.subsec_millis();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_from_days(days: u64) -> (u64, u32, u32) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_epoch() {
        assert_eq!(
            format_timestamp(Duration::from_millis(0)),
            "1970-01-01T00:00:00.000Z"
        );
    }

    #[test]
    fn formats_leap_day_and_millis() {
        assert_eq!(
            format_timestamp(Duration::from_millis(1_709_164_800_123)),
            "2024-02-29T00:00:00.123Z"
        );
    }
}
