use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::time::Instant;
use yapbook_core::{AppError, AppResult};

/// Tracks process start instant for native startup-to-first-paint measurement.
pub struct ProcessTimer {
    started_at: Instant,
}

impl Default for ProcessTimer {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessTimer {
    /// Capture the current monotonic instant as process launch reference.
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
        }
    }

    /// Return elapsed milliseconds since `ProcessTimer` creation.
    pub fn elapsed_ms(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64() * 1000.0
    }
}

/// Structured benchmark telemetry submitted by the React frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchResultPayload {
    pub framework: String,
    pub source_label: String,
    pub startup_ms: f64,
    pub first_paint_ms: f64,
    #[serde(default)]
    pub interactive_ready_ms: Option<f64>,
    pub ipc_ms: f64,
    #[serde(default)]
    pub workload_load_ms: Option<f64>,
    pub parse_ms: f64,
    pub analytics_ms: f64,
    pub sessionize_ms: f64,
    pub total_core_ms: f64,
    pub total_messages: u64,
    pub total_sessions: usize,
    pub high_signal_sessions: usize,
    pub frame_count: u32,
    pub avg_frame_ms: f64,
    pub p95_frame_ms: f64,
    pub max_frame_ms: f64,
    pub fps: f64,
    pub idle_rss_kb: u64,
    pub loaded_rss_kb: u64,
    #[serde(default)]
    pub post_bench_rss_kb: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

/// Parse `VmRSS` in kilobytes from `/proc/self/status` contents.
pub fn parse_vm_rss_kb(status_contents: &str) -> Option<u64> {
    for line in status_contents.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let value = rest.split_whitespace().next()?;
            return value.parse::<u64>().ok();
        }
    }
    None
}

/// Read current process resident set size (`VmRSS`) in kilobytes on Linux.
#[tauri::command]
pub fn read_process_rss_kb() -> AppResult<u64> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    parse_vm_rss_kb(&status)
        .ok_or_else(|| AppError::Io("VmRSS entry not found in /proc/self/status".to_string()))
}

/// Report whether automated benchmark execution is enabled via env var or CLI flag.
#[tauri::command]
pub fn is_bench_mode() -> AppResult<bool> {
    Ok(env_flag_enabled("YAPBOOK_BENCH_AUTO_EXIT")
        || env_flag_enabled("YAPBOOK_BENCH_MODE")
        || std::env::args().any(|arg| arg == "--bench"))
}

/// Return elapsed milliseconds since native Tauri backend initialization.
#[tauri::command]
pub fn process_uptime_ms(timer: tauri::State<'_, ProcessTimer>) -> AppResult<f64> {
    Ok(timer.elapsed_ms())
}

/// Log frontend benchmark timings and exit cleanly when bench mode is enabled.
#[tauri::command]
pub fn report_bench_result(app: tauri::AppHandle, result: BenchResultPayload) -> AppResult<()> {
    let json = serde_json::to_string(&result)
        .map_err(|err| AppError::Io(format!("failed to serialize bench result: {err}")))?;

    if is_bench_mode().unwrap_or(false) {
        println!("YAPBOOK_BENCH_RESULT:{json}");
        let _ = std::io::stdout().flush();
        app.exit(0);
    } else {
        println!(
            "[yapbook-tauri-bench] startup={:.2}ms ipc={:.2}ms core={:.2}ms fps={:.1} avg_frame={:.2}ms p95_frame={:.2}ms max_frame={:.2}ms loaded_rss={}KB",
            result.startup_ms,
            result.ipc_ms,
            result.total_core_ms,
            result.fps,
            result.avg_frame_ms,
            result.p95_frame_ms,
            result.max_frame_ms,
            result.loaded_rss_kb
        );
        println!("[yapbook-tauri-bench] payload={json}");
        let _ = std::io::stdout().flush();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_vm_rss_kb_valid() {
        let sample = "\
Name:\tyapbook
Umask:\t0002
VmPeak:\t  214320 kB
VmSize:\t  198400 kB
VmRSS:\t  142568 kB
Threads:\t8
";
        assert_eq!(parse_vm_rss_kb(sample), Some(142_568));
    }

    #[test]
    fn test_parse_vm_rss_kb_missing() {
        assert_eq!(parse_vm_rss_kb("Name:\tyapbook\nThreads:\t1\n"), None);
    }

    #[test]
    fn test_read_process_rss_kb_live_linux() {
        let rss = read_process_rss_kb().expect("read live process VmRSS on Linux");
        assert!(rss > 0);
    }

    #[test]
    fn test_bench_payload_roundtrip_camel_case() {
        let raw = r#"{
            "framework": "tauri-v2-react",
            "sourceLabel": "synthetic-125k",
            "startupMs": 124.5,
            "firstPaintMs": 42.1,
            "ipcMs": 188.3,
            "parseMs": 95.0,
            "analyticsMs": 12.2,
            "sessionizeMs": 8.4,
            "totalCoreMs": 115.6,
            "totalMessages": 125000,
            "totalSessions": 1026,
            "highSignalSessions": 740,
            "frameCount": 120,
            "avgFrameMs": 16.6,
            "p95FrameMs": 18.1,
            "maxFrameMs": 22.4,
            "fps": 60.2,
            "idleRssKb": 80000,
            "loadedRssKb": 145000
        }"#;
        let parsed: BenchResultPayload =
            serde_json::from_str(raw).expect("deserialize bench payload");
        assert_eq!(parsed.framework, "tauri-v2-react");
        assert_eq!(parsed.frame_count, 120);
        assert_eq!(parsed.loaded_rss_kb, 145_000);
        assert_eq!(parsed.interactive_ready_ms, None);
        assert_eq!(parsed.workload_load_ms, None);
    }

    #[test]
    fn test_bench_payload_with_optional_ready_and_load_timings() {
        let raw = r#"{
            "framework": "tauri-v2-react",
            "sourceLabel": "synthetic-125k",
            "startupMs": 124.5,
            "firstPaintMs": 42.1,
            "interactiveReadyMs": 210.4,
            "ipcMs": 188.3,
            "workloadLoadMs": 115.6,
            "parseMs": 95.0,
            "analyticsMs": 12.2,
            "sessionizeMs": 8.4,
            "totalCoreMs": 115.6,
            "totalMessages": 125000,
            "totalSessions": 1026,
            "highSignalSessions": 740,
            "frameCount": 120,
            "avgFrameMs": 16.6,
            "p95FrameMs": 18.1,
            "maxFrameMs": 22.4,
            "fps": 60.2,
            "idleRssKb": 80000,
            "loadedRssKb": 145000
        }"#;
        let parsed: BenchResultPayload =
            serde_json::from_str(raw).expect("deserialize bench payload with optional timings");
        assert_eq!(parsed.interactive_ready_ms, Some(210.4));
        assert_eq!(parsed.workload_load_ms, Some(115.6));
    }
}
