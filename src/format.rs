//! Number → string helpers.
//!
//! Every string in the design goes through one of these, and they carry real
//! rules (when a decimal appears, what a missing rate looks like), so they
//! live apart from the views and are unit-tested. Lives at the crate root
//! rather than under `views` because the tray title needs [`pct`] too.

use crate::diskscan::DATA_VOLUME_DISPLAY_PREFIX;
use std::env;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KIB: f64 = 1024.0;
const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const TIB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;

/// Stand-in for a value that does not exist yet. The first tick has no
/// previous sample to diff against, so every rate legitimately starts here.
pub const PLACEHOLDER: &str = "—";

/// Percentages: one decimal below 100, none above. Process CPU is in
/// single-core units and routinely exceeds 100, where a decimal is noise.
pub fn pct(v: f32) -> String {
    if v < 100.0 {
        format!("{v:.1}%")
    } else {
        format!("{v:.0}%")
    }
}

/// The blank a missing digit leaves: U+2007, which a face draws at the
/// width of its tabular digits. An ordinary space did that job while
/// these figures were in the mono face, where every glyph is one width;
/// in the UI face it is about a third of a digit, and the P-core row's
/// `1.8%` stood three points left of the E-core row's `15.2%`.
const FIGURE_SPACE: char = '\u{2007}';

/// [`pct`] with a [`FIGURE_SPACE`] in front when the integer part is one
/// digit, so a column of `8.0%` / `16.3%` stays put. Pads from the
/// *rendered* digits (`9.96` becomes `10.0%`, no pad).
pub fn pct_col(v: f32) -> String {
    let s = pct(v);
    if integer_digits(&s) == 1 {
        format!("{FIGURE_SPACE}{s}")
    } else {
        s
    }
}

/// Whole-number percent digits (no unit) for a headline figure. No pad:
/// both places that print one stand it against an edge with nothing
/// following it (the long Overview's processor figure at the card's
/// left, the short form's three at its right), so a digit more or less
/// moves nothing else.
pub fn whole_pct(v: f32) -> String {
    format!("{:.0}", v.round().abs())
}

/// Whole watts for the processor caption, floored. Zero (and anything
/// that floors to it — idle leakage, a full battery sitting on AC) is
/// not a figure, so the caption omits it. Negative flow is the same.
pub fn whole_watts(w: f32) -> Option<u32> {
    let n = w.floor();
    (n >= 1.0).then_some(n as u32)
}

/// A load-average figure for the Processor card's footnote. One decimal
/// is where the signal lives — a 10-core machine's 9.6 and 10.4 read on
/// opposite sides of the core count — and past 100 even that is noise.
pub fn load(v: f64) -> String {
    if v < 100.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

fn integer_digits(formatted: &str) -> usize {
    formatted
        .trim_start()
        .trim_end_matches('%')
        .split('.')
        .next()
        .map_or(0, str::len)
}

/// [`gb`] for the menu bar: the same rounding, no unit word — `8.1G`,
/// `12G`. The bar is cramped and the icon beside it already says what
/// the figure is; the status item's tooltip spells it out.
pub fn gb_short(bytes: u64) -> String {
    let v = bytes as f64 / GIB;
    if v < 10.0 {
        format!("{v:.1}G")
    } else {
        format!("{v:.0}G")
    }
}

/// Memory-style capacity, always in GB: "23.4 GB" under ten, "112 GB" over.
pub fn gb(bytes: u64) -> String {
    let v = bytes as f64 / GIB;
    if v < 10.0 {
        format!("{v:.1} GB")
    } else {
        format!("{v:.0} GB")
    }
}

/// Single-core CPU time as an amount, not a rate.
///
/// The unit people actually reason in is core-minutes and core-hours: "this
/// spent 40 minutes of a core today" lands where "2 400 000 ms" does not.
/// Seconds below a minute, because a short-lived process reporting "0m" would
/// look like a bug.
pub fn core_time(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// Whether a process state is worth showing.
///
/// At any instant almost every process is asleep — on a 12-core machine with
/// 700 processes, 696 were `S` and 6 `R`. "Sleeping" is the Unix default, not
/// information, and a sampled state says little anyway: a process using 50% of
/// a core is asleep half the time it is looked at. What does matter is a state
/// that should not persist.
///
/// Written as "not one of the ordinary ones" so an unrecognised state counts
/// as notable rather than being silently hidden.
pub fn notable_status(status: &str) -> bool {
    !matches!(
        status,
        "Sleeping" | "Sleep" | "Runnable" | "Running" | "Run" | "Idle" | "Parked" | "Waking"
    )
}

/// Per-process memory, which spans four orders of magnitude and mostly sits
/// at the bottom of it. Fixing the unit at GB collapses almost every row onto
/// "0.0 GB"/"0.1 GB": on a typical machine every process is under a gigabyte
/// and the median is around 10 MB.
pub fn memory(bytes: u64) -> String {
    let v = bytes as f64;
    if v >= GIB {
        format!("{:.1} GB", v / GIB)
    } else {
        format!("{:.0} MB", v / MIB)
    }
}

/// [`memory`] with its sign, for a change rather than a level: `+1.2 GB`,
/// `−120 MB`. The minus is the typographic one, so it cannot be read
/// as a dash between two things.
pub fn memory_signed(delta: i64) -> String {
    let magnitude = memory(delta.unsigned_abs());
    if delta < 0 {
        format!("−{magnitude}")
    } else {
        format!("+{magnitude}")
    }
}

/// A wall-clock instant as the local time of day, `14:20`. For a line
/// in a day's record, where the date is the heading and the hour is
/// the only thing left to say. `--:--` for an instant with no calendar
/// (before the epoch), which a record never legitimately carries.
pub fn clock(t: SystemTime) -> String {
    let Ok(since) = t.duration_since(UNIX_EPOCH) else {
        return "--:--".into();
    };
    let Ok(stamp) = jiff::Timestamp::from_second(since.as_secs().min(i64::MAX as u64) as i64)
    else {
        return "--:--".into();
    };
    let zoned = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    format!("{:02}:{:02}", zoned.hour(), zoned.minute())
}

/// A process name that is a reverse-DNS identifier
/// (`com.apple.appkit.xpc.openAndSavePanelService`) as its last label —
/// the word that names the program. The vendor prefix filled a 320px row
/// and truncated exactly that word away. Anything else comes back as
/// given: one dot (`spotlightknowledged.updater`), spaces, or a first
/// label that is not a short lower-case domain (`Python3.12.app`) is a
/// name, not an identifier. Display only — search and alert rules keep
/// matching the full name, and the row's tooltip carries it.
pub fn display_name(name: &str) -> &str {
    let first = name.split('.').next().unwrap_or_default();
    let identifier = name.matches('.').count() >= 2
        && !name.contains(char::is_whitespace)
        && (2..=6).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase());
    match name.rsplit('.').next() {
        Some(last) if identifier && !last.is_empty() => last,
        _ => name,
    }
}

/// A past day's heading: `Oct 1 · Yesterday`, `Sep 30 · Wed` (`10月1日 ·
/// 昨天`). The ISO `2026-10-01` it replaces made every heading a small
/// calculation — which day was that? — on a list read to answer exactly
/// that. `date` is the `YYYY-MM-DD` a day's log is named by; anything
/// else comes back as given.
pub fn day_heading(date: &str, today: jiff::civil::Date) -> String {
    use rust_i18n::t;
    let Ok(day) = date.parse::<jiff::civil::Date>() else {
        return date.to_string();
    };
    let months = t!("time.months").to_string();
    let month = months
        .split(',')
        .nth(day.month() as usize - 1)
        .unwrap_or_default()
        .trim()
        .to_string();
    let md = t!(
        "time.month_day",
        month = month,
        m = day.month(),
        d = day.day()
    )
    .to_string();
    let relative = match day.until(today).map(|span| span.get_days()) {
        Ok(0) => t!("time.today").to_string(),
        Ok(1) => t!("time.yesterday").to_string(),
        _ => {
            let weekdays = t!("time.weekdays").to_string();
            weekdays
                .split(',')
                .nth(day.weekday().to_monday_zero_offset() as usize)
                .unwrap_or_default()
                .trim()
                .to_string()
        }
    };
    format!("{md} · {relative}")
}

/// A wall-clock instant as the local calendar date, `2026-09-01`. For a
/// file's modification time, which can be years back — [`ago`] stops at
/// hours. ISO order reads the same in both locales. `—` for an instant
/// before the epoch.
pub fn date(t: SystemTime) -> String {
    let Ok(since) = t.duration_since(UNIX_EPOCH) else {
        return "—".into();
    };
    let Ok(stamp) = jiff::Timestamp::from_second(since.as_secs().min(i64::MAX as u64) as i64)
    else {
        return "—".into();
    };
    let zoned = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    format!(
        "{:04}-{:02}-{:02}",
        zoned.year(),
        zoned.month(),
        zoned.day()
    )
}

/// Disk-style capacity, promoting to TB past a terabyte.
///
/// Below 1 GiB this used to round to `0 GB`, so a 400 MB installer
/// painted "0 GB free of 0 GB · 36% used" — a used percent next to two
/// zeros looks like a broken collector, not a small volume. Megabytes
/// until a gigabyte, one decimal under 10 GB (same rule as [`gb`]),
/// whole GB after that.
pub fn capacity(bytes: u64) -> String {
    let v = bytes as f64;
    if v >= TIB {
        format!("{:.1} TB", v / TIB)
    } else if v >= GIB {
        let gb = v / GIB;
        if gb < 10.0 {
            format!("{gb:.1} GB")
        } else {
            format!("{gb:.0} GB")
        }
    } else {
        format!("{:.0} MB", v / MIB)
    }
}

/// Throughput. `None` means the collector had no previous sample.
///
/// GB/s exists for the loopback row and a fast disk: programs talking
/// over 127.0.0.1 move at memory speed, and "15131.3 MB/s" made a reader
/// count digits to learn it was fifteen gigabytes.
pub fn rate(bytes_per_sec: Option<u64>) -> String {
    let Some(b) = bytes_per_sec else {
        return PLACEHOLDER.to_string();
    };
    let v = b as f64;
    if v >= GIB {
        format!("{:.1} GB/s", v / GIB)
    } else if v >= MIB {
        format!("{:.1} MB/s", v / MIB)
    } else if v >= KIB {
        format!("{:.0} kB/s", v / KIB)
    } else {
        format!("{b} B/s")
    }
}

/// Operations per second, for a drive's IOPS: `1,204/s`. `None` means no
/// baseline yet — the first read after the drive channel came on.
pub fn ops(per_sec: Option<u64>) -> String {
    match per_sec {
        Some(n) => format!("{}/s", thousands(n as usize)),
        None => PLACEHOLDER.to_string(),
    }
}

/// Average time per operation. SSD service times live well under a
/// millisecond, so the precision follows the magnitude: `0.08 ms`,
/// `2.4 ms`, `31 ms` — two decimals on a 31 would be noise, none on a
/// 0.08 would be `0`. `None` is a window with no operations of that
/// kind, where zstats makes no claim.
pub fn millis(ms: Option<f32>) -> String {
    match ms {
        Some(v) if v < 1.0 => format!("{v:.2} ms"),
        Some(v) if v < 10.0 => format!("{v:.1} ms"),
        Some(v) => format!("{v:.0} ms"),
        None => PLACEHOLDER.to_string(),
    }
}

/// Uptime, at most two units: "3d 4h", "4h 12m", "9m". A zero second
/// unit is omitted — "2h", not "2h 00m": on a round figure the trailing
/// zeros read as a glitch, and the precision they claim ("exactly on
/// the hour") is not one a minute-granular label can honour anyway.
///
/// Process rows and battery estimates use this. Overview's processor
/// footnote is tighter and uses [`uptime_short`].
pub fn uptime(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    if d > 0 {
        if h > 0 {
            format!("{d}d {h}h")
        } else {
            format!("{d}d")
        }
    } else if h > 0 {
        if m > 0 {
            format!("{h}h {m:02}m")
        } else {
            format!("{h}h")
        }
    } else {
        format!("{m}m")
    }
}

/// One unit of uptime: "3d", "12h", "9m".
///
/// Overview's processor footnote sits next to the load triple; two units
/// ("12h 07m") made that line a run-on, and a minute on a twelve-hour
/// machine is not a figure anyone glances at. Days win over leftover
/// hours the same way hours win over leftover minutes.
pub fn uptime_short(secs: u64) -> String {
    let d = secs / 86_400;
    if d > 0 {
        return format!("{d}d");
    }
    let h = secs / 3_600;
    if h > 0 {
        return format!("{h}h");
    }
    format!("{}m", secs / 60)
}

/// A keep-awake hold's time left beside the footer's cup, from its whole
/// minutes (`awake::Hold::minutes_left`): "45m" under an hour, hours to
/// one decimal from there ("1.5h", "8.0h"). One figure and one unit, so
/// a glance reads a length without adding "7h 58m" up; the tenth is
/// rounded up as the minutes are, so the eight hours just picked read
/// "8.0h", never "7.9h", and the last minute of an hour is "1.0h" until
/// it is "59m".
pub fn countdown(minutes: u32) -> String {
    if minutes < 60 {
        format!("{minutes}m")
    } else {
        let tenths = minutes.div_ceil(6);
        format!("{}.{}h", tenths / 10, tenths % 10)
    }
}

/// Digit grouping for counts ("48213" → "48,213") — past four digits a
/// bare run of digits stops being readable at a glance.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A finished operation's duration. Seconds stay visible at minute scale
/// ("2m 34s") — that is the resolution a person compares two runs at,
/// which is what this figure is for.
pub fn took(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// How long ago something happened. Copy comes from the active locale.
pub fn ago(elapsed: Duration) -> String {
    use rust_i18n::t;
    let secs = elapsed.as_secs();
    if secs < 60 {
        return t!("time.just_now").to_string();
    }
    // Past a day the minutes are noise and the hours were unreadable:
    // a week-old analysis read "143h 14m ago". Whole days from there.
    if secs >= 86_400 {
        return t!("time.days_ago", d = secs / 86_400).to_string();
    }
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    if h > 0 {
        t!("time.hours_minutes_ago", h = h, m = format!("{m:02}")).to_string()
    } else {
        t!("time.minutes_ago", m = m).to_string()
    }
}

/// How long something has been going on, in the locale's words.
///
/// Not [`uptime`], which is the `4h 12m` shorthand a monospaced column
/// needs. This one sits inside a sentence next to [`ago`] — an alert
/// head reads "3 hours 24 minutes ago · going 1 hour 19 minutes", and
/// having one half spelled out while the other wore `1h 19m` made the
/// two look like different kinds of measurement.
pub fn span(elapsed: Duration) -> String {
    use rust_i18n::t;
    let secs = elapsed.as_secs();
    if secs < 60 {
        return t!("time.under_a_minute").to_string();
    }
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    if h > 0 {
        t!("time.hours_minutes", h = h, m = format!("{m:02}")).to_string()
    } else {
        t!("time.minutes", m = m).to_string()
    }
}

/// `/Users/you/…` collapses to `~/…` — the shared prefix every row would
/// otherwise spend its tooltip width repeating. Pure so it can be tested
/// without touching the real environment.
///
/// The whole-disk scope walks `/System/Volumes/Data`, so its paths
/// arrive wearing that prefix; it is dropped first. Not cosmetic —
/// `/System/Volumes/Data/Users/you/Downloads` and `~/Downloads` are the
/// same inode reached through a firmlink, and showing the mount-point
/// spelling would make a familiar folder look like somewhere strange
/// while also defeating the `~` collapse below.
pub fn tilde_path(path: &str, home: &str) -> String {
    let path = path
        .strip_prefix(DATA_VOLUME_DISPLAY_PREFIX)
        .filter(|rest| rest.starts_with('/'))
        .unwrap_or(path);
    match path.strip_prefix(home) {
        // Component boundary required: /Users/xy must not collapse under
        // a /Users/x home.
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// [`tilde_path`] against this user's `$HOME`, for a path a banner or a
/// card names.
pub fn tilde(path: &Path) -> String {
    tilde_path(
        &path.display().to_string(),
        &env::var("HOME").unwrap_or_default(),
    )
}

/// Durations the way the config file writes them: the settings window's
/// cadence rows, and the Alerts tab's armed list quoting the cooldown.
pub fn humanize(d: Duration) -> String {
    let ms = d.as_millis();
    if ms >= 60_000 && ms.is_multiple_of(60_000) {
        format!("{}m", ms / 60_000)
    } else if ms.is_multiple_of(1_000) {
        format!("{}s", ms / 1_000)
    } else {
        format!("{ms}ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanize_matches_file_form() {
        assert_eq!(humanize(Duration::ZERO), "0s");
        assert_eq!(humanize(Duration::from_secs(2)), "2s");
        assert_eq!(humanize(Duration::from_secs(60)), "1m");
        assert_eq!(humanize(Duration::from_millis(500)), "500ms");
    }

    #[test]
    fn drive_figures_keep_their_precision_where_it_means_something() {
        assert_eq!(ops(Some(1204)), "1,204/s");
        assert_eq!(ops(Some(0)), "0/s");
        assert_eq!(ops(None), PLACEHOLDER);
        assert_eq!(millis(Some(0.083)), "0.08 ms");
        assert_eq!(millis(Some(2.44)), "2.4 ms");
        assert_eq!(millis(Some(31.4)), "31 ms");
        assert_eq!(millis(None), PLACEHOLDER);
    }

    #[test]
    fn clock_reads_the_local_hour_and_minute() {
        let noon = jiff::civil::date(2026, 8, 22)
            .at(14, 20, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(noon.timestamp().as_second() as u64);
        assert_eq!(clock(at), "14:20");
        assert_eq!(clock(UNIX_EPOCH - Duration::from_secs(1)), "--:--");
    }

    #[test]
    fn display_name_shortens_only_reverse_dns_identifiers() {
        assert_eq!(
            display_name("com.apple.appkit.xpc.openAndSavePanelService"),
            "openAndSavePanelService"
        );
        assert_eq!(
            display_name("com.apple.quicklook.ThumbnailsAgent"),
            "ThumbnailsAgent"
        );
        // Names that merely contain dots stay whole.
        assert_eq!(
            display_name("spotlightknowledged.updater"),
            "spotlightknowledged.updater"
        );
        assert_eq!(display_name("Python3.12.app"), "Python3.12.app");
        assert_eq!(display_name("Google Chrome Helper"), "Google Chrome Helper");
        assert_eq!(display_name("com.x.y z"), "com.x.y z");
        assert_eq!(display_name("com.apple."), "com.apple.");
    }

    #[test]
    fn a_past_day_is_headed_with_its_date_and_its_place_in_the_week() {
        let today = jiff::civil::date(2026, 10, 2);
        assert_eq!(day_heading("2026-10-01", today), "Oct 1 · Yesterday");
        assert_eq!(day_heading("2026-09-30", today), "Sep 30 · Wed");
        assert_eq!(day_heading("2026-10-02", today), "Oct 2 · Today");
        assert_eq!(day_heading("not a date", today), "not a date");
    }

    #[test]
    fn date_reads_the_local_calendar_day() {
        let late = jiff::civil::date(2026, 9, 1)
            .at(23, 59, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(late.timestamp().as_second() as u64);
        assert_eq!(date(at), "2026-09-01");
        assert_eq!(date(UNIX_EPOCH - Duration::from_secs(1)), "—");
    }

    #[test]
    fn memory_signed_carries_the_sign() {
        assert_eq!(memory_signed(1200 << 20), "+1.2 GB");
        assert_eq!(memory_signed(-(120 << 20)), "−120 MB");
        assert_eq!(memory_signed(0), "+0 MB");
    }

    #[test]
    fn gb_short_rounds_like_gb_without_the_unit() {
        assert_eq!(gb_short(8_100_000_000), "7.5G");
        assert_eq!(gb_short(12 * 1024 * 1024 * 1024), "12G");
        assert_eq!(gb_short(0), "0.0G");
    }

    #[test]
    fn whole_watts_floors_and_drops_zero() {
        assert_eq!(whole_watts(14.8), Some(14));
        assert_eq!(whole_watts(1.0), Some(1));
        assert_eq!(whole_watts(0.9), None);
        assert_eq!(whole_watts(0.0), None);
        assert_eq!(whole_watts(-0.3), None);
    }

    #[test]
    fn load_keeps_one_decimal_until_it_stops_mattering() {
        assert_eq!(load(0.0), "0.0");
        assert_eq!(load(9.96), "10.0");
        assert_eq!(load(10.44), "10.4");
        assert_eq!(load(123.4), "123");
    }

    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(48_213), "48,213");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    /// The History tab's unit. Core-hours is how you reason about a day's
    /// spending; milliseconds is not.
    #[test]
    fn core_time_reads_as_an_amount_at_every_scale() {
        assert_eq!(core_time(0), "0s");
        assert_eq!(core_time(45_000), "45s");
        // Rolls to minutes exactly at 60s, not at 59.
        assert_eq!(core_time(59_999), "59s");
        assert_eq!(core_time(60_000), "1m");
        assert_eq!(core_time(45 * 60_000), "45m");
        assert_eq!(core_time(3_600_000), "1h 0m");
        // 3h 20m — the shape a real day's top spender takes.
        assert_eq!(core_time(12_000_000), "3h 20m");
    }

    #[test]
    fn percentages_drop_the_decimal_once_past_100() {
        assert_eq!(pct(42.34), "42.3%");
        assert_eq!(pct(9.0), "9.0%");
        // Single-core units: a busy process reads well over 100.
        assert_eq!(pct(612.4), "612%");
        assert_eq!(pct(100.0), "100%");
    }

    #[test]
    fn column_percents_pad_a_space_below_ten() {
        assert_eq!(pct_col(8.0), "\u{2007}8.0%");
        assert_eq!(pct_col(9.94), "\u{2007}9.9%");
        assert_eq!(pct_col(9.96), "10.0%"); // rounds into two digits, no pad
        assert_eq!(pct_col(10.0), "10.0%");
        assert_eq!(pct_col(612.4), "612%");
        assert_eq!(whole_pct(9.4), "9");
        assert_eq!(whole_pct(9.6), "10");
        assert_eq!(whole_pct(16.0), "16");
    }

    #[test]
    fn memory_keeps_one_decimal_only_under_ten_gb() {
        assert_eq!(gb((2.5 * GIB) as u64), "2.5 GB");
        assert_eq!(gb((23.4 * GIB) as u64), "23 GB");
        assert_eq!(gb(0), "0.0 GB");
    }

    #[test]
    fn only_abnormal_states_are_notable() {
        for ordinary in ["Sleeping", "Runnable", "Running", "Idle"] {
            assert!(!notable_status(ordinary), "{ordinary} should be hidden");
        }
        // A zombie has exited but its parent never reaped it; a stopped
        // process is suspended. Both should stand out.
        for odd in ["Zombie", "Stopped", "Dead", "UninterruptibleDiskSleep"] {
            assert!(notable_status(odd), "{odd} should be shown");
        }
        // Unrecognised states are surfaced rather than swallowed.
        assert!(notable_status("SomethingNew"));
    }

    #[test]
    fn process_memory_stays_legible_at_every_scale() {
        // The common case: a median process is tens of megabytes, and in GB
        // it would read "0.0 GB" — indistinguishable from its neighbours.
        assert_eq!(memory((10.0 * MIB) as u64), "10 MB");
        assert_eq!(memory((885.0 * MIB) as u64), "885 MB");
        assert_eq!(memory((2.5 * GIB) as u64), "2.5 GB");
    }

    #[test]
    fn capacity_promotes_to_terabytes() {
        assert_eq!(capacity((994.0 * GIB) as u64), "994 GB");
        assert_eq!(capacity((2.0 * TIB) as u64), "2.0 TB");
    }

    #[test]
    fn capacity_does_not_collapse_small_volumes_to_zero_gb() {
        // The installer card that read "0 GB free of 0 GB · 36% used".
        assert_eq!(capacity((400.0 * MIB) as u64), "400 MB");
        assert_eq!(capacity(0), "0 MB");
        assert_eq!(capacity((2.5 * GIB) as u64), "2.5 GB");
        assert_eq!(capacity((23.4 * GIB) as u64), "23 GB");
    }

    #[test]
    fn missing_rate_renders_as_the_placeholder() {
        // The first tick has nothing to diff against — this is the
        // collector's contract, not an error.
        assert_eq!(rate(None), PLACEHOLDER);
        assert_eq!(rate(Some(0)), "0 B/s");
        assert_eq!(rate(Some((8.4 * MIB) as u64)), "8.4 MB/s");
        assert_eq!(rate(Some((14.8 * GIB) as u64)), "14.8 GB/s");
        assert_eq!(rate(Some((1023.0 * MIB) as u64)), "1023.0 MB/s");
        assert_eq!(rate(Some((420.0 * KIB) as u64)), "420 kB/s");
    }

    #[test]
    fn uptime_shows_at_most_two_units() {
        assert_eq!(uptime(3 * 86_400 + 4 * 3_600 + 30 * 60), "3d 4h");
        assert_eq!(uptime(4 * 3_600 + 12 * 60), "4h 12m");
        assert_eq!(uptime(9 * 60), "9m");
        // Round figures drop the zero unit instead of wearing "00".
        assert_eq!(uptime(2 * 3_600), "2h");
        assert_eq!(uptime(3 * 86_400), "3d");
        assert_eq!(uptime(0), "0m");
    }

    #[test]
    fn uptime_short_keeps_one_unit() {
        assert_eq!(uptime_short(12 * 3_600 + 7 * 60), "12h");
        assert_eq!(uptime_short(3 * 86_400 + 4 * 3_600), "3d");
        assert_eq!(uptime_short(9 * 60), "9m");
        assert_eq!(uptime_short(2 * 3_600), "2h");
        assert_eq!(uptime_short(0), "0m");
    }

    #[test]
    fn countdown_is_minutes_under_an_hour_and_tenths_of_hours_over() {
        assert_eq!(countdown(30), "30m");
        assert_eq!(countdown(59), "59m");
        assert_eq!(countdown(1), "1m");
        assert_eq!(countdown(60), "1.0h");
        assert_eq!(countdown(61), "1.1h");
        assert_eq!(countdown(90), "1.5h");
        assert_eq!(countdown(119), "2.0h");
        assert_eq!(countdown(479), "8.0h");
        assert_eq!(countdown(480), "8.0h");
        assert_eq!(countdown(451), "7.6h");
    }

    #[test]
    fn ago_collapses_the_first_minute() {
        assert_eq!(ago(Duration::from_secs(5)), "just now");
        assert_eq!(ago(Duration::from_secs(12 * 60)), "12m ago");
        assert_eq!(ago(Duration::from_secs(3_600 + 4 * 60)), "1h 04m ago");
        assert_eq!(ago(Duration::from_secs(26 * 3_600 + 4 * 60)), "1d ago");
        assert_eq!(ago(Duration::from_secs(143 * 3_600)), "5d ago");
    }

    #[test]
    fn tilde_path_collapses_home_only() {
        assert_eq!(
            tilde_path("/Users/x/Movies/a.mkv", "/Users/x"),
            "~/Movies/a.mkv"
        );
        assert_eq!(tilde_path("/tmp/a", "/Users/x"), "/tmp/a");
        // An empty home must not turn every path into "~<path>".
        assert_eq!(tilde_path("/tmp/a", ""), "/tmp/a");
        // Prefix only counts on a component boundary.
        assert_eq!(tilde_path("/Users/xy/f", "/Users/x"), "/Users/xy/f");
    }

    /// The whole-disk scope walks the data volume, so its paths arrive
    /// wearing that mount point. They are the same directories reached
    /// through a firmlink, and the reader knows them by their ordinary
    /// names — the prefix comes off before the `~` collapse, not after,
    /// or a home path under it would never collapse at all.
    #[test]
    fn tilde_path_drops_the_data_volume_mount_point() {
        assert_eq!(
            tilde_path("/System/Volumes/Data/Users/x/Movies/a.mkv", "/Users/x"),
            "~/Movies/a.mkv"
        );
        assert_eq!(
            tilde_path("/System/Volumes/Data/System/Library/AssetsV2", "/Users/x"),
            "/System/Library/AssetsV2"
        );
        // The mount point itself is not a path under it.
        assert_eq!(
            tilde_path("/System/Volumes/Data", "/Users/x"),
            "/System/Volumes/Data"
        );
        // A same-named directory elsewhere keeps its full path.
        assert_eq!(
            tilde_path("/System/Volumes/DataSet/x", "/Users/x"),
            "/System/Volumes/DataSet/x"
        );
    }
}
