use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

const MAX_LOG_ENTRIES: usize = 1000;
const MAX_LOG_FILE_BYTES: u64 = 5 * 1024 * 1024; // 5 MB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLogEntry {
    pub ts: String,
    pub level: String, // "INFO" | "WARN" | "ERROR" | "DEBUG"
    pub source: String,
    pub message: String,
}

static LOG_BUFFER: OnceLock<Mutex<VecDeque<AppLogEntry>>> = OnceLock::new();

fn log_buffer() -> &'static Mutex<VecDeque<AppLogEntry>> {
    LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)))
}

pub fn log_file_path() -> PathBuf {
    crate::launcher::default_state_dir().join("avalaunch.log")
}

pub fn record(
    app: Option<&AppHandle>,
    level: &str,
    source: &str,
    message: impl Into<String>,
) -> AppLogEntry {
    let entry = AppLogEntry {
        ts: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        level: level.to_ascii_uppercase(),
        source: source.to_string(),
        message: message.into(),
    };

    {
        let mut buf = log_buffer().lock().unwrap();
        if buf.len() >= MAX_LOG_ENTRIES {
            buf.pop_front();
        }
        buf.push_back(entry.clone());
    }

    let path = log_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_FILE_BYTES {
            let backup = path.with_extension("log.old");
            let _ = fs::rename(&path, backup);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "[{}] [{}] [{}] {}",
            entry.ts, entry.level, entry.source, entry.message
        );
    }

    if let Some(handle) = app {
        let _ = handle.emit("app-log", entry.clone());
    }

    entry
}

pub fn get_logs() -> Vec<AppLogEntry> {
    log_buffer().lock().unwrap().iter().cloned().collect()
}

pub fn clear_logs() -> Result<(), String> {
    log_buffer().lock().unwrap().clear();
    let path = log_file_path();
    if path.exists() {
        let _ = fs::write(&path, "");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_retrieves_entries() {
        let entry = record(None, "info", "test-unit", "hello logger");
        assert_eq!(entry.level, "INFO");
        assert_eq!(entry.source, "test-unit");
        let logs = get_logs();
        assert!(logs.iter().any(|e| e.message == "hello logger"));
    }
}
