//! Stats-view insight computation: the typed enum a shell renders
//! as a vertical list of insight cards on the Stats tab.
//!
//! Pure decision logic. The shell collects the DB-driven inputs into
//! an `InsightInput`, calls `compute`, gets back a `Vec<InsightKey>`,
//! and maps each variant to gettext-translated card text. Threshold
//! rules ("preferred time only if ≥10 sessions", "typical only if
//! ≥5", milestone gate, etc.) all live here so the Android shell
//! shows the same cards under the same conditions.

use crate::date_math;
use crate::format::next_session_milestone;

/// Hour-of-day bucket the user practises most in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HourBucket {
    Morning,
    Afternoon,
    Evening,
}

/// Every signal the insight compute needs, in one struct. The shell
/// fills it from a single DB borrow at refresh time.
#[derive(Debug, Default, Clone)]
pub struct InsightInput {
    pub current_streak: u32,
    pub best_streak: u32,
    /// Today and the 29 days before it.
    pub last_30_secs: i64,
    /// The 30 days before those.
    pub prev_30_secs: i64,
    /// 14 days of `(day, secs)` rows, oldest first. Used by the
    /// week-over-week comparison.
    pub daily_totals: Vec<(chrono::NaiveDate, i64)>,
    /// Longest single session ever: `(duration_secs, start_unix)`.
    /// `None` when no sessions are stored.
    pub longest: Option<(i64, i64)>,
    /// Typical (median) session duration in seconds. `0` means
    /// unknown — the typical-session card hides in that case.
    pub typical_secs: i64,
    /// Running average over the last 7 days, in seconds. Zero-days
    /// included.
    pub avg_secs_7d: i64,
    /// Session-count buckets: `(morning, afternoon, evening)`.
    pub hour_buckets: (i64, i64, i64),
    pub session_count: i64,
}

/// Everything the Stats page shows, read in one pass over the log.
#[derive(Debug, Clone)]
pub struct StatsPage {
    pub input: InsightInput,
    pub insights: Vec<InsightKey>,
    pub goal: crate::goal::GoalProgress,
    pub heatmap: Vec<crate::contrib::ContribCell>,
    pub chart: Vec<(chrono::NaiveDate, i64)>,
    /// Every session, a future-dated one too.
    pub total_secs: i64,
    pub label_totals: Vec<(String, i64, i64)>,
}

/// The Stats page at `now_unix`, the chart for `period`, read from one
/// snapshot. A failed read is an error: the apps say so instead of
/// showing an empty history.
pub fn stats_page_from_db(
    db: &crate::db::Database,
    now_unix: i64,
    week_start_dow: i32,
    period: date_math::ChartPeriod,
) -> crate::db::Result<StatsPage> {
    db.snapshot(|| read_page(db, day_of(now_unix), now_unix, week_start_dow, period))
}

/// The chart alone at `now_unix`, for a period change.
pub fn chart_from_db(
    db: &crate::db::Database,
    now_unix: i64,
    period: date_math::ChartPeriod,
) -> crate::db::Result<Vec<(chrono::NaiveDate, i64)>> {
    let today = day_of(now_unix);
    Ok(date_math::chart_series(&crate::db::get_daily_totals_since_from_db(db, period.window_start(today))?, today, period))
}

/// The local day of `now_unix`: one clock read gives every figure its today.
fn day_of(now_unix: i64) -> chrono::NaiveDate {
    chrono::DateTime::from_timestamp(now_unix, 0)
        .map_or_else(crate::time::today_local, |t| t.with_timezone(&chrono::Local).date_naive())
}

#[cfg(test)]
thread_local! {
    /// Runs between the page's first read and the rest, for a test.
    static BETWEEN_READS: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

fn read_page(
    db: &crate::db::Database,
    today: chrono::NaiveDate,
    now_unix: i64,
    week_start_dow: i32,
    period: date_math::ChartPeriod,
) -> crate::db::Result<StatsPage> {
    use crate::db as d;
    let all = d::get_daily_totals_from_db(db)?;
    #[cfg(test)]
    BETWEEN_READS.with_borrow(|between| between.as_ref().map(|f| f()));
    let days_ago = |n| today - chrono::Duration::days(n);
    // The days come sorted; `from` on, as a slice.
    let since = |from| &all[all.partition_point(|(day, _)| *day < from)..];
    // A session dated later than today is in no window and no streak.
    let past = &all[..all.partition_point(|(day, _)| *day <= today)];
    let sum = |from, to| -> i64 { since(from).iter().take_while(|(day, _)| *day <= to).map(|(_, secs)| secs).sum() };
    let days: Vec<_> = past.iter().map(|(day, _)| *day).collect();
    let (session_count, total_secs) = d::session_count_and_total_from_db(db)?;
    let input = InsightInput {
        current_streak: d::current_streak(&days, today),
        best_streak: d::best_streak(&days, today),
        last_30_secs: sum(days_ago(29), today),
        prev_30_secs: sum(days_ago(59), days_ago(30)),
        daily_totals: since(days_ago(13)).iter().copied().take_while(|(day, _)| *day <= today).collect(),
        longest: d::get_longest_session_from_db(db)?.map(|(_, s)| (i64::from(s.duration_secs), s.start_unix())),
        typical_secs: d::get_median_duration_secs_from_db(db)?.map_or(0, i64::from),
        avg_secs_7d: sum(days_ago(6), today) / 7,
        hour_buckets: d::hour_buckets_from_db(db)?,
        session_count,
    };
    let goal = crate::goal::compute(sum(today, today), crate::goal::daily_goal_mins_from_db(db)?);
    Ok(StatsPage {
        insights: compute(&input, now_unix, week_start_dow),
        // 13 weeks reach back past the grid's first cell.
        heatmap: crate::contrib::build_grid(today, week_start_dow, &since(days_ago(13 * 7)).iter().copied().collect(), goal.goal_mins),
        chart: date_math::chart_series(since(period.window_start(today)), today, period),
        total_secs,
        label_totals: d::label_totals_seconds_from_db(db)?,
        input,
        goal,
    })
}

/// Typed key the shell renders into a translated card. Variants
/// carry the substitution values; the shell composes the gettext
/// template + interpolates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsightKey {
    CurrentStreak {
        days: u32,
        note: StreakNote,
    },
    /// `pct` is the size of the change, `trend` its direction.
    WeekOverWeek {
        trend: Trend,
        pct: u32,
        this_secs: i64,
        last_secs: i64,
    },
    /// Same shape for the last 30 days against the 30 before —
    /// distinct variant so the shell can use a longer-horizon title.
    ThirtyDayTrend {
        trend: Trend,
        pct: u32,
        this_secs: i64,
        last_secs: i64,
    },
    PreferredTime {
        bucket: HourBucket,
        pct: i32,
    },
    TypicalSession {
        duration_secs: i64,
    },
    LongestSession {
        duration_secs: i64,
        start_unix: i64,
        /// Its date shows the year: the session is from an earlier year.
        with_year: bool,
    },
    NextMilestone {
        target: i64,
        remaining: i64,
    },
    DailyRhythm {
        avg_secs: i64,
    },
    /// Fallback when no other variant fires — typically a fresh
    /// install with no sessions yet.
    NoData,
}

/// What the streak card adds to the day count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreakNote {
    /// More than one day, and at least the best streak.
    Record,
    /// The best streak is longer.
    BestWas(u32),
    /// A one-day streak that is also the best.
    KeepGoing,
}

/// A change's direction: the same counts as up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Up,
    Down,
}

impl Trend {
    /// The sign before a change's size, "+12" or "-12".
    pub fn sign(self) -> char {
        match self {
            Trend::Up => '+',
            Trend::Down => '-',
        }
    }
}

/// The direction and size in percent of `this` against `last` (> 0).
fn trend(this: i64, last: i64) -> (Trend, u32) {
    let pct = ((this - last) as f64 / last as f64 * 100.0).round() as i64;
    (if pct >= 0 { Trend::Up } else { Trend::Down }, pct.unsigned_abs().try_into().unwrap_or(u32::MAX))
}

impl InsightKey {
    /// Single-character glyph Linux uses as the card's icon; the
    /// phone's font lacks these, so Android draws its own icons.
    pub fn glyph(&self) -> &'static str {
        match self {
            InsightKey::CurrentStreak { .. } => "●",
            InsightKey::WeekOverWeek { trend, .. } | InsightKey::ThirtyDayTrend { trend, .. } => match trend {
                Trend::Up => "↗",
                Trend::Down => "↘",
            },
            InsightKey::PreferredTime { .. } => "◔",
            InsightKey::TypicalSession { .. } => "≈",
            InsightKey::LongestSession { .. } => "◆",
            InsightKey::NextMilestone { .. } => "⚑",
            InsightKey::DailyRhythm { .. } => "◷",
            InsightKey::NoData => "✦",
        }
    }

    /// Whether the shell should accent (gtk: `accent` CSS class)
    /// this card. Reserved for variants that signal a noteworthy
    /// milestone — a current-streak record and the lifetime-longest
    /// session today. Trend / threshold cards stay neutral.
    pub fn is_accent(&self) -> bool {
        match self {
            InsightKey::CurrentStreak { note, .. } => *note == StreakNote::Record,
            InsightKey::LongestSession { .. } => true,
            _ => false,
        }
    }
}

/// Run every insight branch and return the variants worth showing.
/// Order matters: the shell renders cards top-to-bottom in the
/// returned order, which matches the gtk shell's prior layout.
///
/// `now_unix` is the reference moment; `week_start_dow` is the
/// locale's first weekday (1=Mon..7=Sun, see
/// `meditate_core::date_math::locale_week_start_dow`).
pub fn compute(input: &InsightInput, now_unix: i64, week_start_dow: i32) -> Vec<InsightKey> {
    let mut out: Vec<InsightKey> = Vec::new();

    // 1. Current streak.
    if input.current_streak > 0 {
        let (days, best) = (input.current_streak, input.best_streak);
        let note = if days > 1 && days >= best {
            StreakNote::Record
        } else if best > days {
            StreakNote::BestWas(best)
        } else {
            StreakNote::KeepGoing
        };
        out.push(InsightKey::CurrentStreak { days, note });
    }

    // 2. Week-over-week (only when last week has data).
    let (this_week, last_week) =
        date_math::week_over_week(&input.daily_totals, now_unix, week_start_dow);
    if last_week > 0 {
        let (trend, pct) = trend(this_week, last_week);
        out.push(InsightKey::WeekOverWeek {
            trend,
            pct,
            this_secs: this_week,
            last_secs: last_week,
        });
    }

    // 3. 30-day trend (only when the 30 days before have data).
    if input.prev_30_secs > 0 {
        let (trend, pct) = trend(input.last_30_secs, input.prev_30_secs);
        out.push(InsightKey::ThirtyDayTrend {
            trend,
            pct,
            this_secs: input.last_30_secs,
            last_secs: input.prev_30_secs,
        });
    }

    // 4. Preferred time of day — only meaningful with ≥10 sessions
    // in the bucket total. Tie-break: morning > evening > afternoon
    // (matches the gtk shell's prior `>=` order).
    let (morn, afte, even) = input.hour_buckets;
    let bucket_total = morn + afte + even;
    if bucket_total >= 10 {
        let (bucket, count) = if morn >= afte && morn >= even {
            (HourBucket::Morning, morn)
        } else if even >= afte {
            (HourBucket::Evening, even)
        } else {
            (HourBucket::Afternoon, afte)
        };
        let pct = (count as f64 / bucket_total as f64 * 100.0).round() as i32;
        out.push(InsightKey::PreferredTime { bucket, pct });
    }

    // 5. Typical (median) session — needs ≥5 sessions to stop
    // being dominated by outliers.
    if input.session_count >= 5 && input.typical_secs > 0 {
        out.push(InsightKey::TypicalSession {
            duration_secs: input.typical_secs,
        });
    }

    // 6. Longest session ever (if any).
    if let Some((duration_secs, start_unix)) = input.longest {
        out.push(InsightKey::LongestSession {
            duration_secs,
            start_unix,
            with_year: crate::format::date_shows_year(start_unix, now_unix),
        });
    }

    // 7. Next milestone — needs ≥5 sessions so "12 until your 5th"
    // doesn't feel patronising to a fresh user.
    if input.session_count >= 5 {
        if let Some((target, remaining)) = next_session_milestone(input.session_count) {
            out.push(InsightKey::NextMilestone { target, remaining });
        }
    }

    // 8. Daily rhythm (7-day running average) — complements
    // TypicalSession by including zero-days.
    if input.avg_secs_7d > 0 {
        out.push(InsightKey::DailyRhythm {
            avg_secs: input.avg_secs_7d,
        });
    }

    if out.is_empty() {
        out.push(InsightKey::NoData);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn baseline() -> InsightInput {
        InsightInput::default()
    }

    #[test]
    fn the_week_card_waits_on_the_first_morning_of_the_week() {
        // Monday 2024-04-15 07:00, nothing yet today, 30 min last
        // Monday: no "-100%" card (#59).
        use chrono::TimeZone;
        let Some(now) = chrono::Local.with_ymd_and_hms(2024, 4, 15, 7, 0, 0).single() else {
            return;
        };
        let input = InsightInput {
            daily_totals: vec![(ymd(2024, 4, 8), 1800)],
            ..baseline()
        };
        let out = compute(&input, now.timestamp(), 1);
        assert!(!out.iter().any(|k| matches!(k, InsightKey::WeekOverWeek { .. })), "{out:?}");

        // The same on Sunday 2024-04-14 where weeks start on Sunday.
        let Some(sunday) = chrono::Local.with_ymd_and_hms(2024, 4, 14, 7, 0, 0).single() else {
            return;
        };
        let input = InsightInput {
            daily_totals: vec![(ymd(2024, 4, 7), 1800)],
            ..baseline()
        };
        let out = compute(&input, sunday.timestamp(), 7);
        assert!(!out.iter().any(|k| matches!(k, InsightKey::WeekOverWeek { .. })), "{out:?}");
    }

    /// Noon of `today`, local time.
    fn noon(today: chrono::NaiveDate) -> i64 {
        crate::time::local_naive_to_unix(today.and_hms_opt(12, 0, 0).unwrap())
    }

    fn page(db: &crate::db::Database, today: chrono::NaiveDate) -> StatsPage {
        stats_page_from_db(db, noon(today), 1, date_math::ChartPeriod::Week).unwrap()
    }

    fn ymd(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn the_stats_page_counts_one_history_everywhere() {
        let db = crate::db::Database::open_in_memory().unwrap();
        let empty = page(&db, ymd(2026, 4, 27));
        assert_eq!(empty.insights, vec![InsightKey::NoData]);
        assert_eq!(empty.chart.len(), 7);
        assert!(empty.chart.iter().all(|(_, secs)| *secs == 0));
        assert_eq!((empty.total_secs, empty.input.session_count, empty.goal.today_mins), (0, 0, 0));

        for (day, secs) in [("2026-04-27", 1200), ("2026-04-26", 600), ("2026-04-25", 300), ("2026-04-20", 900), ("2026-04-28", 5000)] {
            db.insert_session(&crate::db::Session::timer(format!("{day}T10:00:00"), secs, "")).unwrap();
        }
        let p = page(&db, ymd(2026, 4, 27));
        assert_eq!(p.goal.today_mins, 20, "today in the ring");
        let today_cell = p.heatmap.iter().find(|c| c.is_today).unwrap();
        assert_eq!(today_cell.mins, 20, "today in the heatmap");
        assert_eq!(p.heatmap.iter().find(|c| c.date == ymd(2026, 4, 28)).map(|c| (c.is_future, c.mins)), Some((true, 0)));
        assert_eq!(p.chart.first(), Some(&(ymd(2026, 4, 21), 0)));
        assert_eq!(p.chart.last(), Some(&(ymd(2026, 4, 27), 1200)), "today on the chart");
        assert_eq!((p.input.current_streak, p.input.best_streak), (3, 3), "no day after today");
        assert_eq!(p.input.last_30_secs, 3000, "not tomorrow's session");
        assert_eq!(p.input.typical_secs, 900);
        assert_eq!(p.input.avg_secs_7d, 2100 / 7, "the last 7 days");
        assert_eq!(p.total_secs, 8000, "every session");
        assert_eq!(p.input.session_count, 5);

        // A start that isn't a date counts in the total and the count,
        // and in no day.
        db.insert_session(&crate::db::Session::timer("garbage".into(), 100, "")).unwrap();
        let q = page(&db, ymd(2026, 4, 27));
        assert_eq!((q.total_secs, q.input.session_count), (8100, 6), "the tiles cover the same rows");
        assert_eq!((q.goal.today_mins, &q.chart, q.input.best_streak), (20, &p.chart, 3), "no day got it");
    }

    #[test]
    fn a_sync_writing_mid_read_lands_in_no_figure() {
        // A sync commits through its own connection while the page reads.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let app = crate::db::Database::open(&path).unwrap();
        let sync = crate::db::Database::open(&path).unwrap();
        app.insert_session(&crate::db::Session::timer("2026-04-27T10:00:00".into(), 600, "")).unwrap();
        BETWEEN_READS.set(Some(Box::new(move || {
            sync.insert_session(&crate::db::Session::timer("2026-04-27T11:00:00".into(), 600, "")).unwrap();
        })));
        let mid = page(&app, ymd(2026, 4, 27));
        BETWEEN_READS.set(None);
        assert_eq!((mid.goal.today_mins, mid.input.session_count, mid.total_secs), (10, 1, 600), "one moment of the log");
        let after = page(&app, ymd(2026, 4, 27));
        assert_eq!((after.goal.today_mins, after.input.session_count, after.total_secs), (20, 2, 1200));
    }

    #[test]
    fn an_unreadable_log_is_an_error_not_an_empty_page() {
        // #308: a failed read showed 0 minutes and no streak.
        let db = crate::db::Database::open_in_memory().unwrap();
        crate::db::test_helpers::sql(&db, "ALTER TABLE sessions RENAME TO gone");
        let today = ymd(2026, 4, 27);
        assert!(stats_page_from_db(&db, noon(today), 1, date_math::ChartPeriod::Week).is_err());
        assert!(chart_from_db(&db, noon(today), date_math::ChartPeriod::Week).is_err());
        // Each later read too: the labels, the goal setting.
        for table in ["labels", "settings"] {
            let db = crate::db::Database::open_in_memory().unwrap();
            crate::db::test_helpers::sql(&db, &format!("ALTER TABLE {table} RENAME TO gone"));
            assert!(stats_page_from_db(&db, noon(today), 1, date_math::ChartPeriod::Week).is_err(), "{table}");
        }
    }

    #[test]
    fn the_trend_compares_the_last_30_days_with_the_30_before() {
        // A month-to-date total against a whole last month read
        // "Practising less" for most of every month.
        let db = crate::db::Database::open_in_memory().unwrap();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 4, 27).unwrap();
        for (ago, secs) in [(-1, 7000), (0, 600), (29, 300), (30, 1200), (59, 60), (60, 5000)] {
            let day = today - chrono::Duration::days(ago);
            db.insert_session(&crate::db::Session::timer(format!("{}T10:00:00", day.format("%Y-%m-%d")), secs, ""))
            .unwrap();
        }
        let input = page(&db, today).input;
        assert_eq!(input.last_30_secs, 600 + 300, "today back to 29 days ago, not tomorrow");
        assert_eq!(input.prev_30_secs, 1200 + 60, "30 to 59 days ago");
    }

    #[test]
    fn no_data_when_everything_is_empty() {
        let out = compute(&baseline(), 1_700_000_000, 1);
        assert_eq!(out, vec![InsightKey::NoData]);
    }

    #[test]
    fn the_streak_card_names_record_best_or_keep_going() {
        let note = |current, best| {
            let mut input = baseline();
            input.current_streak = current;
            input.best_streak = best;
            match compute(&input, 1_700_000_000, 1)[0] {
                InsightKey::CurrentStreak { days, note } if days == current => note,
                ref other => panic!("{other:?}"),
            }
        };
        assert_eq!(note(5, 5), StreakNote::Record);
        assert_eq!(note(3, 7), StreakNote::BestWas(7));
        assert_eq!(note(1, 7), StreakNote::BestWas(7));
        assert_eq!(note(1, 1), StreakNote::KeepGoing);
    }

    #[test]
    fn a_trend_of_zero_counts_as_up() {
        assert_eq!(trend(600, 600), (Trend::Up, 0));
        assert_eq!(trend(1120, 1000), (Trend::Up, 12));
        assert_eq!(trend(880, 1000), (Trend::Down, 12));
        assert_eq!((Trend::Up.sign(), Trend::Down.sign()), ('+', '-'));
        let mut input = baseline();
        (input.last_30_secs, input.prev_30_secs) = (880, 1000);
        assert!(compute(&input, 1_700_000_000, 1).contains(&InsightKey::ThirtyDayTrend {
            trend: Trend::Down, pct: 12, this_secs: 880, last_secs: 1000,
        }));
    }

    #[test]
    fn preferred_time_only_with_at_least_ten_sessions() {
        let mut input = baseline();
        // 9 total sessions: no PreferredTime card.
        input.hour_buckets = (5, 2, 2);
        let out = compute(&input, 1_700_000_000, 1);
        assert!(
            !out
                .iter()
                .any(|k| matches!(k, InsightKey::PreferredTime { .. })),
            "PreferredTime must hide at <10 sessions in buckets"
        );
        // 10 sessions: card appears, picks morning.
        input.hour_buckets = (5, 2, 3);
        let out = compute(&input, 1_700_000_000, 1);
        assert!(out.contains(&InsightKey::PreferredTime {
            bucket: HourBucket::Morning,
            pct: 50,
        }));
    }

    #[test]
    fn preferred_time_picks_evening_over_afternoon_on_tie() {
        let mut input = baseline();
        // Equal evening + afternoon, morning lower → evening wins
        // because the gtk shell used `even >= afte` after the
        // morning branch failed.
        input.hour_buckets = (1, 5, 5);
        let out = compute(&input, 1_700_000_000, 1);
        assert!(out.contains(&InsightKey::PreferredTime {
            bucket: HourBucket::Evening,
            pct: 45,
        }));
    }

    #[test]
    fn typical_session_only_with_at_least_five_sessions() {
        let mut input = baseline();
        input.typical_secs = 600;
        input.session_count = 4;
        let out = compute(&input, 1_700_000_000, 1);
        assert!(!out
            .iter()
            .any(|k| matches!(k, InsightKey::TypicalSession { .. })));
        input.session_count = 5;
        let out = compute(&input, 1_700_000_000, 1);
        assert!(out.contains(&InsightKey::TypicalSession {
            duration_secs: 600
        }));
    }

    #[test]
    fn longest_session_appears_only_when_some() {
        let mut input = baseline();
        let out = compute(&input, 1_700_000_000, 1);
        assert!(!out
            .iter()
            .any(|k| matches!(k, InsightKey::LongestSession { .. })));
        input.longest = Some((3600, 1_700_000_000));
        let out = compute(&input, 1_700_000_000, 1);
        assert!(out.contains(&InsightKey::LongestSession {
            duration_secs: 3600,
            start_unix: 1_700_000_000,
            with_year: false,
        }));
        let a_year_later = 1_700_000_000 + 400 * 86_400;
        assert!(compute(&input, a_year_later, 1).contains(&InsightKey::LongestSession {
            duration_secs: 3600,
            start_unix: 1_700_000_000,
            with_year: true,
        }));
    }

    #[test]
    fn next_milestone_only_with_at_least_five_sessions() {
        let mut input = baseline();
        input.session_count = 4;
        let out = compute(&input, 1_700_000_000, 1);
        assert!(!out
            .iter()
            .any(|k| matches!(k, InsightKey::NextMilestone { .. })));
        input.session_count = 7;
        let out = compute(&input, 1_700_000_000, 1);
        // First milestone past 7 is 10. 10 - 7 = 3 remaining.
        assert!(out.contains(&InsightKey::NextMilestone {
            target: 10,
            remaining: 3
        }));
    }

    #[test]
    fn daily_rhythm_only_when_avg_positive() {
        let mut input = baseline();
        input.avg_secs_7d = 0;
        let out = compute(&input, 1_700_000_000, 1);
        assert!(!out
            .iter()
            .any(|k| matches!(k, InsightKey::DailyRhythm { .. })));
        input.avg_secs_7d = 600;
        let out = compute(&input, 1_700_000_000, 1);
        assert!(out.contains(&InsightKey::DailyRhythm { avg_secs: 600 }));
    }

    #[test]
    fn order_is_streak_first_then_week_then_trend_etc() {
        let mut input = baseline();
        input.current_streak = 3;
        input.best_streak = 5;
        input.last_30_secs = 4 * 3600;
        input.prev_30_secs = 3 * 3600;
        input.session_count = 12;
        input.typical_secs = 600;
        input.longest = Some((1800, 1_700_000_000));
        input.avg_secs_7d = 700;
        input.hour_buckets = (5, 3, 4);
        let out = compute(&input, 1_700_000_000, 1);
        // First card must be CurrentStreak; LongestSession before
        // NextMilestone before DailyRhythm.
        assert!(matches!(out[0], InsightKey::CurrentStreak { .. }));
        let pos = |k: &InsightKey| out.iter().position(|x| x == k).unwrap();
        let longest = InsightKey::LongestSession {
            duration_secs: 1800,
            start_unix: 1_700_000_000,
            with_year: false,
        };
        let milestone = InsightKey::NextMilestone {
            target: 25,
            remaining: 13,
        };
        let rhythm = InsightKey::DailyRhythm { avg_secs: 700 };
        assert!(out.contains(&longest));
        assert!(out.contains(&milestone));
        assert!(out.contains(&rhythm));
        assert!(pos(&longest) < pos(&milestone));
        assert!(pos(&milestone) < pos(&rhythm));
    }

    #[test]
    fn glyph_per_variant_is_stable_or_follows_the_trend() {
        assert_eq!(
            InsightKey::CurrentStreak { days: 1, note: StreakNote::KeepGoing }.glyph(),
            "●"
        );
        assert_eq!(
            InsightKey::WeekOverWeek { trend: Trend::Up, pct: 12, this_secs: 0, last_secs: 0 }.glyph(),
            "↗"
        );
        assert_eq!(
            InsightKey::WeekOverWeek { trend: Trend::Down, pct: 3, this_secs: 0, last_secs: 0 }.glyph(),
            "↘"
        );
        assert_eq!(
            InsightKey::ThirtyDayTrend { trend: Trend::Up, pct: 0, this_secs: 0, last_secs: 0 }.glyph(),
            "↗"
        );
        assert_eq!(InsightKey::PreferredTime { bucket: HourBucket::Morning, pct: 50 }.glyph(), "◔");
        assert_eq!(InsightKey::TypicalSession { duration_secs: 600 }.glyph(), "≈");
        assert_eq!(InsightKey::LongestSession { duration_secs: 1, start_unix: 0, with_year: false }.glyph(), "◆");
        assert_eq!(InsightKey::NextMilestone { target: 10, remaining: 1 }.glyph(), "⚑");
        assert_eq!(InsightKey::DailyRhythm { avg_secs: 600 }.glyph(), "◷");
        assert_eq!(InsightKey::NoData.glyph(), "✦");
    }

    #[test]
    fn is_accent_only_for_streak_record_and_longest_session() {
        assert!(InsightKey::CurrentStreak { days: 7, note: StreakNote::Record }.is_accent());
        assert!(!InsightKey::CurrentStreak { days: 3, note: StreakNote::BestWas(7) }.is_accent());
        assert!(InsightKey::LongestSession { duration_secs: 1, start_unix: 0, with_year: false }.is_accent());
        // Every other variant is neutral.
        assert!(!InsightKey::WeekOverWeek { trend: Trend::Up, pct: 0, this_secs: 0, last_secs: 0 }.is_accent());
        assert!(!InsightKey::DailyRhythm { avg_secs: 600 }.is_accent());
        assert!(!InsightKey::NoData.is_accent());
    }

    #[test]
    fn no_data_fallback_does_not_fire_when_any_card_present() {
        let mut input = baseline();
        input.current_streak = 1;
        input.best_streak = 1;
        let out = compute(&input, 1_700_000_000, 1);
        assert!(!out.iter().any(|k| matches!(k, InsightKey::NoData)));
    }
}
