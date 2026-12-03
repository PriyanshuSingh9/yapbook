pub mod commands;

pub use yapbook_core::{AppError, AppResult};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let process_timer = commands::ProcessTimer::new();

    tauri::Builder::default()
        .manage(process_timer)
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::load_workload,
            commands::is_bench_mode,
            commands::process_uptime_ms,
            commands::read_process_rss_kb,
            commands::report_bench_result,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
