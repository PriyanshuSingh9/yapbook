use crate::{Message, MessageType};
use chrono::{DateTime, Datelike, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberCount {
    pub name: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyCount {
    pub date: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsSummary {
    pub total_messages: u64,
    pub total_system_messages: u64,
    pub unique_members: u32,
    pub messages_per_member: Vec<MemberCount>,
    pub heatmap: [[u32; 24]; 7],
    pub max_heatmap_cell: u32,
    pub daily_counts: Vec<DailyCount>,
    pub active_days: u32,
    pub media_omitted_count: u64,
    pub deleted_count: u64,
    pub link_count: u64,
}

/// Compute single-pass O(N) volume, member, and UTC temporal analytics over parsed messages.
pub fn compute_analytics(messages: &[Message]) -> AnalyticsSummary {
    if messages.is_empty() {
        return AnalyticsSummary::default();
    }

    let mut total_messages: u64 = 0;
    let mut total_system_messages: u64 = 0;
    let mut member_counts: HashMap<&str, u64> = HashMap::new();
    let mut heatmap = [[0u32; 24]; 7];
    let mut max_heatmap_cell: u32 = 0;
    let mut daily_map: HashMap<NaiveDate, u32> = HashMap::new();
    let mut media_omitted_count: u64 = 0;
    let mut deleted_count: u64 = 0;
    let mut link_count: u64 = 0;

    for msg in messages {
        if msg.msg_type == MessageType::System {
            total_system_messages += 1;
            continue;
        }

        total_messages += 1;

        if !msg.sender.is_empty() {
            *member_counts.entry(msg.sender.as_str()).or_insert(0) += 1;
        }

        match msg.msg_type {
            MessageType::MediaOmitted => media_omitted_count += 1,
            MessageType::Deleted => deleted_count += 1,
            MessageType::Link => link_count += 1,
            MessageType::Text | MessageType::System => {}
        }

        if let Some(dt) = DateTime::from_timestamp(msg.timestamp, 0) {
            let dow = dt.weekday().num_days_from_monday() as usize;
            let hour = dt.hour() as usize;
            let cell = &mut heatmap[dow][hour];
            *cell += 1;
            if *cell > max_heatmap_cell {
                max_heatmap_cell = *cell;
            }
            *daily_map.entry(dt.date_naive()).or_insert(0) += 1;
        }
    }

    let mut messages_per_member: Vec<MemberCount> = member_counts
        .into_iter()
        .map(|(name, count)| MemberCount {
            name: name.to_string(),
            count,
        })
        .collect();
    messages_per_member.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));

    let mut daily_pairs: Vec<(NaiveDate, u32)> = daily_map.into_iter().collect();
    daily_pairs.sort_by_key(|(date, _)| *date);
    let daily_counts: Vec<DailyCount> = daily_pairs
        .into_iter()
        .map(|(date, count)| DailyCount {
            date: date.format("%Y-%m-%d").to_string(),
            count,
        })
        .collect();

    let unique_members = messages_per_member.len() as u32;
    let active_days = daily_counts.len() as u32;

    AnalyticsSummary {
        total_messages,
        total_system_messages,
        unique_members,
        messages_per_member,
        heatmap,
        max_heatmap_cell,
        daily_counts,
        active_days,
        media_omitted_count,
        deleted_count,
        link_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MessageShape;
    use chrono::NaiveDateTime;

    fn utc_ts(date_time: &str) -> i64 {
        NaiveDateTime::parse_from_str(date_time, "%Y-%m-%d %H:%M:%S")
            .expect("valid test datetime")
            .and_utc()
            .timestamp()
    }

    fn make_msg(id: i64, ts: i64, sender: &str, content: &str, msg_type: MessageType) -> Message {
        Message {
            id,
            group_id: "g1".to_string(),
            timestamp: ts,
            sender: sender.to_string(),
            content: content.to_string(),
            msg_type,
            char_count: content.chars().count() as u32,
            word_count: content.split_whitespace().count() as u32,
            shape: MessageShape::Short,
        }
    }

    #[test]
    fn test_compute_analytics_empty_slice() {
        let summary = compute_analytics(&[]);
        assert_eq!(summary.total_messages, 0);
        assert_eq!(summary.total_system_messages, 0);
        assert_eq!(summary.unique_members, 0);
        assert!(summary.messages_per_member.is_empty());
        assert_eq!(summary.heatmap, [[0u32; 24]; 7]);
        assert_eq!(summary.max_heatmap_cell, 0);
        assert!(summary.daily_counts.is_empty());
        assert_eq!(summary.active_days, 0);
        assert_eq!(summary.media_omitted_count, 0);
        assert_eq!(summary.deleted_count, 0);
        assert_eq!(summary.link_count, 0);
    }

    #[test]
    fn test_compute_analytics_system_messages_only() {
        let msgs = vec![
            make_msg(0, utc_ts("2024-10-07 21:11:00"), "", "Group created", MessageType::System),
            make_msg(1, utc_ts("2024-10-07 21:12:00"), "", "Added member", MessageType::System),
        ];
        let summary = compute_analytics(&msgs);
        assert_eq!(summary.total_messages, 0);
        assert_eq!(summary.total_system_messages, 2);
        assert_eq!(summary.unique_members, 0);
        assert_eq!(summary.active_days, 0);
        assert_eq!(summary.max_heatmap_cell, 0);
    }

    #[test]
    fn test_compute_analytics_counts_heatmap_and_sorting() {
        // 2024-10-07 is Monday (dow = 0), 2024-10-13 is Sunday (dow = 6)
        let mon_14 = utc_ts("2024-10-07 14:05:00");
        let mon_14_b = utc_ts("2024-10-07 14:45:00");
        let sun_03 = utc_ts("2024-10-13 03:10:00");
        let tue_09 = utc_ts("2024-10-08 09:00:00");

        let msgs = vec![
            make_msg(0, mon_14, "", "Ashwani created group", MessageType::System),
            make_msg(1, sun_03, "Priyanshu", "Late message", MessageType::Text),
            make_msg(2, mon_14, "Ashwani", "<Media omitted>", MessageType::MediaOmitted),
            make_msg(3, mon_14_b, "Ashwani", "https://example.com", MessageType::Link),
            make_msg(4, tue_09, "Bharti", "This message was deleted", MessageType::Deleted),
            make_msg(5, mon_14, "Ashwani", "Third msg on monday", MessageType::Text),
        ];

        let summary = compute_analytics(&msgs);

        assert_eq!(summary.total_messages, 5);
        assert_eq!(summary.total_system_messages, 1);
        assert_eq!(summary.unique_members, 3);
        assert_eq!(summary.media_omitted_count, 1);
        assert_eq!(summary.link_count, 1);
        assert_eq!(summary.deleted_count, 1);
        assert_eq!(summary.active_days, 3);

        // Ashwani=3, Bharti=1, Priyanshu=1 (tie broken alphabetically)
        assert_eq!(
            summary.messages_per_member,
            vec![
                MemberCount { name: "Ashwani".to_string(), count: 3 },
                MemberCount { name: "Bharti".to_string(), count: 1 },
                MemberCount { name: "Priyanshu".to_string(), count: 1 },
            ]
        );

        // Monday 14:00 UTC has 3 non-system messages
        assert_eq!(summary.heatmap[0][14], 3);
        // Tuesday 09:00 UTC has 1
        assert_eq!(summary.heatmap[1][9], 1);
        // Sunday 03:00 UTC has 1
        assert_eq!(summary.heatmap[6][3], 1);
        assert_eq!(summary.max_heatmap_cell, 3);

        // Chronological daily counts regardless of input order
        assert_eq!(
            summary.daily_counts,
            vec![
                DailyCount { date: "2024-10-07".to_string(), count: 3 },
                DailyCount { date: "2024-10-08".to_string(), count: 1 },
                DailyCount { date: "2024-10-13".to_string(), count: 1 },
            ]
        );
    }

    #[test]
    fn test_analytics_summary_camel_case_serialization() {
        let msgs = vec![make_msg(0, utc_ts("2024-10-07 10:00:00"), "Ashwani", "hello", MessageType::Text)];
        let summary = compute_analytics(&msgs);
        let json = serde_json::to_string(&summary).expect("serialize analytics");
        assert!(json.contains("\"totalMessages\":1"));
        assert!(json.contains("\"messagesPerMember\""));
        assert!(json.contains("\"maxHeatmapCell\":1"));
        assert!(json.contains("\"dailyCounts\""));
        assert!(json.contains("\"activeDays\":1"));
    }
}
