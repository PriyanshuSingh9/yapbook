use crate::{Message, MessageType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

const MAX_PREVIEW_CHARS: usize = 90;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: u64,
    pub start_time: i64,
    pub end_time: i64,
    pub duration_mins: f32,
    pub message_count: u32,
    pub participants: Vec<String>,
    pub richness_score: f32,
    pub is_high_signal: bool,
    pub preview: String,
}

/// Segment messages by inactivity gap and score each session via the Yapbook signal gate.
pub fn segment_sessions(messages: &[Message], gap_seconds: i64) -> Vec<SessionSummary> {
    if messages.is_empty() {
        return Vec::new();
    }

    let gap = gap_seconds.max(0);
    let mut chunks: Vec<&[Message]> = Vec::new();
    let mut start = 0usize;

    for i in 1..messages.len() {
        let diff = messages[i].timestamp.saturating_sub(messages[i - 1].timestamp);
        if diff > gap {
            chunks.push(&messages[start..i]);
            start = i;
        }
    }
    chunks.push(&messages[start..]);

    let mut summaries: Vec<SessionSummary> = chunks
        .into_iter()
        .enumerate()
        .map(|(idx, slice)| build_session_summary((idx + 1) as u64, slice))
        .collect();

    let scores: Vec<f32> = summaries.iter().map(|s| s.richness_score).collect();
    let p25 = percentile_25(&scores);

    for summary in &mut summaries {
        summary.is_high_signal = summary.message_count >= 5 && summary.richness_score >= p25;
    }

    summaries
}

fn build_session_summary(id: u64, slice: &[Message]) -> SessionSummary {
    let mut min_ts = i64::MAX;
    let mut max_ts = i64::MIN;
    let mut participants_set: BTreeSet<&str> = BTreeSet::new();
    let mut sender_stats: HashMap<&str, (u32, u64)> = HashMap::new();
    let mut non_sys_count: u32 = 0;
    let mut total_words: u64 = 0;
    let mut first_non_sys: Option<&Message> = None;

    for msg in slice {
        min_ts = min_ts.min(msg.timestamp);
        max_ts = max_ts.max(msg.timestamp);

        if msg.msg_type == MessageType::System {
            continue;
        }

        if first_non_sys.is_none() {
            first_non_sys = Some(msg);
        }

        non_sys_count += 1;
        total_words += msg.word_count as u64;

        if !msg.sender.is_empty() {
            participants_set.insert(msg.sender.as_str());
            let entry = sender_stats.entry(msg.sender.as_str()).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += msg.word_count as u64;
        }
    }

    let duration_secs = max_ts.saturating_sub(min_ts).max(0);
    let duration_mins = (duration_secs as f64 / 60.0) as f32;
    let avg_words = if non_sys_count > 0 {
        total_words as f64 / non_sys_count as f64
    } else {
        0.0
    };

    let has_monologue = sender_stats
        .values()
        .any(|&(cnt, words)| cnt >= 5 && (words as f64 / cnt as f64) >= 10.0);
    let monologue_bonus = if has_monologue { 1.5 } else { 1.0 };

    let participant_count = participants_set.len();
    let participant_factor = 1.0 + (participant_count.max(1) as f64).ln();
    let denom = (duration_mins as f64).max(1.0);
    let richness_score =
        ((non_sys_count as f64 * avg_words * participant_factor * monologue_bonus) / denom) as f32;

    let raw_preview = match first_non_sys {
        Some(msg) if !msg.sender.is_empty() => format!("{}: {}", msg.sender, msg.content),
        Some(msg) => msg.content.clone(),
        None => slice[0].content.clone(),
    };

    SessionSummary {
        id,
        start_time: min_ts,
        end_time: max_ts,
        duration_mins,
        message_count: non_sys_count,
        participants: participants_set.into_iter().map(str::to_string).collect(),
        richness_score,
        is_high_signal: false,
        preview: truncate_preview(&raw_preview, MAX_PREVIEW_CHARS),
    }
}

fn percentile_25(scores: &[f32]) -> f32 {
    if scores.is_empty() {
        return 0.0;
    }
    let mut sorted = scores.to_vec();
    sorted.sort_by(f32::total_cmp);

    let index = 0.25_f64 * (sorted.len() - 1) as f64;
    let lower = index.floor() as usize;
    let upper = index.ceil() as usize;
    if lower == upper {
        return sorted[lower];
    }
    let weight = (index - lower as f64) as f32;
    sorted[lower] * (1.0 - weight) + sorted[upper] * weight
}

fn truncate_preview(raw: &str, max_chars: usize) -> String {
    let single_line: String = raw
        .chars()
        .filter(|&c| c != '\r')
        .map(|c| if c == '\n' { ' ' } else { c })
        .collect();
    let trimmed = single_line.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let cut = max_chars.saturating_sub(3);
    let end_byte = trimmed
        .char_indices()
        .nth(cut)
        .map_or(trimmed.len(), |(idx, _)| idx);
    let mut out = trimmed[..end_byte].trim_end().to_string();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MessageShape;

    fn make_msg(id: i64, timestamp: i64, sender: &str, content: &str, msg_type: MessageType) -> Message {
        Message {
            id,
            group_id: "g1".to_string(),
            timestamp,
            sender: sender.to_string(),
            content: content.to_string(),
            msg_type,
            char_count: content.chars().count() as u32,
            word_count: content.split_whitespace().count() as u32,
            shape: MessageShape::Short,
        }
    }

    #[test]
    fn test_segment_sessions_empty_input() {
        assert!(segment_sessions(&[], 1800).is_empty());
    }

    #[test]
    fn test_segment_sessions_gap_and_zero_duration_guard() {
        let msgs = vec![
            make_msg(0, 1_700_000_000, "Ashwani", "hello there", MessageType::Text),
            make_msg(1, 1_700_001_800, "Priyanshu", "right at boundary", MessageType::Text),
            make_msg(2, 1_700_003_601, "Bharti", "after 30min gap", MessageType::Text),
        ];

        let sessions = segment_sessions(&msgs, 1800);
        assert_eq!(sessions.len(), 2);

        assert_eq!(sessions[0].id, 1);
        assert_eq!(sessions[0].start_time, 1_700_000_000);
        assert_eq!(sessions[0].end_time, 1_700_001_800);
        assert!((sessions[0].duration_mins - 30.0).abs() < 1e-4);
        assert_eq!(sessions[0].message_count, 2);
        assert_eq!(sessions[0].participants, vec!["Ashwani", "Priyanshu"]);

        assert_eq!(sessions[1].id, 2);
        assert_eq!(sessions[1].duration_mins, 0.0);
        assert!(sessions[1].richness_score.is_finite());
        assert!(!sessions[1].is_high_signal);
    }

    #[test]
    fn test_signal_gate_formula_and_monologue_bonus() {
        let ten_words = "one two three four five six seven eight nine ten";
        let five_words = "alpha beta gamma delta epsilon";

        // Session 1: 6 messages over 2 minutes (120s), 2 participants, NO monologue (avg 5 words)
        // Expected score: (6 * 5.0 * (1.0 + ln(2)) * 1.0) / 2.0
        let mut msgs = vec![
            make_msg(0, 1000, "Ashwani", five_words, MessageType::Text),
            make_msg(1, 1020, "Priyanshu", five_words, MessageType::Text),
            make_msg(2, 1040, "Ashwani", five_words, MessageType::Text),
            make_msg(3, 1060, "Priyanshu", five_words, MessageType::Text),
            make_msg(4, 1080, "Ashwani", five_words, MessageType::Text),
            make_msg(5, 1120, "Priyanshu", five_words, MessageType::Text),
        ];

        // Session 2 (after 1h gap): 6 messages over 2 minutes, 2 participants, WITH monologue
        // Ashwani sends 5 msgs of 10 words each -> triggers 1.5x monologue bonus
        // Total words = 5*10 + 5 = 55 -> avg = 55/6
        // Expected score: (6 * (55/6) * (1.0 + ln(2)) * 1.5) / 2.0
        msgs.extend([
            make_msg(6, 5000, "Ashwani", ten_words, MessageType::Text),
            make_msg(7, 5020, "Ashwani", ten_words, MessageType::Text),
            make_msg(8, 5040, "Ashwani", ten_words, MessageType::Text),
            make_msg(9, 5060, "Ashwani", ten_words, MessageType::Text),
            make_msg(10, 5080, "Ashwani", ten_words, MessageType::Text),
            make_msg(11, 5120, "Priyanshu", five_words, MessageType::Text),
        ]);

        let sessions = segment_sessions(&msgs, 1800);
        assert_eq!(sessions.len(), 2);

        let expected_s1 = ((6.0 * 5.0 * (1.0 + 2.0_f64.ln()) * 1.0) / 2.0) as f32;
        let expected_s2 = ((55.0 * (1.0 + 2.0_f64.ln()) * 1.5) / 2.0) as f32;

        assert!((sessions[0].richness_score - expected_s1).abs() < 1e-4);
        assert!((sessions[1].richness_score - expected_s2).abs() < 1e-4);

        // P25 between [s1, s2] is s1 * 0.75 + s2 * 0.25 > s1, so only s2 is high signal
        assert!(!sessions[0].is_high_signal);
        assert!(sessions[1].is_high_signal);
    }

    #[test]
    fn test_p25_and_message_count_gate() {
        // 4 sessions with scores:
        // S1: 1 msg of 1 word -> score ~ 1.0
        // S2: 5 msgs of 2 words -> score ~ 10.0 (msg_count >= 5)
        // S3: 3 msgs of 20 words -> score ~ 60.0 (msg_count < 5 -> NOT high signal despite high score)
        // S4: 6 msgs of 12 words -> score > 72.0 (msg_count >= 5 -> high signal)
        let twenty_words = "a b c d e f g h i j k l m n o p q r s t";
        let twelve_words = "one two three four five six seven eight nine ten eleven twelve";

        let mut msgs = Vec::new();
        // S1 at t=1000
        msgs.push(make_msg(0, 1000, "A", "hi", MessageType::Text));
        // S2 at t=10000
        for i in 0..5 {
            msgs.push(make_msg(1 + i, 10000 + i * 10, "A", "two words", MessageType::Text));
        }
        // S3 at t=20000
        for i in 0..3 {
            msgs.push(make_msg(6 + i, 20000 + i * 10, "A", twenty_words, MessageType::Text));
        }
        // S4 at t=30000
        for i in 0..6 {
            msgs.push(make_msg(9 + i, 30000 + i * 10, "A", twelve_words, MessageType::Text));
        }

        let sessions = segment_sessions(&msgs, 1800);
        assert_eq!(sessions.len(), 4);

        // Sorted scores: [1.0, 10.0, 60.0, 108.0], P25 index = 0.75 -> 1.0*0.25 + 10.0*0.75 = 7.75
        assert!(!sessions[0].is_high_signal); // score 1.0 < p25 and count < 5
        assert!(sessions[1].is_high_signal); // score 10.0 >= 7.75 and count >= 5
        assert!(!sessions[2].is_high_signal); // score 60.0 >= 7.75, but count 3 < 5
        assert!(sessions[3].is_high_signal); // score 108.0 >= 7.75 and count >= 5
    }

    #[test]
    fn test_preview_utf8_char_boundary_truncation() {
        let devanagari = "आंतरिक मित्र मंडल चर्चा ".repeat(8);
        let msgs = vec![make_msg(
            0,
            1_700_000_000,
            "Priyanshu",
            &format!("{}\nnext line", devanagari),
            MessageType::Text,
        )];

        let sessions = segment_sessions(&msgs, 1800);
        assert_eq!(sessions.len(), 1);
        let preview = &sessions[0].preview;
        assert!(preview.chars().count() <= MAX_PREVIEW_CHARS);
        assert!(preview.ends_with("..."));
        assert!(!preview.contains('\n'));
    }
}
