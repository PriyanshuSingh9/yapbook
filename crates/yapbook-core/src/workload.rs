use crate::{
    AnalyticsSummary, AppResult, ParseStats, ParsedChat, SessionSummary, compute_analytics,
    parse_whatsapp_file, parse_whatsapp_reader, segment_sessions,
};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const DEFAULT_CHAT_RELATIVE_PATH: &str =
    "benchmarks/chats/WhatsApp Chat with आंतरिक मित्र मंडल (antarik).txt";
const DEFAULT_GROUP_ID: &str = "antarik-benchmark";
const DEFAULT_SESSION_GAP_SECONDS: i64 = 1800;
const SYNTHETIC_MESSAGE_COUNT: usize = 125_000;
const MAX_PARENT_SEARCH_DEPTH: usize = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechBubbleSpec {
    pub id: String,
    pub speaker: String,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub style: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComicPanelSpec {
    pub panel_id: u32,
    pub title: String,
    pub scene_note: String,
    pub bg_hex: u32,
    pub bubbles: Vec<SpeechBubbleSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkWorkload {
    pub source_label: String,
    pub parse_stats: ParseStats,
    pub parse_ms: f64,
    pub analytics_ms: f64,
    pub sessionize_ms: f64,
    pub total_core_ms: f64,
    pub analytics: AnalyticsSummary,
    pub sessions: Vec<SessionSummary>,
    pub comic_panels: Vec<ComicPanelSpec>,
}

/// Search the current directory and up to 6 parent directories for the default benchmark chat.
pub fn resolve_default_chat_path() -> Option<PathBuf> {
    let mut dir = std::env::current_dir().ok()?;
    for _ in 0..=MAX_PARENT_SEARCH_DEPTH {
        let candidate = dir.join(DEFAULT_CHAT_RELATIVE_PATH);
        if candidate.is_file() {
            return Some(candidate);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

/// Load and execute the full Yapbook core pipeline (parse, analytics, sessionize, panel specs).
pub fn load_benchmark_workload(custom_path: Option<&Path>) -> AppResult<BenchmarkWorkload> {
    let target_path = match custom_path {
        Some(path) if path.is_file() => Some(path.to_path_buf()),
        Some(_) => None,
        None => resolve_default_chat_path(),
    };

    let total_start = Instant::now();

    let (source_label, t_parse, parsed) = if let Some(path) = target_path {
        let label = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.display().to_string());
        let t_parse = Instant::now();
        let parsed = parse_whatsapp_file(&path, DEFAULT_GROUP_ID)?;
        (label, t_parse, parsed)
    } else {
        let bytes = generate_synthetic_chat_bytes(SYNTHETIC_MESSAGE_COUNT);
        let t_parse = Instant::now();
        let parsed = parse_whatsapp_reader(Cursor::new(bytes), DEFAULT_GROUP_ID)?;
        ("synthetic-125k".to_string(), t_parse, parsed)
    };

    Ok(assemble_workload(source_label, total_start, t_parse, parsed))
}

fn assemble_workload(
    source_label: String,
    total_start: Instant,
    t_parse: Instant,
    parsed: ParsedChat,
) -> BenchmarkWorkload {
    let parse_ms = t_parse.elapsed().as_secs_f64() * 1000.0;

    let t_analytics = Instant::now();
    let analytics = compute_analytics(&parsed.messages);
    let analytics_ms = t_analytics.elapsed().as_secs_f64() * 1000.0;

    let t_sessionize = Instant::now();
    let sessions = segment_sessions(&parsed.messages, DEFAULT_SESSION_GAP_SECONDS);
    let sessionize_ms = t_sessionize.elapsed().as_secs_f64() * 1000.0;

    let comic_panels = build_default_comic_panels(&analytics, &sessions);
    let total_core_ms = total_start.elapsed().as_secs_f64() * 1000.0;

    BenchmarkWorkload {
        source_label,
        parse_stats: parsed.stats,
        parse_ms,
        analytics_ms,
        sessionize_ms,
        total_core_ms,
        analytics,
        sessions,
        comic_panels,
    }
}

fn generate_synthetic_chat_bytes(message_count: usize) -> Vec<u8> {
    const MEMBERS: [&str; 8] = [
        "Ashwani",
        "Bharti",
        "Priyanshu",
        "Vansh",
        "Shagun",
        "Aaditya",
        "Kanishka",
        "Praneel",
    ];
    const SHORT_LINES: [&str; 6] = [
        "Wait for me at the metro gate",
        "Did anyone finish the assignment yet",
        "Check the group notes from yesterday",
        "We are leaving in ten minutes",
        "Send the updated schedule here",
        "Sounds good to me",
    ];
    const LONG_LINES: [&str; 4] = [
        "We should plan the full weekend route tonight so everyone knows the departure time and budget",
        "Last semester we missed the morning train because nobody confirmed the station exit ahead of time",
        "Keep all receipts in the shared folder and summarize who covered transit and snacks after the trip",
        "Let us review the project architecture before Friday so the presentation runs smoothly without surprises",
    ];

    let mut buffer = Vec::with_capacity(message_count * 64);
    let mut ts: i64 = 1_728_291_600; // 2024-10-07 09:00:00 UTC
    let mut cached_minute: i64 = -1;
    let mut cached_stamp = String::with_capacity(16);

    let burst_sizes = [3usize, 24, 140, 48, 2, 220, 12, 85];
    let mut burst_idx = 0usize;
    let mut remaining_in_burst = burst_sizes[0];

    for i in 0..message_count {
        if remaining_in_burst == 0 {
            burst_idx = (burst_idx + 1) % burst_sizes.len();
            remaining_in_burst = burst_sizes[burst_idx];
            // Cross the 30-minute inactivity threshold between bursts
            ts += if burst_idx.is_multiple_of(2) { 2_700 } else { 7_200 };
        } else if i > 0 && i.is_multiple_of(3) {
            ts += 60;
        }
        remaining_in_burst -= 1;

        let minute_bucket = ts / 60;
        if minute_bucket != cached_minute {
            cached_minute = minute_bucket;
            cached_stamp.clear();
            if let Some(dt) = DateTime::from_timestamp(ts, 0) {
                cached_stamp = dt.format("%d/%m/%y, %H:%M").to_string();
            }
        }

        if i == 0 {
            let _ = writeln!(
                buffer,
                "{cached_stamp} - Ashwani created group \"Benchmark Squad\""
            );
            continue;
        }
        if i.is_multiple_of(25_000) {
            let _ = writeln!(buffer, "{cached_stamp} - Ashwani added Praneel");
            continue;
        }

        let sender = if remaining_in_burst >= 8 && (i % 19) < 7 {
            // Create sustained single-sender monologue streaks for signal-gate coverage
            MEMBERS[burst_idx % MEMBERS.len()]
        } else {
            MEMBERS[i % MEMBERS.len()]
        };

        if i.is_multiple_of(29) {
            let _ = writeln!(buffer, "{cached_stamp} - {sender}: <Media omitted>");
        } else if i.is_multiple_of(53) {
            let _ = writeln!(
                buffer,
                "{cached_stamp} - {sender}: https://yapbook.local/session/{}",
                i % 500
            );
        } else if i.is_multiple_of(97) {
            let _ = writeln!(buffer, "{cached_stamp} - {sender}: This message was deleted");
        } else if remaining_in_burst >= 8 && (i % 19) < 7 {
            let line = LONG_LINES[i % LONG_LINES.len()];
            let _ = writeln!(buffer, "{cached_stamp} - {sender}: {line}");
        } else {
            let line = SHORT_LINES[i % SHORT_LINES.len()];
            let _ = writeln!(buffer, "{cached_stamp} - {sender}: {line}");
        }
    }

    buffer
}

fn is_emoji_or_pictograph(c: char) -> bool {
    matches!(
        c,
        '\u{1F000}'..='\u{1FAFF}'
            | '\u{2300}'..='\u{23FF}'
            | '\u{2600}'..='\u{27BF}'
            | '\u{2B00}'..='\u{2BFF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{200D}'
            | '\u{20E3}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

fn sanitize_no_emojis(input: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|&c| !is_emoji_or_pictograph(c))
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return fallback.to_string();
    }
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let cut = max_chars.saturating_sub(3);
    let end_byte = collapsed
        .char_indices()
        .nth(cut)
        .map_or(collapsed.len(), |(idx, _)| idx);
    let mut truncated = collapsed[..end_byte].trim_end().to_string();
    truncated.push_str("...");
    truncated
}

fn member_at(analytics: &AnalyticsSummary, index: usize, fallback: &str) -> String {
    analytics
        .messages_per_member
        .get(index)
        .map(|m| sanitize_no_emojis(&m.name, 28, fallback))
        .unwrap_or_else(|| fallback.to_string())
}

fn format_session_snippet(session: Option<&SessionSummary>, fallback: &str) -> String {
    let Some(sess) = session else {
        return fallback.to_string();
    };
    let raw = sess
        .preview
        .split_once(": ")
        .map_or(sess.preview.as_str(), |(_, body)| body);
    sanitize_no_emojis(raw, 72, fallback)
}

fn bubble(
    id: &str,
    speaker: String,
    text: String,
    rect: [f32; 4],
    style: &str,
) -> SpeechBubbleSpec {
    SpeechBubbleSpec {
        id: id.to_string(),
        speaker,
        text,
        x: rect[0],
        y: rect[1],
        width: rect[2],
        height: rect[3],
        style: style.to_string(),
    }
}

fn build_default_comic_panels(
    analytics: &AnalyticsSummary,
    sessions: &[SessionSummary],
) -> Vec<ComicPanelSpec> {
    let mut ranked: Vec<&SessionSummary> =
        sessions.iter().filter(|s| s.is_high_signal).collect();
    if ranked.is_empty() {
        ranked = sessions.iter().collect();
    }
    ranked.sort_by(|a, b| b.richness_score.total_cmp(&a.richness_score));

    let s0 = ranked.first().copied();
    let s1 = ranked.get(1).copied().or(s0);
    let s2 = ranked.get(2).copied().or(s1);

    let m0 = member_at(analytics, 0, "Host");
    let m1 = member_at(analytics, 1, "Co-Host");
    let m2 = member_at(analytics, 2, "Planner");
    let m3 = member_at(analytics, 3, "Narrator");

    let s0_speaker = s0
        .and_then(|s| s.participants.first())
        .map(|p| sanitize_no_emojis(p, 28, &m0))
        .unwrap_or_else(|| m0.clone());
    let s1_speaker = s1
        .and_then(|s| s.participants.first())
        .map(|p| sanitize_no_emojis(p, 28, &m1))
        .unwrap_or_else(|| m1.clone());
    let s2_speaker = s2
        .and_then(|s| s.participants.first())
        .map(|p| sanitize_no_emojis(p, 28, &m2))
        .unwrap_or_else(|| m2.clone());

    let high_signal_count = sessions.iter().filter(|s| s.is_high_signal).count();

    vec![
        ComicPanelSpec {
            panel_id: 1,
            title: "Opening Roll Call".to_string(),
            scene_note: format!(
                "{} messages across {} active days with {} members",
                analytics.total_messages, analytics.active_days, analytics.unique_members
            ),
            bg_hex: 0xF4EFE6,
            bubbles: vec![
                bubble(
                    "p1-b1",
                    m0.clone(),
                    format!("Squad roll call: {} messages logged so far.", analytics.total_messages),
                    [24.0, 28.0, 220.0, 74.0],
                    "speech",
                ),
                bubble(
                    "p1-b2",
                    m1.clone(),
                    format!(
                        "{} high-signal sessions passed the gate out of {}.",
                        high_signal_count,
                        sessions.len()
                    ),
                    [260.0, 86.0, 225.0, 78.0],
                    "speech",
                ),
                bubble(
                    "p1-b3",
                    m2.clone(),
                    "Pick the wildest thread for panel two.".to_string(),
                    [110.0, 184.0, 215.0, 68.0],
                    "thought",
                ),
            ],
        },
        ComicPanelSpec {
            panel_id: 2,
            title: "Peak Signal Burst".to_string(),
            scene_note: match s0 {
                Some(s) => format!(
                    "Session #{} with {} messages over {:.1} mins (score {:.1})",
                    s.id, s.message_count, s.duration_mins, s.richness_score
                ),
                None => "Primary high-signal group exchange".to_string(),
            },
            bg_hex: 0xEAE4D3,
            bubbles: vec![
                bubble(
                    "p2-b1",
                    s0_speaker,
                    format_session_snippet(s0, "Everyone join the planning thread now."),
                    [28.0, 30.0, 240.0, 82.0],
                    "shout",
                ),
                bubble(
                    "p2-b2",
                    m1,
                    format!(
                        "Count {} participants jumping in at once.",
                        s0.map_or(2, |s| s.participants.len())
                    ),
                    [250.0, 128.0, 220.0, 72.0],
                    "speech",
                ),
            ],
        },
        ComicPanelSpec {
            panel_id: 3,
            title: "Rapid Cross-Talk".to_string(),
            scene_note: match s1 {
                Some(s) => format!(
                    "Session #{} across {} participants ({} msgs)",
                    s.id,
                    s.participants.len(),
                    s.message_count
                ),
                None => "Secondary conversation beat".to_string(),
            },
            bg_hex: 0xE6EDF2,
            bubbles: vec![
                bubble(
                    "p3-b1",
                    s1_speaker,
                    format_session_snippet(s1, "Wait, scroll back to the last message."),
                    [26.0, 32.0, 235.0, 78.0],
                    "speech",
                ),
                bubble(
                    "p3-b2",
                    m3,
                    format!(
                        "Shared {} links and {} media clips along the way.",
                        analytics.link_count, analytics.media_omitted_count
                    ),
                    [244.0, 136.0, 230.0, 76.0],
                    "caption",
                ),
            ],
        },
        ComicPanelSpec {
            panel_id: 4,
            title: "Closing Punchline".to_string(),
            scene_note: match s2 {
                Some(s) => format!(
                    "Callback from Session #{} (peak heatmap cell: {} msgs/hr)",
                    s.id, analytics.max_heatmap_cell
                ),
                None => "Wrap-up panel".to_string(),
            },
            bg_hex: 0xF2E5DF,
            bubbles: vec![
                bubble(
                    "p4-b1",
                    s2_speaker,
                    format_session_snippet(s2, "Same chaos again tomorrow night."),
                    [24.0, 26.0, 235.0, 78.0],
                    "speech",
                ),
                bubble(
                    "p4-b2",
                    m0,
                    format!("{} deleted messages remain a mystery forever.", analytics.deleted_count),
                    [256.0, 96.0, 220.0, 74.0],
                    "thought",
                ),
                bubble(
                    "p4-b3",
                    m2,
                    "To be continued in the next chat export.".to_string(),
                    [120.0, 188.0, 230.0, 66.0],
                    "caption",
                ),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_no_emojis(text: &str) {
        for ch in text.chars() {
            assert!(
                !is_emoji_or_pictograph(ch),
                "unexpected emoji/pictograph U+{:X} in {:?}",
                ch as u32,
                text
            );
        }
    }

    fn assert_panels_valid_and_emoji_free(panels: &[ComicPanelSpec]) {
        assert_eq!(panels.len(), 4);
        for (idx, panel) in panels.iter().enumerate() {
            assert_eq!(panel.panel_id, (idx + 1) as u32);
            assert!(!panel.title.is_empty());
            assert!(!panel.scene_note.is_empty());
            assert_no_emojis(&panel.title);
            assert_no_emojis(&panel.scene_note);
            assert!(
                (2..=3).contains(&panel.bubbles.len()),
                "panel {} has {} bubbles, expected 2..=3",
                panel.panel_id,
                panel.bubbles.len()
            );
            for bubble in &panel.bubbles {
                assert!(!bubble.id.is_empty());
                assert!(!bubble.speaker.is_empty());
                assert!(!bubble.text.is_empty());
                assert!(bubble.width > 0.0 && bubble.height > 0.0);
                assert_no_emojis(&bubble.speaker);
                assert_no_emojis(&bubble.text);
                assert_no_emojis(&bubble.style);
            }
        }
    }

    #[test]
    fn test_resolve_default_chat_path_finds_workspace_chat() {
        let resolved = resolve_default_chat_path();
        assert!(
            resolved.is_some(),
            "expected workspace chat file to be found from repo or crate dir"
        );
        let path = resolved.unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn test_load_benchmark_workload_workspace_chat() {
        let workload = load_benchmark_workload(None).expect("load workspace chat workload");

        println!(
            "[workspace] source={} msgs={} sys={} sessions={} high_signal={} parse_ms={:.2} analytics_ms={:.2} sessionize_ms={:.2} total_ms={:.2}",
            workload.source_label,
            workload.analytics.total_messages,
            workload.analytics.total_system_messages,
            workload.sessions.len(),
            workload.sessions.iter().filter(|s| s.is_high_signal).count(),
            workload.parse_ms,
            workload.analytics_ms,
            workload.sessionize_ms,
            workload.total_core_ms
        );

        assert!(workload.parse_stats.total_messages > 100_000);
        assert_eq!(
            workload.analytics.total_messages + workload.analytics.total_system_messages,
            workload.parse_stats.total_messages
        );
        assert!(workload.analytics.unique_members >= 5);
        assert!(workload.analytics.active_days >= 30);
        assert!(workload.analytics.max_heatmap_cell > 0);
        assert!(!workload.sessions.is_empty());
        assert!(workload.sessions.iter().any(|s| s.is_high_signal));
        assert!(workload.parse_ms >= 0.0);
        assert!(workload.analytics_ms >= 0.0);
        assert!(workload.sessionize_ms >= 0.0);
        assert!(workload.total_core_ms >= 0.0);
        assert_panels_valid_and_emoji_free(&workload.comic_panels);
    }

    #[test]
    fn test_load_benchmark_workload_synthetic_cursor_and_fallback() {
        // Test synthetic generator directly through parse_whatsapp_reader(Cursor<Vec<u8>>)
        let bytes = generate_synthetic_chat_bytes(SYNTHETIC_MESSAGE_COUNT);
        let t_parse = Instant::now();
        let parsed = parse_whatsapp_reader(Cursor::new(bytes), DEFAULT_GROUP_ID)
            .expect("parse synthetic cursor");
        assert_eq!(parsed.stats.total_messages, SYNTHETIC_MESSAGE_COUNT as u64);
        assert_eq!(parsed.stats.parse_errors, 0);

        let direct = assemble_workload(
            "synthetic-cursor".to_string(),
            t_parse,
            t_parse,
            parsed,
        );
        assert_eq!(direct.parse_stats.total_messages, 125_000);
        assert_eq!(direct.analytics.unique_members, 8);
        assert!(direct.analytics.media_omitted_count > 0);
        assert!(direct.analytics.deleted_count > 0);
        assert!(direct.analytics.link_count > 0);
        assert!(direct.sessions.len() > 100);
        assert!(direct.sessions.iter().any(|s| s.is_high_signal));
        assert_panels_valid_and_emoji_free(&direct.comic_panels);

        // Also test load_benchmark_workload fallback when custom path does not exist
        let fallback = load_benchmark_workload(Some(Path::new("/nonexistent/yapbook-chat.txt")))
            .expect("load synthetic fallback workload");

        println!(
            "[synthetic] source={} msgs={} sys={} sessions={} high_signal={} parse_ms={:.2} analytics_ms={:.2} sessionize_ms={:.2} total_ms={:.2}",
            fallback.source_label,
            fallback.analytics.total_messages,
            fallback.analytics.total_system_messages,
            fallback.sessions.len(),
            fallback.sessions.iter().filter(|s| s.is_high_signal).count(),
            fallback.parse_ms,
            fallback.analytics_ms,
            fallback.sessionize_ms,
            fallback.total_core_ms
        );

        assert_eq!(fallback.source_label, "synthetic-125k");
        assert_eq!(fallback.parse_stats.total_messages, 125_000);
        assert_eq!(fallback.parse_stats.parse_errors, 0);
        assert_panels_valid_and_emoji_free(&fallback.comic_panels);
    }
}
