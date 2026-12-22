use crate::data::model::{EntryKind, SearchIndexRecord};
use crate::util::cancel::CancelFlag;
use crate::util::time::{Date, OffsetDateTime, to_local};
use anyhow::{Context, Result};
use regex::{Regex, RegexBuilder};
use std::cmp::Reverse;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub struct SelectionFilter {
    pub include_text: bool,
    pub include_image: bool,
    pub include_file: bool,
    pub include_other: bool,
    pub include_html: bool,
    pub include_formats: Vec<String>,
}

impl SelectionFilter {
    pub fn matches(&self, record: &SearchIndexRecord) -> bool {
        let kind_filter_active = self.include_text
            || self.include_image
            || self.include_file
            || self.include_other
            || self.include_html;
        let format_filter_active = !self.include_formats.is_empty();

        if !kind_filter_active && !format_filter_active {
            return true;
        }

        let matches_kind = if kind_filter_active {
            (self.include_text && record.kind == EntryKind::Text)
                || (self.include_image && record.kind == EntryKind::Image)
                || (self.include_file && record.kind == EntryKind::File)
                || (self.include_other && record.kind == EntryKind::Other)
                || (self.include_html && contains_format(&record.detected_formats, "html"))
        } else {
            false
        };

        let matches_format = if format_filter_active {
            self.include_formats
                .iter()
                .any(|f| contains_format(&record.detected_formats, f))
        } else {
            false
        };

        matches_kind || matches_format
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Date,
    Copies,
    Size,
    Type,
    Relevance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    Desc,
    Asc,
}

#[derive(Debug, Clone, Default)]
pub struct SearchOptions {
    pub query: Option<String>,
    pub limit: Option<usize>,
    pub offset: usize,
    pub filter: SelectionFilter,
    pub from: Option<OffsetDateTime>,
    pub to: Option<OffsetDateTime>,
    /// First and last local day on which the items were copied for the first time.
    pub added: Option<(Date, Date)>,
    /// First and last local hour (0-23) in which they were copied for the first
    /// time. The range continues after midnight if the last hour is lower.
    pub added_hours: Option<(u8, u8)>,
    /// The same for days of the week, from 1 for Monday to 7 for Sunday.
    pub added_weekdays: Option<(u8, u8)>,
    pub sort: SortOrder,
    pub order: SortDirection,
    pub regex: bool,
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub hash: String,
    /// Position among the matches.
    pub offset: usize,
    /// Position in the whole history, newest first.
    pub global_offset: usize,
}

#[derive(Debug)]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub has_more: bool,
}

/// What an item has to contain to match a query.
enum Matcher {
    Everything,
    /// All words, in any order. Case is ignored.
    Words {
        words: Vec<Regex>,
        hash_prefix: Option<String>,
    },
    Pattern(Regex),
}

impl Matcher {
    fn new(query: &str, is_regex: bool) -> Result<Self> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Matcher::Everything);
        }
        if is_regex {
            return Ok(Matcher::Pattern(case_insensitive(query)?));
        }
        let words = query
            .split_whitespace()
            .map(|word| case_insensitive(&regex::escape(word)))
            .collect::<Result<_>>()?;
        let looks_like_hash = query.len() >= 8 && query.bytes().all(|b| b.is_ascii_hexdigit());
        Ok(Matcher::Words {
            words,
            hash_prefix: looks_like_hash.then(|| query.to_ascii_lowercase()),
        })
    }

    fn matches(&self, record: &SearchIndexRecord) -> bool {
        let contains = |pattern: &Regex| {
            [&record.search_text, &record.summary]
                .into_iter()
                .flatten()
                .any(|text| pattern.is_match(text))
        };
        match self {
            Matcher::Everything => true,
            Matcher::Pattern(pattern) => contains(pattern),
            Matcher::Words { words, hash_prefix } => {
                words.iter().all(contains)
                    || hash_prefix
                        .as_ref()
                        .is_some_and(|prefix| record.hash.starts_with(prefix))
            }
        }
    }
}

fn case_insensitive(pattern: &str) -> Result<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .with_context(|| format!("Invalid search pattern: {pattern}"))
}

/// Search every record. `records` must be sorted newest first.
pub fn search(
    records: &[Arc<SearchIndexRecord>],
    options: &SearchOptions,
    cancel: &CancelFlag,
) -> Result<SearchResult> {
    let query = options.query.as_deref().unwrap_or_default().trim();
    let matcher = Matcher::new(query, options.regex)?;
    let limit = options.limit.unwrap_or(usize::MAX);
    let wanted = options.offset.saturating_add(limit);
    let is_match = |record: &SearchIndexRecord| {
        in_range(record, options.from.as_ref(), options.to.as_ref())
            && was_added_in_range(record, options)
            && options.filter.matches(record)
            && matcher.matches(record)
    };

    let mut matches: Vec<(usize, &Arc<SearchIndexRecord>)> = Vec::new();
    // Records are already in the default order, so that search can stop as
    // soon as the requested page is complete.
    let is_newest_first = options.sort == SortOrder::Date && options.order == SortDirection::Desc;
    for (position, record) in records.iter().enumerate() {
        if position % 128 == 0 {
            cancel.check()?;
        }
        if is_match(record) {
            matches.push((position, record));
            if is_newest_first && matches.len() > wanted {
                break;
            }
        }
    }

    match options.sort {
        SortOrder::Date => {}
        SortOrder::Copies => matches.sort_by_key(|(_, record)| Reverse(record.copy_count)),
        SortOrder::Size => matches.sort_by_key(|(_, record)| Reverse(record.byte_size)),
        SortOrder::Type => matches.sort_by_key(|(_, record)| record.kind.as_str()),
        SortOrder::Relevance => {
            let query = query.to_lowercase();
            matches.sort_by_cached_key(|(_, record)| Reverse(relevance(record, &query)));
        }
    }
    if options.order == SortDirection::Asc {
        matches.reverse();
    }

    let has_more = matches.len() > wanted;
    let hits = matches
        .into_iter()
        .enumerate()
        .skip(options.offset)
        .take(limit)
        .map(|(offset, (global_offset, record))| SearchHit {
            hash: record.hash.clone(),
            offset,
            global_offset,
        })
        .collect();
    Ok(SearchResult { hits, has_more })
}

fn in_range(
    record: &SearchIndexRecord,
    from: Option<&OffsetDateTime>,
    to: Option<&OffsetDateTime>,
) -> bool {
    match (from, to) {
        (Some(start), Some(end)) => record.last_seen >= *start && record.last_seen <= *end,
        (Some(start), None) => record.last_seen >= *start,
        (None, Some(end)) => record.last_seen <= *end,
        (None, None) => true,
    }
}

fn was_added_in_range(record: &SearchIndexRecord, options: &SearchOptions) -> bool {
    if options.added.is_none() && options.added_hours.is_none() && options.added_weekdays.is_none()
    {
        return true;
    }
    let added = to_local(record.first_seen);
    let weekday = added.weekday().number_from_monday();
    options
        .added
        .is_none_or(|(first, last)| (first..=last).contains(&added.date()))
        && is_in_cycle(added.hour(), options.added_hours)
        && is_in_cycle(weekday, options.added_weekdays)
}

fn is_in_cycle(value: u8, range: Option<(u8, u8)>) -> bool {
    range.is_none_or(|(first, last)| {
        if first <= last {
            (first..=last).contains(&value)
        } else {
            value >= first || value <= last
        }
    })
}

fn contains_format(formats: &[String], needle: &str) -> bool {
    formats
        .iter()
        .any(|format| format.to_ascii_lowercase().contains(needle))
}

/// Closer matches in shorter items rank higher.
fn relevance(record: &SearchIndexRecord, query: &str) -> u32 {
    let summary = record.summary.as_deref().unwrap_or_default().to_lowercase();
    let score = if summary == query {
        1_000
    } else if summary.starts_with(query) {
        700
    } else if summary.contains(query) {
        500
    } else {
        200
    };
    let length = record.search_text.as_deref().unwrap_or(&summary).len();
    score + 200_u32.saturating_sub(u32::try_from(length / 20).unwrap_or(u32::MAX))
}

pub fn parse_search_query(query: &str, force_regex: bool) -> (String, bool, SelectionFilter) {
    let mut filter = SelectionFilter::default();
    let mut final_query = query.to_string();
    let mut is_regex = force_regex;

    if query.starts_with("@") {
        match query {
            "@link" => {
                final_query = r"^https?://[^\s]+$".to_string();
                is_regex = true;
            }
            "@email" => {
                final_query = r"^[\w\-\.]+@([\w-]+\.)+[\w-]{2,4}$".to_string();
                is_regex = true;
            }
            "@image" => {
                filter.include_image = true;
                final_query = "".to_string();
            }
            "@file" => {
                filter.include_file = true;
                final_query = "".to_string();
            }
            "@html" => {
                filter.include_html = true;
                final_query = "".to_string();
            }
            "@color" => {
                // Matches hex, rgb, rgba, hsl, hsla
                final_query = r"(#[0-9a-fA-F]{3,8}\b|rgba?\([^)]+\)|hsla?\([^)]+\))".to_string();
                is_regex = true;
            }
            "@path" => {
                final_query = r"^(~|/[^/\s]|[a-zA-Z]:\\)[^\n]*$".to_string();
                is_regex = true;
            }
            _ => {
                // Check for @[thing] syntax
                if query.starts_with("@[") && query.ends_with("]") {
                    // Treat as regex
                    final_query = query[2..query.len() - 1].to_string();
                    is_regex = true;
                }
            }
        }
    }

    (final_query, is_regex, filter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::{EntryKind, SearchIndexRecord};

    fn create_record(
        hash: &str,
        kind: EntryKind,
        formats: Vec<String>,
        summary: Option<String>,
    ) -> SearchIndexRecord {
        SearchIndexRecord {
            hash: hash.to_string(),
            first_seen: OffsetDateTime::UNIX_EPOCH,
            last_seen: OffsetDateTime::UNIX_EPOCH,
            kind,
            copy_count: 1,
            summary,
            search_text: None,
            detected_formats: formats,
            byte_size: 100,
        }
    }

    #[test]
    fn test_parse_search_query_link() {
        let (query, is_regex, _) = parse_search_query("@link", false);
        assert!(is_regex);
        let re = regex::RegexBuilder::new(&query)
            .case_insensitive(true)
            .build()
            .unwrap();

        assert!(re.is_match("https://google.com"));
        assert!(re.is_match("http://example.com/foo"));
        assert!(!re.is_match("foo https://google.com bar"));
    }

    #[test]
    fn test_parse_search_query_email() {
        let (query, is_regex, _) = parse_search_query("@email", false);
        assert!(is_regex);
        let re = regex::RegexBuilder::new(&query)
            .case_insensitive(true)
            .build()
            .unwrap();

        assert!(re.is_match("test@example.com"));
        assert!(re.is_match("foo.bar@baz.co.uk"));
        assert!(!re.is_match("not an email"));
        assert!(!re.is_match("contact: email@inside.text"));
    }

    #[test]
    fn test_search_html_filter() {
        let (_, _, filter) = parse_search_query("@html", false);
        assert!(filter.include_html);

        let record_html =
            create_record("1", EntryKind::Text, vec!["public.html".to_string()], None);
        let record_text = create_record(
            "2",
            EntryKind::Text,
            vec!["public.utf8-plain-text".to_string()],
            None,
        );

        assert!(filter.matches(&record_html));
        assert!(!filter.matches(&record_text));
    }

    fn find(summaries: &[&str], query: &str, regex: bool) -> Vec<String> {
        let records: Vec<_> = summaries
            .iter()
            .map(|summary| {
                let summary = Some(summary.to_string());
                Arc::new(create_record("0", EntryKind::Text, Vec::new(), summary))
            })
            .collect();
        let options = SearchOptions {
            query: Some(query.to_string()),
            regex,
            ..Default::default()
        };
        search(&records, &options, &CancelFlag::default())
            .unwrap()
            .hits
            .iter()
            .map(|hit| summaries[hit.global_offset].to_string())
            .collect()
    }

    #[test]
    fn words_match_in_any_order_and_case() {
        let items = ["Quarterly Report (final).pdf", "report", "QUARTERLY"];
        assert_eq!(find(&items, "report quarterly", false), [items[0]]);
        assert_eq!(find(&items, "(FINAL)", false), [items[0]]);
    }

    #[test]
    fn patterns_keep_their_character_classes() {
        assert_eq!(find(&["a b", "ab"], r"^\S+$", true), ["ab"]);
    }

    #[test]
    fn hours_and_weekdays_can_wrap_around() {
        assert!(is_in_cycle(9, None));
        assert!(is_in_cycle(17, Some((9, 17))));
        assert!(!is_in_cycle(18, Some((9, 17))));
        assert!(is_in_cycle(23, Some((22, 2))));
        assert!(is_in_cycle(1, Some((22, 2))));
        assert!(!is_in_cycle(12, Some((22, 2))));
    }

    #[test]
    fn pages_continue_where_the_previous_one_ended() {
        let records: Vec<_> = (0..5)
            .map(|_| Arc::new(create_record("0", EntryKind::Text, Vec::new(), None)))
            .collect();
        let page = |offset| {
            let options = SearchOptions {
                offset,
                limit: Some(2),
                ..Default::default()
            };
            let result = search(&records, &options, &CancelFlag::default()).unwrap();
            let offsets: Vec<_> = result.hits.iter().map(|hit| hit.offset).collect();
            (offsets, result.has_more)
        };
        assert_eq!(page(0), (vec![0, 1], true));
        assert_eq!(page(2), (vec![2, 3], true));
        assert_eq!(page(4), (vec![4], false));
    }
}
