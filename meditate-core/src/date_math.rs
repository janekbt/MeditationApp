//! Date / weekday arithmetic shared between shells for stats roll-ups.
//!
//! Each app finds the locale's first weekday itself (Linux in its
//! `format.rs`, Android from `java.util.Calendar`); here are:
//! - Pure arithmetic on integer day-of-week values
//!   (`days_since_week_start`) + the `week_over_week` aggregator
//!   that takes a `now_unix` reference moment and a pre-built
//!   date→seconds map. No glib datetime types in the API.

use std::collections::HashMap;

/// Two-tick y-axis decision for the stats chart (max + midpoint).
/// `max` is the data series' largest value floored at 1 so a chart
/// with no totals still draws axis ticks. `mid` is `max / 2`. The
/// shell formats both via its native duration formatter; the
/// decision (max picking + 1-flooring) lives here so any future
/// Android stats view picks the same ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartYAxisTicks {
    pub max: i64,
    pub mid: i64,
}

pub fn chart_y_axis_ticks(values: &[i64]) -> ChartYAxisTicks {
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    ChartYAxisTicks { max, mid: max / 2 }
}

/// A first weekday numbered 1 = Sun … 7 = Sat (POSIX, and Android's
/// `java.util.Calendar`) in this module's 1 = Mon … 7 = Sun; anything
/// else (unset) is Monday.
pub fn week_start_from_sunday_one(n: i32) -> i32 {
    match n {
        1 => 7,
        2..=7 => n - 1,
        _ => 1,
    }
}

/// Days between `today_dow` (1=Mon..7=Sun) and the most recent
/// start-of-week (`week_start_dow`, same numbering). Result is
/// `0..=6`, inclusive of today (0 means today is the first day of
/// the week). Pure modular arithmetic — caller supplies both
/// integers from its native datetime API.
pub fn days_since_week_start(today_dow: i32, week_start_dow: i32) -> i32 {
    (today_dow - week_start_dow + 7).rem_euclid(7)
}

/// Returns (seconds this calendar week so far, seconds in the same
/// portion of last week). Weeks start on `week_start_dow`
/// (1=Mon..7=Sun). The comparison is apples-to-apples: on
/// Wednesday we compare Mon–Wed of the current week against
/// Mon–Wed of the previous week, or Mon–Tue while today has less
/// than a rounded minute.
///
/// `daily_totals` is a list of `(day, seconds)` pairs in any order;
/// `now_unix` is the reference moment, read in local time.
pub fn week_over_week(
    daily_totals: &[(chrono::NaiveDate, i64)],
    now_unix: i64,
    week_start_dow: i32,
) -> (i64, i64) {
    use chrono::{Datelike, Duration};
    let map: HashMap<chrono::NaiveDate, i64> = daily_totals.iter().copied().collect();
    let Some(now) = crate::time::local_dt(now_unix) else {
        return (0, 0);
    };
    let today_dow = now.weekday().number_from_monday() as i32;
    let today = now.date_naive();
    // Today joins once it has a minute of practice (#59); before that a
    // full day last week would face an empty morning.
    let today_counts = crate::format::round_mins(map.get(&today).copied().unwrap_or(0)) >= 1;
    let first = if today_counts { 0 } else { -1 };
    let days = days_since_week_start(today_dow, week_start_dow) + 1 + first;
    let sum_range = |start_offset: i32| -> i64 {
        (0..days)
            .filter_map(|i| today.checked_add_signed(Duration::days(i64::from(start_offset - i))))
            .map(|d| map.get(&d).copied().unwrap_or(0))
            .sum()
    };
    (sum_range(first), sum_range(first - 7))
}

/// What a chart label shows. The shell renders each in its locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XLabelKind {
    /// Localised weekday name (Mon / Tue / …). The 7-day view.
    Weekday,
    /// Localised month abbreviation and day ("Apr 17"). The 28-day
    /// view, every 7th bar.
    MonthShortDay,
    /// The month's letter (or number), where the month changes.
    /// The longer views.
    MonthLetter,
}

/// One label under the chart: it sits at bar `index` and covers `span`
/// bars, up to the next label, so a long one has room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XLabel {
    pub index: usize,
    pub span: usize,
    pub date: chrono::NaiveDate,
    pub kind: XLabelKind,
}

/// The labels under the chart's `bars` of `period`.
pub fn chart_x_labels(bars: &[(chrono::NaiveDate, i64)], period: ChartPeriod) -> Vec<XLabel> {
    use chrono::Datelike;
    let mut labels: Vec<XLabel> = Vec::new();
    for (index, &(date, _)) in bars.iter().enumerate() {
        let kind = match period {
            ChartPeriod::Week => Some(XLabelKind::Weekday),
            ChartPeriod::FourWeeks => (index % 7 == 0).then_some(XLabelKind::MonthShortDay),
            ChartPeriod::ThreeMonths | ChartPeriod::OneYear => {
                (index == 0 || bars[index - 1].0.month() != date.month()).then_some(XLabelKind::MonthLetter)
            }
        };
        match (kind, labels.last_mut()) {
            (Some(kind), _) => labels.push(XLabel { index, span: 1, date, kind }),
            (None, Some(last)) => last.span += 1,
            (None, None) => {}
        }
    }
    labels
}

/// A `MonthLetter` label from the locale's month name: its leading
/// number when it starts with one (Chinese "10月" is "10", not "1"),
/// else its first character.
pub fn month_initial(name: &str) -> String {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() { name.chars().take(1).collect() } else { digits }
}

/// Period selector for the stats chart. `days()` returns how many
/// trailing calendar days the chart should cover. Persisted to
/// settings as the `as_db_str` form so the toggle survives restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartPeriod {
    Week,
    FourWeeks,
    ThreeMonths,
    OneYear,
}

impl ChartPeriod {
    /// How many trailing days this period covers.
    pub fn days(self) -> u32 {
        match self {
            ChartPeriod::Week => 7,
            ChartPeriod::FourWeeks => 28,
            ChartPeriod::ThreeMonths => 91,
            ChartPeriod::OneYear => 365,
        }
    }

    /// The time each bar covers: a day up to four weeks, a week for
    /// three months, a month for a year.
    pub fn unit(self) -> ChartUnit {
        match self {
            ChartPeriod::Week | ChartPeriod::FourWeeks => ChartUnit::Day,
            ChartPeriod::ThreeMonths => ChartUnit::Week,
            ChartPeriod::OneYear => ChartUnit::Month,
        }
    }

    /// First day the chart covers. The year starts on the 1st of the
    /// month 11 months back, so it shows 12 calendar months (#60).
    pub fn window_start(self, today: chrono::NaiveDate) -> chrono::NaiveDate {
        use chrono::Datelike;
        match self {
            ChartPeriod::OneYear => today
                .with_day(1)
                .and_then(|d| d.checked_sub_months(chrono::Months::new(11)))
                .unwrap_or(today),
            _ => today - chrono::Duration::days(i64::from(self.days()) - 1),
        }
    }

    /// Stable string form for persisted settings + toggle-group
    /// active-name values. Order matches the gtk shell's existing
    /// ToggleGroup children so a DB written before this migration
    /// still parses.
    pub fn as_db_str(self) -> &'static str {
        match self {
            ChartPeriod::Week => "1w",
            ChartPeriod::FourWeeks => "4w",
            ChartPeriod::ThreeMonths => "3m",
            ChartPeriod::OneYear => "1y",
        }
    }

    /// Parse a persisted / toggle-group name back into the typed
    /// variant. Unknown / empty input falls back to `Week` — the
    /// default selection.
    pub fn from_db_str(s: &str) -> Self {
        match s {
            "4w" => ChartPeriod::FourWeeks,
            "3m" => ChartPeriod::ThreeMonths,
            "1y" => ChartPeriod::OneYear,
            _ => ChartPeriod::Week,
        }
    }
}

/// The chart's bars for `period` ending today: every day from the
/// window start through today (gaps and future days dropped to the
/// window), rolled up into the period's unit. Both apps
/// draw from this.
pub fn chart_series(
    totals: &[(chrono::NaiveDate, i64)],
    today: chrono::NaiveDate,
    period: ChartPeriod,
) -> Vec<(chrono::NaiveDate, i64)> {
    let map: HashMap<chrono::NaiveDate, i64> = totals.iter().copied().collect();
    let daily: Vec<_> = period
        .window_start(today)
        .iter_days()
        .take_while(|d| *d <= today)
        .map(|d| (d, map.get(&d).copied().unwrap_or(0)))
        .collect();
    aggregate(&daily, period.unit())
}

/// Roll a dense daily series up into `unit`s: months dated by their
/// first day seen, chunks of 7 days, or the days themselves.
fn aggregate(daily: &[(chrono::NaiveDate, i64)], unit: ChartUnit) -> Vec<(chrono::NaiveDate, i64)> {
    use chrono::Datelike;
    match unit {
        ChartUnit::Month => {
            let mut months: Vec<(chrono::NaiveDate, i64)> = Vec::new();
            for &(day, secs) in daily {
                match months.last_mut() {
                    Some((first, sum)) if (first.year(), first.month()) == (day.year(), day.month()) => *sum += secs,
                    _ => months.push((day, secs)),
                }
            }
            months
        }
        ChartUnit::Week => daily.chunks(7).map(|c| (c[0].0, c.iter().map(|(_, s)| s).sum())).collect(),
        ChartUnit::Day => daily.to_vec(),
    }
}

/// The time bucket each chart bar represents; the apps caption the
/// axis ("Minutes / Day", "… / Week", "… / Month") from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartUnit {
    Day,
    Week,
    Month,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_label_keeps_a_leading_number() {
        assert_eq!(month_initial("10月"), "10");
        assert_eq!(month_initial("11月"), "11");
        assert_eq!(month_initial("12月"), "12");
        assert_eq!(month_initial("Янв"), "Я");
        assert_eq!(month_initial("Jan"), "J");
    }

    #[test]
    fn chart_y_axis_ticks_floors_max_at_one() {
        assert_eq!(chart_y_axis_ticks(&[]).max, 1);
        assert_eq!(chart_y_axis_ticks(&[0, 0, 0]).max, 1);
        assert_eq!(chart_y_axis_ticks(&[0]).mid, 0);
    }

    #[test]
    fn each_period_has_its_unit() {
        assert_eq!(ChartPeriod::Week.unit(), ChartUnit::Day);
        assert_eq!(ChartPeriod::FourWeeks.unit(), ChartUnit::Day);
        assert_eq!(ChartPeriod::ThreeMonths.unit(), ChartUnit::Week);
        assert_eq!(ChartPeriod::OneYear.unit(), ChartUnit::Month);
    }

    #[test]
    fn chart_y_axis_ticks_picks_series_max() {
        let t = chart_y_axis_ticks(&[60, 3600, 1200]);
        assert_eq!(t.max, 3600);
        assert_eq!(t.mid, 1800);
    }

    #[test]
    fn sunday_first_weekday_numbers_map_to_monday_first() {
        // POSIX and java.util.Calendar both number 1 = Sunday.
        assert_eq!(week_start_from_sunday_one(1), 7);
        assert_eq!(week_start_from_sunday_one(2), 1);
        assert_eq!(week_start_from_sunday_one(7), 6);
        assert_eq!(week_start_from_sunday_one(0), 1, "unset → Monday");
        assert_eq!(week_start_from_sunday_one(9), 1);
    }

    #[test]
    fn days_since_week_start_zero_when_today_is_start() {
        // Week starts Monday (1), today is Monday (1) → 0.
        assert_eq!(days_since_week_start(1, 1), 0);
        // Week starts Sunday (7), today is Sunday (7) → 0.
        assert_eq!(days_since_week_start(7, 7), 0);
    }

    #[test]
    fn days_since_week_start_wraps_correctly() {
        // Week starts Monday, today is Sunday → 6 days in.
        assert_eq!(days_since_week_start(7, 1), 6);
        // Week starts Sunday, today is Monday → 1 day in.
        assert_eq!(days_since_week_start(1, 7), 1);
        // Week starts Sunday, today is Saturday → 6 days in.
        assert_eq!(days_since_week_start(6, 7), 6);
    }

    #[test]
    fn days_since_week_start_midweek() {
        // Week starts Monday (1), today is Wednesday (3) → 2 days in.
        assert_eq!(days_since_week_start(3, 1), 2);
        // Week starts Sunday (7), today is Wednesday (3) → 3 days in.
        assert_eq!(days_since_week_start(3, 7), 3);
    }

    #[test]
    fn each_chart_label_reaches_to_the_next_one() {
        let today = ymd(2026, 10, 9);
        let bars = chart_series(&[], today, ChartPeriod::FourWeeks);
        let labels = chart_x_labels(&bars, ChartPeriod::FourWeeks);
        let got: Vec<_> = labels.iter().map(|l| (l.index, l.span, l.date, l.kind)).collect();
        assert_eq!(got, [
            (0, 7, ymd(2026, 9, 12), XLabelKind::MonthShortDay),
            (7, 7, ymd(2026, 9, 19), XLabelKind::MonthShortDay),
            (14, 7, ymd(2026, 9, 26), XLabelKind::MonthShortDay),
            (21, 7, ymd(2026, 10, 3), XLabelKind::MonthShortDay),
        ]);
    }

    #[test]
    fn the_week_labels_every_day_and_the_long_views_each_month() {
        let today = ymd(2026, 10, 9);
        let week = chart_x_labels(&chart_series(&[], today, ChartPeriod::Week), ChartPeriod::Week);
        assert_eq!(week.len(), 7);
        assert!(week.iter().all(|l| l.span == 1 && l.kind == XLabelKind::Weekday));
        // 13 weekly bars from 2026-07-11: July 3, August 5, September 4, October 1.
        let quarter = chart_x_labels(&chart_series(&[], today, ChartPeriod::ThreeMonths), ChartPeriod::ThreeMonths);
        let got: Vec<_> = quarter.iter().map(|l| (l.index, l.span, l.kind)).collect();
        assert_eq!(got, [(0, 3, XLabelKind::MonthLetter), (3, 5, XLabelKind::MonthLetter), (8, 4, XLabelKind::MonthLetter), (12, 1, XLabelKind::MonthLetter)]);
        let year = chart_x_labels(&chart_series(&[], today, ChartPeriod::OneYear), ChartPeriod::OneYear);
        assert_eq!(year.len(), 12);
        assert!(year.iter().all(|l| l.span == 1));
    }

    // ── ChartPeriod ───────────────────────────────────────────────────

    #[test]
    fn chart_period_days_per_variant() {
        assert_eq!(ChartPeriod::Week.days(), 7);
        assert_eq!(ChartPeriod::FourWeeks.days(), 28);
        // Whole weeks, so the newest bar isn't a 6-day stub (#24).
        assert_eq!(ChartPeriod::ThreeMonths.days(), 91);
        assert_eq!(ChartPeriod::OneYear.days(), 365);
    }

    #[test]
    fn chart_period_round_trip_via_db_str() {
        for p in [
            ChartPeriod::Week,
            ChartPeriod::FourWeeks,
            ChartPeriod::ThreeMonths,
            ChartPeriod::OneYear,
        ] {
            assert_eq!(ChartPeriod::from_db_str(p.as_db_str()), p);
        }
    }

    #[test]
    fn chart_period_unknown_input_falls_back_to_week() {
        assert_eq!(ChartPeriod::from_db_str(""), ChartPeriod::Week);
        assert_eq!(ChartPeriod::from_db_str("nonsense"), ChartPeriod::Week);
        // The "1w" alias matches the default-not-explicit case.
        assert_eq!(ChartPeriod::from_db_str("1w"), ChartPeriod::Week);
    }

    // ── chart_series ───────────────────────────────────────────────────

    fn ymd(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn the_year_chart_has_twelve_calendar_months() {
        // #60: one bar per calendar month, no half month at the start.
        let totals = [
            (ymd(2025, 10, 20), 999), // before the window
            (ymd(2025, 11, 1), 60),
            (ymd(2025, 11, 30), 40),
            (ymd(2026, 3, 15), 600),
            (ymd(2026, 10, 9), 30),
            (ymd(2026, 10, 12), 999), // after today
        ];
        let bars = chart_series(&totals, ymd(2026, 10, 9), ChartPeriod::OneYear);
        let keys: Vec<String> = bars.iter().map(|(k, _)| k.format("%Y-%m").to_string()).collect();
        assert_eq!(keys, [
            "2025-11", "2025-12", "2026-01", "2026-02", "2026-03", "2026-04",
            "2026-05", "2026-06", "2026-07", "2026-08", "2026-09", "2026-10",
        ]);
        assert_eq!(bars[0].0, ymd(2025, 11, 1));
        let secs: Vec<i64> = bars.iter().map(|(_, v)| *v).collect();
        assert_eq!(secs, [100, 0, 0, 0, 600, 0, 0, 0, 0, 0, 0, 30]);

        let jan = chart_series(&[], ymd(2026, 1, 31), ChartPeriod::OneYear);
        assert_eq!(jan.len(), 12);
        assert_eq!(jan[0].0, ymd(2025, 2, 1));
        assert_eq!(jan[11].0, ymd(2026, 1, 1));
    }

    #[test]
    fn the_week_chart_has_seven_days_ending_today() {
        let totals = [(ymd(2026, 10, 2), 7), (ymd(2026, 10, 3), 5), (ymd(2026, 10, 9), 9)];
        let bars = chart_series(&totals, ymd(2026, 10, 9), ChartPeriod::Week);
        assert_eq!(bars, vec![
            (ymd(2026, 10, 3), 5),
            (ymd(2026, 10, 4), 0),
            (ymd(2026, 10, 5), 0),
            (ymd(2026, 10, 6), 0),
            (ymd(2026, 10, 7), 0),
            (ymd(2026, 10, 8), 0),
            (ymd(2026, 10, 9), 9),
        ]);
    }

    // ── aggregate ─────────────────────────────────────────────────────

    fn daily(rows: &[(u32, u32, i64)]) -> Vec<(chrono::NaiveDate, i64)> {
        rows.iter().map(|&(m, d, v)| (ymd(2024, m, d), v)).collect()
    }

    #[test]
    fn aggregate_short_periods_stay_daily() {
        let rows = daily(&[
            (4, 15, 10),
            (4, 16, 20),
            (4, 17, 30),
        ]);
        assert_eq!(aggregate(&rows, ChartUnit::Day), rows);
    }

    #[test]
    fn aggregate_three_month_view_chunks_into_weeks_of_seven() {
        let rows: Vec<_> = (1..=14).map(|d| (ymd(2024, 4, d), 10)).collect();
        let out = aggregate(&rows, ChartUnit::Week);
        // 14 days → 2 weeks → 2 rows of 70 each.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].1, 70);
        assert_eq!(out[1].1, 70);
        // Key of each chunk is the first day of the week.
        assert_eq!(out[0].0, ymd(2024, 4, 1));
        assert_eq!(out[1].0, ymd(2024, 4, 8));
    }

    #[test]
    fn aggregate_one_year_view_collapses_into_months() {
        // 3 days in April + 3 days in May.
        let rows: Vec<_> = (28..=30).map(|d| (ymd(2024, 4, d), 10)).chain((1..=3).map(|d| (ymd(2024, 5, d), 20))).collect();
        let out = aggregate(&rows, ChartUnit::Month);
        assert_eq!(out.len(), 2);
        // First month: 3 × 10 = 30. Second: 3 × 20 = 60.
        assert_eq!(out[0].1, 30);
        assert_eq!(out[1].1, 60);
    }

    // ── week_over_week ─────────────────────────────────────────────────

    #[test]
    fn week_over_week_returns_zero_when_no_data() {
        let (this_week, last_week) = week_over_week(&[], 1_700_000_000, 1);
        assert_eq!(this_week, 0);
        assert_eq!(last_week, 0);
    }

    #[test]
    fn week_over_week_counts_today_once_it_has_practice() {
        // Pin a Wednesday: 2024-04-17 12:00 local. Build daily totals
        // for that whole week + the previous one, and check both
        // sides of the comparison.
        // Local-tz-aware via chrono::Local; we just need a moment
        // whose local-time weekday is Wednesday on the test machine.
        // 2024-04-17 12:00 UTC is Wednesday in every timezone from
        // -12 to +12 hours away.
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2024, 4, 17, 12, 0, 0).single();
        let Some(now) = now else { return; }; // skip on exotic tz
        let now_unix = now.timestamp();

        let totals = vec![
            (ymd(2024, 4, 15), 100),   // Monday this week
            (ymd(2024, 4, 16), 200),   // Tuesday this week
            (ymd(2024, 4, 17), 300),   // Wednesday this week (today)
            (ymd(2024, 4, 18), 999),   // Thursday — should NOT count
            (ymd(2024, 4, 8),  10),   // Monday last week
            (ymd(2024, 4, 9),  20),   // Tuesday last week
            (ymd(2024, 4, 10),  30),   // Wednesday last week
            (ymd(2024, 4, 11), 888),   // Thursday last week — should NOT count
        ];
        let (this_week, last_week) = week_over_week(&totals, now_unix, 1);
        assert_eq!(this_week, 600);
        assert_eq!(last_week, 60);
    }

    #[test]
    fn week_over_week_leaves_out_today_until_it_has_practice() {
        // Wednesday 2024-04-17, 20 s so far today: it rounds to no
        // minute, so both weeks run through yesterday (#59).
        use chrono::TimeZone;
        let Some(now) = chrono::Local.with_ymd_and_hms(2024, 4, 17, 12, 0, 0).single() else {
            return;
        };
        let totals = vec![
            (ymd(2024, 4, 14),  50),   // Sunday this week
            (ymd(2024, 4, 15), 100),   // Monday this week
            (ymd(2024, 4, 16), 200),   // Tuesday this week
            (ymd(2024, 4, 17),  20),   // today, under 30 s
            (ymd(2024, 4, 7),   5),   // Sunday last week
            (ymd(2024, 4, 8),  10),   // Monday last week
            (ymd(2024, 4, 9),  20),   // Tuesday last week
            (ymd(2024, 4, 10),  30),   // Wednesday last week: not yet compared
        ];
        assert_eq!(week_over_week(&totals, now.timestamp(), 1), (300, 30));
        assert_eq!(week_over_week(&totals, now.timestamp(), 7), (350, 35));
    }
}
