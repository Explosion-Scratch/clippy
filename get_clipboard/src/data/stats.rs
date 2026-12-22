//! Statistics over the whole history, shared by the CLI and the dashboard.

use crate::data::model::{EntryKind, SearchIndexRecord};
use crate::util::time::{Date, Duration, OffsetDateTime, to_local};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;

const TOP_ITEMS: usize = 20;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total_items: usize,
    /// How often items were copied, counting repeated copies.
    pub total_copies: u64,
    pub total_size: u64,
    /// Items per kind. `html` counts items that contain HTML and overlaps with
    /// the other kinds.
    pub type_counts: BTreeMap<&'static str, usize>,
    /// New items per day, from the first day to today without gaps.
    pub history: Vec<Day>,
    /// New items per hour, only for hours that have any: position of the day in
    /// `history`, hour, and the number of text, image, file and other items.
    pub activity: Vec<[usize; 6]>,
    pub active_days: usize,
    pub average_per_day: f64,
    pub busiest_day: Option<Day>,
    /// Consecutive days with new items, up to today or yesterday.
    pub current_streak: usize,
    pub longest_streak: usize,
    pub by_hour: [usize; 24],
    /// Monday first.
    pub by_weekday: [usize; 7],
    pub top_copied: Vec<Item>,
    pub largest: Vec<Item>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Day {
    /// `YYYY-MM-DD`, local time.
    pub date: String,
    pub text: usize,
    pub image: usize,
    pub file: usize,
    pub other: usize,
    pub total: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub index: usize,
    pub id: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub summary: Option<String>,
    pub copy_count: u64,
    pub size: u64,
}

impl Day {
    fn empty(date: Date) -> Self {
        Day {
            date: date.to_string(),
            text: 0,
            image: 0,
            file: 0,
            other: 0,
            total: 0,
        }
    }

    fn add(&mut self, kind: &EntryKind) {
        self.total += 1;
        match kind {
            EntryKind::Text => self.text += 1,
            EntryKind::Image => self.image += 1,
            EntryKind::File => self.file += 1,
            EntryKind::Other => self.other += 1,
        }
    }
}

/// `records` must be sorted newest first.
pub fn compute(records: &[Arc<SearchIndexRecord>], now: OffsetDateTime) -> Stats {
    let today = to_local(now).date();
    let mut days: BTreeMap<Date, Day> = BTreeMap::new();
    let mut hours: BTreeMap<(Date, u8), [usize; 4]> = BTreeMap::new();
    let mut type_counts = BTreeMap::from([("text", 0), ("image", 0), ("file", 0), ("html", 0)]);
    let mut by_hour = [0; 24];
    let mut by_weekday = [0; 7];
    for record in records {
        let first_seen = to_local(record.first_seen);
        let date = first_seen.date();
        days.entry(date)
            .or_insert_with(|| Day::empty(date))
            .add(&record.kind);
        let kind_position = match record.kind {
            EntryKind::Text => 0,
            EntryKind::Image => 1,
            EntryKind::File => 2,
            EntryKind::Other => 3,
        };
        hours.entry((date, first_seen.hour())).or_default()[kind_position] += 1;
        *type_counts.entry(record.kind.as_str()).or_default() += 1;
        if record
            .detected_formats
            .iter()
            .any(|format| format.to_ascii_lowercase().contains("html"))
        {
            *type_counts.entry("html").or_default() += 1;
        }
        by_hour[usize::from(first_seen.hour())] += 1;
        by_weekday[usize::from(first_seen.weekday().number_days_from_monday())] += 1;
    }

    let first_day = days.keys().next().copied();
    let activity = hours
        .into_iter()
        .filter_map(|((date, hour), [text, image, file, other])| {
            let day = usize::try_from((date - first_day?).whole_days()).ok()?;
            Some([day, usize::from(hour), text, image, file, other])
        })
        .collect();
    let active_days = days.len();
    let busiest_day = days.values().max_by_key(|day| day.total).cloned();
    let mut history = Vec::new();
    let (mut streak, mut longest_streak, mut current_streak) = (0, 0, 0);
    let mut next = first_day;
    let last = days.keys().next_back().copied().map(|date| date.max(today));
    while let (Some(date), Some(last)) = (next, last) {
        match days.remove(&date) {
            Some(day) => {
                streak += 1;
                history.push(day);
            }
            None => {
                // Nothing copied yet today does not end the streak.
                if date != today {
                    streak = 0;
                }
                history.push(Day::empty(date));
            }
        }
        longest_streak = longest_streak.max(streak);
        if date == today {
            current_streak = streak;
        }
        next = date
            .checked_add(Duration::DAY)
            .filter(|following| *following <= last);
    }

    Stats {
        total_items: records.len(),
        total_copies: records.iter().map(|record| record.copy_count).sum(),
        total_size: records.iter().map(|record| record.byte_size).sum(),
        type_counts,
        active_days,
        average_per_day: records.len() as f64 / history.len().max(1) as f64,
        history,
        activity,
        busiest_day,
        current_streak,
        longest_streak,
        by_hour,
        by_weekday,
        top_copied: top(records, |record| record.copy_count),
        largest: top(records, |record| record.byte_size),
    }
}

fn top(records: &[Arc<SearchIndexRecord>], value: fn(&SearchIndexRecord) -> u64) -> Vec<Item> {
    let mut ranked: Vec<_> = records.iter().enumerate().collect();
    ranked.sort_by_key(|(_, record)| Reverse(value(record)));
    ranked
        .into_iter()
        .take(TOP_ITEMS)
        .map(|(index, record)| Item {
            index,
            id: record.hash.clone(),
            kind: record.kind.as_str(),
            summary: record.summary.clone(),
            copy_count: record.copy_count,
            size: record.byte_size,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(first_seen: OffsetDateTime) -> Arc<SearchIndexRecord> {
        Arc::new(SearchIndexRecord {
            hash: "0".into(),
            first_seen,
            last_seen: first_seen,
            kind: EntryKind::Text,
            copy_count: 2,
            summary: None,
            search_text: None,
            detected_formats: Vec::new(),
            byte_size: 1,
        })
    }

    #[test]
    fn history_has_no_gaps_and_streaks_survive_an_empty_today() {
        let now = OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap();
        let days_ago = |days| record(now - Duration::days(days));
        let records = [
            days_ago(1),
            days_ago(2),
            days_ago(5),
            days_ago(6),
            days_ago(7),
        ];

        let stats = compute(&records, now);

        assert_eq!(stats.history.len(), 8);
        assert_eq!(stats.active_days, 5);
        assert_eq!(stats.activity.len(), 5);
        for [day, _, text, ..] in &stats.activity {
            assert_eq!(stats.history[*day].text, *text);
        }
        assert_eq!(stats.total_copies, 10);
        assert_eq!(stats.current_streak, 2);
        assert_eq!(stats.longest_streak, 3);
        assert_eq!(stats.by_hour.iter().sum::<usize>(), 5);
    }

    #[test]
    fn an_empty_history_has_no_days() {
        let stats = compute(&[], OffsetDateTime::UNIX_EPOCH);
        assert!(stats.history.is_empty());
        assert_eq!(stats.average_per_day, 0.0);
    }
}
