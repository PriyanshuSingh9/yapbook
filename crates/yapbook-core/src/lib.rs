pub mod analytics;
pub mod error;
pub mod models;
pub mod parser;
pub mod sessions;
pub mod workload;

pub use analytics::{AnalyticsSummary, compute_analytics};
pub use error::{AppError, AppResult};
pub use models::*;
pub use parser::{ParseStats, ParsedChat, parse_whatsapp_file, parse_whatsapp_reader};
pub use sessions::{SessionSummary, segment_sessions};
pub use workload::{
    BenchmarkWorkload, ComicPanelSpec, SpeechBubbleSpec, load_benchmark_workload,
    resolve_default_chat_path,
};
