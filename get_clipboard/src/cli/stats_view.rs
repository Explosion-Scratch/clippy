use crate::cli::handlers::{terminal_width, write_line};
use crate::data::index;
use crate::data::stats::{self, Item, Stats};
use crate::data::store::human_size;
use crate::util::text::fit_width;
use crate::util::time::now;
use anyhow::Result;
use std::collections::BTreeMap;
use std::io::{IsTerminal, stdout};

const TOP_ITEMS: usize = 10;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub fn run(json: bool) -> Result<()> {
    let stats = stats::compute(&*index::ordered_records()?, now());
    let text = if json {
        serde_json::to_string_pretty(&stats)?
    } else {
        Report::new(&stats).finish()
    };
    write_line(&text)?;
    Ok(())
}

struct Report {
    text: String,
    width: usize,
    color: bool,
}

impl Report {
    fn new(stats: &Stats) -> Self {
        let mut report = Report {
            text: String::new(),
            width: terminal_width().clamp(40, 120),
            color: stdout().is_terminal(),
        };
        report.overview(stats);
        report.bars("By type", &type_rows(stats));
        report.bars("New items by month", &month_rows(stats));
        report.bars("By weekday", &labelled(&WEEKDAYS, &stats.by_weekday));
        report.hours(&stats.by_hour);
        report.items("Copied most often", &stats.top_copied, |item| {
            format!("x{}", item.copy_count)
        });
        report.items("Largest items", &stats.largest, |item| {
            human_size(item.size)
        });
        report
    }

    fn finish(self) -> String {
        self.text.trim_end().to_string()
    }

    fn line(&mut self, line: &str) {
        self.text.push_str(line.trim_end());
        self.text.push('\n');
    }

    fn heading(&mut self, title: &str) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        if self.color {
            self.line(&format!("\u{1b}[1m{title}\u{1b}[0m"));
        } else {
            self.line(title);
        }
    }

    fn overview(&mut self, stats: &Stats) {
        self.heading("Clipboard statistics");
        let days = |count: usize| format!("{count} {}", if count == 1 { "day" } else { "days" });
        let since = stats.history.first().map_or("–", |day| day.date.as_str());
        let busiest = stats.busiest_day.as_ref().map_or("–".into(), |day| {
            format!("{} ({} items)", day.date, day.total)
        });
        for (label, value) in [
            ("Items", stats.total_items.to_string()),
            ("Copies", stats.total_copies.to_string()),
            ("Size", human_size(stats.total_size)),
            ("Since", format!("{since} ({})", days(stats.history.len()))),
            ("Active on", days(stats.active_days)),
            (
                "Average",
                format!("{:.1} items per day", stats.average_per_day),
            ),
            ("Busiest day", busiest),
            ("Current streak", days(stats.current_streak)),
            ("Longest streak", days(stats.longest_streak)),
        ] {
            self.line(&format!("  {label:<16}{value}"));
        }
    }

    fn bars(&mut self, title: &str, rows: &[(String, usize)]) {
        let Some(most) = rows
            .iter()
            .map(|(_, count)| *count)
            .max()
            .filter(|m| *m > 0)
        else {
            return;
        };
        self.heading(title);
        let bar_width = self.width.saturating_sub(22).min(50);
        for (label, count) in rows {
            let length = (count * bar_width).div_ceil(most);
            let bar = "█".repeat(length);
            let bar = if self.color {
                format!("\u{1b}[34m{bar}\u{1b}[0m")
            } else {
                bar
            };
            self.line(&format!("  {label:<9}{count:>7}  {bar}"));
        }
    }

    fn hours(&mut self, by_hour: &[usize; 24]) {
        const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        let most = by_hour.iter().copied().max().unwrap_or(0);
        if most == 0 {
            return;
        }
        self.heading("By hour");
        let chart: String = by_hour
            .iter()
            .flat_map(|count| {
                let level = LEVELS[count * (LEVELS.len() - 1) / most];
                [level, level]
            })
            .collect();
        self.line(&format!("  {chart}"));
        self.line("  0           6           12          18        23");
    }

    fn items(&mut self, title: &str, items: &[Item], value: impl Fn(&Item) -> String) {
        if items.is_empty() {
            return;
        }
        self.heading(title);
        for item in items.iter().take(TOP_ITEMS) {
            let prefix = format!(
                "  {:>6}  {:<5}  {:>10}  ",
                item.index,
                item.kind,
                value(item)
            );
            let summary = item.summary.as_deref().unwrap_or("(no summary)");
            let summary = fit_width(summary, self.width.saturating_sub(prefix.len()));
            self.line(&format!("{prefix}{summary}"));
        }
    }
}

fn type_rows(stats: &Stats) -> Vec<(String, usize)> {
    let mut rows: Vec<_> = stats
        .type_counts
        .iter()
        .map(|(kind, count)| (kind.to_string(), *count))
        .collect();
    rows.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    rows
}

fn month_rows(stats: &Stats) -> Vec<(String, usize)> {
    let mut months: BTreeMap<&str, usize> = BTreeMap::new();
    for day in &stats.history {
        let month = day.date.get(..7).unwrap_or(&day.date);
        *months.entry(month).or_default() += day.total;
    }
    months
        .into_iter()
        .map(|(month, count)| (month.to_string(), count))
        .collect()
}

fn labelled(labels: &[&str], counts: &[usize]) -> Vec<(String, usize)> {
    labels
        .iter()
        .zip(counts)
        .map(|(label, count)| (label.to_string(), *count))
        .collect()
}
