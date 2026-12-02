/*
1. Zero-Copy Tokenization with Explicit Lifetimes (`'a`):
   - Ingesting large chat exports (e.g. 137,735 lines in our benchmark) causes
     severe memory fragmentation if tokens are allocated as owned Strings.
   - `ParsedLine<'a>` borrows string slices (`&'a str`) directly from the input
     line buffer without copying data or triggering heap allocations.
   - The explicit lifetime `'a` ensures that `ParsedLine` cannot outlive the
     underlying line memory.
2. One-Time Regex Compilation via `std::sync::LazyLock`:
   - Compiling a regular expression into a DFA is computationally expensive.
   - `LazyLock` compiles `MESSAGE_HEADER_REGEX` once on first access and stores
     it in thread-safe global memory, amortizing the compilation cost across
     all 137k+ line checks.
3. The WhatsApp Header Invariant:
   - Line pattern: `^([Date]),? [Time] - [Remainder]$`
   - Capture Group 1: Date (e.g., "07/10/24" or "7/10/2024").
   - Capture Group 2: Time (handles 12h with AM/PM or 24h, plus narrow spaces).
   - Capture Group 3: Remainder of line after the " - " separator.
   - Non-matching lines represent multiline message continuations.
4. Datetime Normalization with `chrono`:
   - Android WhatsApp exports place a Unicode Narrow No-Break Space (`\u{202F}`)
     between the time digits and "am"/"pm".
   - Normalizing `\u{202F}` and `\u{00A0}` to ASCII whitespace allows `chrono`
     to parse standard 12-hour and 24-hour formats.
   - Two-digit years (e.g., "24") are resolved to century-aware UTC timestamps
     stored as 64-bit epoch seconds (`i64`).
*/

use crate::{AppResult, Message, MessageShape, MessageType};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::LazyLock;

pub struct ParsedLine<'a> {
    pub date_str: &'a str,
    pub time_str: &'a str,
    pub remainder: &'a str,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParseStats {
    pub total_lines: u64,
    pub total_messages: u64,
    pub system_messages: u64,
    pub continuation_lines: u64,
    pub parse_errors: u64,
    pub unique_members: u32,
}

#[derive(Debug, Clone)]
pub struct ParsedChat {
    pub messages: Vec<Message>,
    pub members: Vec<String>,
    pub stats: ParseStats,
}

static MESSAGE_HEADER_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(\d{1,2}/\d{1,2}/\d{2,4}),?\s+(\d{1,2}:\d{2}(?:[\u{202F}\s]*(?i:[ap]\.?m\.?))?)\s+-\s+(.*)$",
    )
    .expect("Invalid Whatsapp header regex")
});

/// Parse a WhatsApp message header line without allocating substrings.
pub fn parse_line_header<'a>(line: &'a str) -> Option<ParsedLine<'a>> {
    let caps = MESSAGE_HEADER_REGEX.captures(line)?;
    Some(ParsedLine {
        date_str: caps.get(1).map_or("", |m| m.as_str()),
        time_str: caps.get(2).map_or("", |m| m.as_str()),
        remainder: caps.get(3).map_or("", |m| m.as_str()),
    })
}

/// Normalize WhatsApp date/time strings into UTC epoch seconds.
pub fn parse_datetime(date_str: &str, time_str: &str) -> Option<i64> {
    let clean_time = time_str
        .replace(['\u{202F}', '\u{00A0}'], " ")
        .replace('.', "")
        .trim()
        .to_lowercase();
    let date = NaiveDate::parse_from_str(date_str, "%d/%m/%y")
        .or_else(|_| NaiveDate::parse_from_str(date_str, "%d/%m/%Y"))
        .ok()?;

    let time = NaiveTime::parse_from_str(&clean_time, "%I:%M %p")
        .or_else(|_| NaiveTime::parse_from_str(&clean_time, "%I:%M%p"))
        .or_else(|_| NaiveTime::parse_from_str(&clean_time, "%H:%M"))
        .ok()?;
    let dt = NaiveDateTime::new(date, time);
    Some(dt.and_utc().timestamp())
}

fn is_system_candidate(candidate_sender: &str) -> bool {
    candidate_sender.contains("created group")
        || candidate_sender.contains("changed")
        || candidate_sender.contains("added")
        || candidate_sender.contains("left")
        || candidate_sender.contains("removed")
}

fn classify_content(is_system: bool, content: &str) -> MessageType {
    if is_system {
        return MessageType::System;
    }
    let trimmed = content.trim();
    if trimmed == "<Media omitted>" {
        return MessageType::MediaOmitted;
    }
    if trimmed.contains("This message was deleted") || trimmed.contains("You deleted this message") {
        return MessageType::Deleted;
    }
    if trimmed.contains("http://") || trimmed.contains("https://") {
        return MessageType::Link;
    }
    MessageType::Text
}

fn classify_shape(msg_type: MessageType, word_count: u32, content: &str) -> MessageShape {
    if matches!(msg_type, MessageType::MediaOmitted | MessageType::Deleted) {
        return MessageShape::Placeholder;
    }
    if word_count == 0 {
        return MessageShape::EmojiOnly;
    }
    let has_alnum = content.chars().any(|c| c.is_alphanumeric());
    if !has_alnum {
        return MessageShape::EmojiOnly;
    }
    match word_count {
        1 => MessageShape::SingleWord,
        2..=5 => MessageShape::Short,
        6..=20 => MessageShape::Medium,
        _ => MessageShape::Long,
    }
}

fn strip_unicode_isolates(text: &str) -> String {
    text.chars()
        .filter(|&c| !('\u{2066}'..='\u{2069}').contains(&c))
        .collect()
}

fn build_message(id: i64, group_id: &str, timestamp: i64, raw_rest: &str) -> Message {
    let (sender, content, is_system) = match raw_rest.split_once(": ") {
        Some((candidate_sender, body)) if !is_system_candidate(candidate_sender) => (
            strip_unicode_isolates(candidate_sender.trim()),
            strip_unicode_isolates(body),
            false,
        ),
        _ => (String::new(), strip_unicode_isolates(raw_rest), true),
    };

    let msg_type = classify_content(is_system, &content);
    let char_count = content.chars().count() as u32;
    let word_count = content.split_whitespace().count() as u32;
    let shape = classify_shape(msg_type, word_count, &content);

    Message {
        id,
        group_id: group_id.to_string(),
        timestamp,
        sender,
        content,
        msg_type,
        char_count,
        word_count,
        shape,
    }
}

/// Stream-parse a WhatsApp chat export from any `BufRead` source without loading the file upfront.
pub fn parse_whatsapp_reader<R: BufRead>(reader: R, group_id: &str) -> AppResult<ParsedChat> {
    let mut messages = Vec::new();
    let mut members = BTreeSet::new();
    let mut stats = ParseStats::default();

    let mut pending_ts: Option<i64> = None;
    let mut pending_rest = String::new();
    let mut line_buf = String::new();
    let mut reader = reader;

    loop {
        line_buf.clear();
        let bytes_read = reader.read_line(&mut line_buf)?;
        if bytes_read == 0 {
            break;
        }
        stats.total_lines += 1;
        let line = line_buf
            .trim_end_matches(['\r', '\n'])
            .trim_start_matches('\u{FEFF}');

        if let Some(parsed) = parse_line_header(line) {
            if let Some(ts) = pending_ts.take() {
                let msg = build_message(messages.len() as i64, group_id, ts, &pending_rest);
                if msg.msg_type == MessageType::System {
                    stats.system_messages += 1;
                } else if !msg.sender.is_empty() {
                    members.insert(msg.sender.clone());
                }
                messages.push(msg);
                pending_rest.clear();
            }

            if let Some(ts) = parse_datetime(parsed.date_str, parsed.time_str) {
                pending_ts = Some(ts);
                pending_rest.push_str(parsed.remainder);
            } else {
                stats.parse_errors += 1;
            }
        } else if pending_ts.is_some() {
            if !line.trim().is_empty() {
                pending_rest.push('\n');
                pending_rest.push_str(line);
                stats.continuation_lines += 1;
            }
        } else if !line.trim().is_empty() {
            stats.parse_errors += 1;
        }
    }

    if let Some(ts) = pending_ts.take() {
        let msg = build_message(messages.len() as i64, group_id, ts, &pending_rest);
        if msg.msg_type == MessageType::System {
            stats.system_messages += 1;
        } else if !msg.sender.is_empty() {
            members.insert(msg.sender.clone());
        }
        messages.push(msg);
    }

    stats.total_messages = messages.len() as u64;
    stats.unique_members = members.len() as u32;

    Ok(ParsedChat {
        messages,
        members: members.into_iter().collect(),
        stats,
    })
}

/// Stream-parse a WhatsApp `.txt` export from disk.
pub fn parse_whatsapp_file(path: &Path, group_id: &str) -> AppResult<ParsedChat> {
    let file = File::open(path)?;
    let reader = BufReader::with_capacity(64 * 1024, file);
    parse_whatsapp_reader(reader, group_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_parse_standard_android_header() {
        let line = "07/10/24, 9:11 pm - Ashwani: hello world";
        let parsed = parse_line_header(line).expect("Should parse valid header");
        assert_eq!(parsed.date_str, "07/10/24");
        assert_eq!(parsed.time_str, "9:11 pm");
        assert_eq!(parsed.remainder, "Ashwani: hello world");
    }

    #[test]
    fn test_parse_header_with_narrow_space() {
        let line = "07/10/24, 9:11\u{202F}pm - Priyanshu: kya scene";
        let parsed = parse_line_header(line).expect("Should parse header with unicode space");
        assert_eq!(parsed.date_str, "07/10/24");
        assert_eq!(parsed.time_str, "9:11\u{202F}pm");
        assert_eq!(parsed.remainder, "Priyanshu: kya scene");
    }

    #[test]
    fn test_continuation_line_returns_none() {
        let line = "This is a multiline continuation line without a timestamp header";
        assert!(parse_line_header(line).is_none());
    }

    #[test]
    fn test_system_message_header() {
        let line = "07/10/24, 9:11 pm - Messages and calls are end-to-end encrypted. No one outside of this chat...";
        let parsed = parse_line_header(line).expect("Should parse system message header");
        assert_eq!(parsed.date_str, "07/10/24");
        assert_eq!(parsed.time_str, "9:11 pm");
        assert_eq!(
            parsed.remainder,
            "Messages and calls are end-to-end encrypted. No one outside of this chat..."
        );
    }

    #[test]
    fn test_datetime_parsing_12h_with_narrow_space() {
        let ts = parse_datetime("07/10/24", "9:11\u{202F}pm").expect("Should parse 12h PM time");
        assert!(ts > 1_728_000_000);
    }

    #[test]
    fn test_datetime_parsing_24h() {
        let ts =
            parse_datetime("07/10/2024", "21:11").expect("Should parse 24h time with 4-digit year");
        assert!(ts > 1_728_000_000);
    }

    #[test]
    fn test_streaming_reader_multiline_and_classifications() {
        let sample = concat!(
            "07/10/24, 9:11\u{202F}pm - Ashwani created group \"Test\"\n",
            "07/10/24, 9:12\u{202F}pm - Priyanshu: hey @\u{2068}Ashwani\u{2069}\n",
            "second line\n",
            "07/10/24, 9:13\u{202F}pm - Ashwani: <Media omitted>\n",
            "07/10/24, 9:14\u{202F}pm - Vansh: https://example.com\n",
            "07/10/24, 9:15\u{202F}pm - Aaditya: This message was deleted\n"
        );
        let parsed = parse_whatsapp_reader(Cursor::new(sample), "test-group").unwrap();
        assert_eq!(parsed.messages.len(), 5);
        assert_eq!(parsed.stats.system_messages, 1);
        assert_eq!(parsed.stats.continuation_lines, 1);
        assert_eq!(parsed.stats.parse_errors, 0);
        assert_eq!(parsed.members, vec!["Aaditya", "Ashwani", "Priyanshu", "Vansh"]);
        assert_eq!(parsed.messages[1].content, "hey @Ashwani\nsecond line");
        assert_eq!(parsed.messages[2].msg_type, MessageType::MediaOmitted);
        assert_eq!(parsed.messages[3].msg_type, MessageType::Link);
        assert_eq!(parsed.messages[4].msg_type, MessageType::Deleted);
    }

    #[test]
    fn test_uppercase_am_pm_and_dotted_meridiem_parsing() {
        let am_line = "07/10/24, 9:11 AM - Ashwani: morning";
        let pm_line = "07/10/24, 9:11\u{202F}PM - Bharti: evening";
        let dotted_pm_line = "07/10/24, 9:11 p.m. - Priyanshu: night";
        let dotted_am_line = "07/10/24, 9:11\u{202F}A.M. - Vansh: early";

        let am_parsed = parse_line_header(am_line).expect("Should parse uppercase AM header");
        assert_eq!(am_parsed.time_str, "9:11 AM");
        assert_eq!(
            parse_datetime(am_parsed.date_str, am_parsed.time_str),
            parse_datetime("07/10/24", "09:11")
        );

        let pm_parsed = parse_line_header(pm_line).expect("Should parse uppercase PM header");
        assert_eq!(pm_parsed.time_str, "9:11\u{202F}PM");
        assert_eq!(
            parse_datetime(pm_parsed.date_str, pm_parsed.time_str),
            parse_datetime("07/10/24", "21:11")
        );

        let dotted_pm =
            parse_line_header(dotted_pm_line).expect("Should parse dotted p.m. header");
        assert_eq!(dotted_pm.time_str, "9:11 p.m.");
        assert_eq!(
            parse_datetime(dotted_pm.date_str, dotted_pm.time_str),
            parse_datetime("07/10/24", "21:11")
        );

        let dotted_am =
            parse_line_header(dotted_am_line).expect("Should parse dotted A.M. header");
        assert_eq!(dotted_am.time_str, "9:11\u{202F}A.M.");
        assert_eq!(
            parse_datetime(dotted_am.date_str, dotted_am.time_str),
            parse_datetime("07/10/24", "09:11")
        );
    }
}
