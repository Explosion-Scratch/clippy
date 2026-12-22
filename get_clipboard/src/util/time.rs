use anyhow::{Context, Result, bail};
use time::format_description::well_known::Iso8601;
use time::macros::format_description;
pub use time::{Date, Duration, OffsetDateTime};
use time::{PrimitiveDateTime, UtcOffset};

pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

/// Convert to the time zone of this Mac, including daylight saving at `dt`.
pub fn to_local(dt: OffsetDateTime) -> OffsetDateTime {
    UtcOffset::local_offset_at(dt).map_or(dt, |offset| dt.to_offset(offset))
}

/// Local date and time for people.
pub fn format_human(dt: OffsetDateTime) -> String {
    let dt = to_local(dt);
    let format = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    dt.format(&format).unwrap_or_else(|_| dt.to_string())
}

pub fn format_iso(dt: OffsetDateTime) -> String {
    dt.format(&Iso8601::DEFAULT)
        .unwrap_or_else(|_| dt.to_string())
}

/// Accepts ISO 8601, `YYYY-MM-DD`, `YYYY-MM-DD HH:MM:SS` (both local time) and
/// relative ages such as `90m`, `12h`, `7d`, `2w`.
pub fn parse_date(input: &str) -> Result<OffsetDateTime> {
    let input = input.trim();
    if let Ok(dt) = OffsetDateTime::parse(input, &Iso8601::DEFAULT) {
        return Ok(dt);
    }
    let seconds_per_unit = match input.chars().last() {
        Some('m') => 60,
        Some('h') => 3_600,
        Some('d') => 86_400,
        Some('w') => 604_800,
        _ => 0,
    };
    if seconds_per_unit > 0
        && let Ok(amount) = input[..input.len() - 1].parse::<u32>()
    {
        return now()
            .checked_sub(Duration::seconds(i64::from(amount) * seconds_per_unit))
            .context("Date out of range");
    }
    let human_format = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    if let Ok(dt) = PrimitiveDateTime::parse(input, &human_format) {
        return Ok(assume_local(dt));
    }
    if let Ok(date) = parse_day(input) {
        return Ok(assume_local(date.midnight()));
    }
    bail!("Unable to parse date: {input}")
}

pub fn parse_day(input: &str) -> Result<Date> {
    Date::parse(input.trim(), &format_description!("[year]-[month]-[day]"))
        .with_context(|| format!("Unable to parse day: {input}"))
}

fn assume_local(dt: PrimitiveDateTime) -> OffsetDateTime {
    let offset = UtcOffset::local_offset_at(dt.assume_utc()).unwrap_or(UtcOffset::UTC);
    dt.assume_offset(offset)
}
