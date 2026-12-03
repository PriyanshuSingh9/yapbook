use yapbook_core::{AppError, AppResult, BenchmarkWorkload, load_benchmark_workload};

/// Execute the Yapbook core parsing, analytics, and sessionization pipeline off the async runtime.
#[tauri::command]
pub async fn load_workload() -> AppResult<BenchmarkWorkload> {
    tokio::task::spawn_blocking(|| load_benchmark_workload(None))
        .await
        .map_err(|err| AppError::Io(format!("workload task failed: {err}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_load_workload_async_command() {
        let workload = load_workload().await.expect("load workload succeeds");
        assert!(workload.parse_stats.total_messages > 100_000);
        assert!(workload.sessions.len() > 100);
        assert_eq!(workload.comic_panels.len(), 4);
    }
}
