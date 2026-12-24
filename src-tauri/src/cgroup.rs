use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

#[derive(Debug, Clone)]
pub struct ResourceLimits {
    pub tag: &'static str,
    pub memory_high: String,
    pub memory_max: String,
    pub cpu_quota: String,
    pub timeout_secs: u64,
    pub max_stdout_bytes: usize,
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
struct LocalLimitsOverride {
    memory_high: Option<String>,
    memory_max: Option<String>,
    cpu_quota: Option<String>,
}

fn load_local_override() -> LocalLimitsOverride {
    let mut ov = LocalLimitsOverride::default();
    if let Ok(home) = std::env::var("HOME") {
        let path = std::path::PathBuf::from(home).join(".config/avalaunch/limits.json");
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(parsed) = serde_json::from_str::<LocalLimitsOverride>(&raw) {
                ov = parsed;
            }
        }
    }
    if let Ok(v) = std::env::var("AVALAUNCH_MEMORY_HIGH") {
        if !v.trim().is_empty() {
            ov.memory_high = Some(v.trim().to_string());
        }
    }
    if let Ok(v) = std::env::var("AVALAUNCH_MEMORY_MAX") {
        if !v.trim().is_empty() {
            ov.memory_max = Some(v.trim().to_string());
        }
    }
    if let Ok(v) = std::env::var("AVALAUNCH_CPU_QUOTA") {
        if !v.trim().is_empty() {
            ov.cpu_quota = Some(v.trim().to_string());
        }
    }
    ov
}

impl ResourceLimits {
    pub fn search() -> Self {
        let ov = load_local_override();
        Self {
            tag: "search",
            memory_high: ov.memory_high.unwrap_or_else(|| "1536M".to_string()),
            memory_max: ov.memory_max.unwrap_or_else(|| "2G".to_string()),
            cpu_quota: ov.cpu_quota.unwrap_or_else(|| "150%".to_string()),
            timeout_secs: 15,
            max_stdout_bytes: 8 * 1024 * 1024, // 8 MB cap on raw nix search JSON
        }
    }

    pub fn eval() -> Self {
        let ov = load_local_override();
        Self {
            tag: "eval",
            memory_high: ov.memory_high.unwrap_or_else(|| "2G".to_string()),
            memory_max: ov.memory_max.unwrap_or_else(|| "3G".to_string()),
            cpu_quota: ov.cpu_quota.unwrap_or_else(|| "150%".to_string()),
            timeout_secs: 20,
            max_stdout_bytes: 16 * 1024 * 1024, // 16 MB cap
        }
    }

    pub fn build_or_run(tag: &'static str) -> Self {
        let ov = load_local_override();
        Self {
            tag,
            memory_high: ov.memory_high.unwrap_or_else(|| "4G".to_string()),
            memory_max: ov.memory_max.unwrap_or_else(|| "6G".to_string()),
            cpu_quota: ov.cpu_quota.unwrap_or_else(|| "200%".to_string()),
            timeout_secs: 0,
            max_stdout_bytes: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveJob {
    pub unit: Option<String>,
    pub pid: Option<u32>,
    pub cancelled: Arc<AtomicBool>,
}

static UNIT_COUNTER: AtomicU64 = AtomicU64::new(1);
static SYSTEMD_RUN_AVAILABLE: OnceLock<bool> = OnceLock::new();

pub fn systemd_run_user_available() -> bool {
    *SYSTEMD_RUN_AVAILABLE.get_or_init(|| {
        std::process::Command::new("systemd-run")
            .args([
                "--user",
                "--scope",
                "-p",
                "MemoryMax=64M",
                "--quiet",
                "--",
                "true",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    })
}

pub fn build_scoped_command(
    program: &str,
    args: &[&str],
    limits: &ResourceLimits,
) -> (Command, Option<String>) {
    let use_systemd = systemd_run_user_available();
    let (mut cmd, unit) = if use_systemd {
        let id = UNIT_COUNTER.fetch_add(1, Ordering::Relaxed);
        let unit_name = format!("avalaunch-{}-{}-{}.scope", limits.tag, std::process::id(), id);
        let mut c = Command::new("systemd-run");
        c.args([
            "--user",
            "--scope",
            "--unit",
            &unit_name,
            "--quiet",
            "-p",
            &format!("MemoryHigh={}", limits.memory_high),
            "-p",
            &format!("MemoryMax={}", limits.memory_max),
            "-p",
            "MemorySwapMax=0",
            "-p",
            &format!("CPUQuota={}", limits.cpu_quota),
            "--",
            program,
        ]);
        c.args(args);
        (c, Some(unit_name))
    } else {
        let mut c = Command::new(program);
        c.args(args);
        (c, None)
    };

    cmd.env_remove("LD_LIBRARY_PATH")
        .env_remove("LIBRARY_PATH")
        .env_remove("NIX_LDFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("GIO_MODULE_DIR");

    (cmd, unit)
}

pub fn stop_scope_and_pid(unit: Option<&str>, pid: Option<u32>) {
    if let Some(u) = unit {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "stop", u])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    if let Some(p) = pid {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &p.to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

pub fn cancel_active_job(slot: &Mutex<Option<ActiveJob>>) {
    let prev = slot.lock().unwrap().take();
    if let Some(job) = prev {
        job.cancelled.store(true, Ordering::SeqCst);
        stop_scope_and_pid(job.unit.as_deref(), job.pid);
    }
}

pub fn register_active_job(
    slot: &Mutex<Option<ActiveJob>>,
    unit: Option<String>,
    pid: Option<u32>,
) -> Arc<AtomicBool> {
    cancel_active_job(slot);
    let cancelled = Arc::new(AtomicBool::new(false));
    *slot.lock().unwrap() = Some(ActiveJob {
        unit,
        pid,
        cancelled: cancelled.clone(),
    });
    cancelled
}

pub fn clear_active_job(slot: &Mutex<Option<ActiveJob>>, pid: Option<u32>) {
    let mut guard = slot.lock().unwrap();
    if let Some(ref cur) = *guard {
        if cur.pid == pid {
            *guard = None;
        }
    }
}

#[derive(Debug)]
pub struct BoundedOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub killed_by_oom_or_sigkill: bool,
}

/// Reads child stdout/stderr with a hard byte cap and timeout, killing the entire cgroup scope if exceeded.
pub async fn wait_bounded_output(
    mut child: Child,
    unit: Option<String>,
    limits: &ResourceLimits,
    cancelled: Arc<AtomicBool>,
) -> Result<BoundedOutput, String> {
    let pid = child.id();
    let max_bytes = limits.max_stdout_bytes;
    let timeout_secs = limits.timeout_secs;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let unit_for_work = unit.clone();
    let work = async move {
        let stdout_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(ref mut pipe) = stdout_pipe {
                let mut chunk = [0u8; 65536];
                loop {
                    match pipe.read(&mut chunk).await {
                        Ok(0) => break,
                        Ok(n) => {
                            if max_bytes > 0 && buf.len() + n > max_bytes {
                                return Err(format!(
                                    "Output exceeded {} MB safety cap — subprocess aborted to protect RAM.",
                                    max_bytes / (1024 * 1024)
                                ));
                            }
                            buf.extend_from_slice(&chunk[..n]);
                        }
                        Err(e) => return Err(format!("Failed reading stdout: {}", e)),
                    }
                }
            }
            Ok(buf)
        });

        let stderr_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(ref mut pipe) = stderr_pipe {
                let mut chunk = [0u8; 16384];
                let cap = 256 * 1024; // 256 KB stderr cap
                loop {
                    match pipe.read(&mut chunk).await {
                        Ok(0) => break,
                        Ok(n) => {
                            if buf.len() < cap {
                                let take = (cap - buf.len()).min(n);
                                buf.extend_from_slice(&chunk[..take]);
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            buf
        });

        let stdout_res = stdout_task
            .await
            .map_err(|e| format!("stdout reader failed: {}", e))?;
        let stdout = match stdout_res {
            Ok(b) => b,
            Err(cap_err) => {
                stop_scope_and_pid(unit_for_work.as_deref(), pid);
                let _ = child.kill().await;
                return Err(cap_err);
            }
        };
        let stderr = stderr_task.await.unwrap_or_default();
        let status = child
            .wait()
            .await
            .map_err(|e| format!("Failed waiting for child process: {}", e))?;

        #[cfg(unix)]
        let sigkill = {
            use std::os::unix::process::ExitStatusExt;
            status.signal() == Some(9) || status.code() == Some(137)
        };
        #[cfg(not(unix))]
        let sigkill = status.code() == Some(137);

        Ok(BoundedOutput {
            stdout,
            stderr,
            success: status.success(),
            exit_code: status.code(),
            killed_by_oom_or_sigkill: sigkill,
        })
    };

    let result = if timeout_secs > 0 {
        match tokio::time::timeout(Duration::from_secs(timeout_secs), work).await {
            Ok(r) => r,
            Err(_) => {
                stop_scope_and_pid(unit.as_deref(), pid);
                return Err(format!(
                    "Subprocess '{}' timed out after {}s and was terminated (cgroup scope stopped).",
                    limits.tag, timeout_secs
                ));
            }
        }
    } else {
        work.await
    };

    if cancelled.load(Ordering::SeqCst) {
        return Err(format!(
            "Subprocess '{}' was cancelled (superseded or stopped by user).",
            limits.tag
        ));
    }

    match result {
        Ok(out) if out.killed_by_oom_or_sigkill => Err(format!(
            "Subprocess '{}' was killed by SIGKILL / MemoryMax={} cgroup limit (exit 137) — desktop protected from OOM.",
            limits.tag, limits.memory_max
        )),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn enforces_timeout_and_kills_scope() {
        let limits = ResourceLimits {
            tag: "test-timeout",
            memory_high: "64M".to_string(),
            memory_max: "128M".to_string(),
            cpu_quota: "100%".to_string(),
            timeout_secs: 1,
            max_stdout_bytes: 1024 * 1024,
        };
        let (mut cmd, unit) = build_scoped_command("sleep", &["10"], &limits);
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let child = cmd.spawn().expect("sleep should spawn");
        let cancelled = Arc::new(AtomicBool::new(false));
        let res = wait_bounded_output(child, unit, &limits, cancelled).await;
        assert!(res.is_err());
        let msg = res.unwrap_err();
        assert!(
            msg.contains("timed out"),
            "expected timeout error, got: {}",
            msg
        );
    }

    #[tokio::test]
    async fn enforces_stdout_byte_cap() {
        let limits = ResourceLimits {
            tag: "test-cap",
            memory_high: "64M".to_string(),
            memory_max: "128M".to_string(),
            cpu_quota: "100%".to_string(),
            timeout_secs: 5,
            max_stdout_bytes: 1024 * 1024, // 1 MB cap
        };
        let (mut cmd, unit) = build_scoped_command(
            "sh",
            &["-c", "head -c 2097152 /dev/zero | tr '\\0' 'a'"],
            &limits,
        );
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let child = cmd.spawn().expect("sh should spawn");
        let cancelled = Arc::new(AtomicBool::new(false));
        let res = wait_bounded_output(child, unit, &limits, cancelled).await;
        assert!(res.is_err());
        let msg = res.unwrap_err();
        assert!(
            msg.contains("safety cap"),
            "expected stdout cap error, got: {}",
            msg
        );
    }
}
