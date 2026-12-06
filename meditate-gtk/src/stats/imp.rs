use std::cell::{Cell, RefCell};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, cairo, CompositeTemplate};
use glib::clone;

use crate::i18n::{gettext, ngettext};


// ── GObject impl ──────────────────────────────────────────────────────────────

/// A chart's period and its bars.
type ShownChart = (meditate_core::date_math::ChartPeriod, Vec<(chrono::NaiveDate, i64)>);

#[derive(Debug, Default, CompositeTemplate)]
#[template(resource = "/io/github/janekbt/Meditate/ui/stats_view.ui")]
pub struct StatsView {
    // Hero goal
    #[template_child] pub goal_ring:            TemplateChild<gtk::DrawingArea>,
    #[template_child] pub goal_pct_label:       TemplateChild<gtk::Label>,
    #[template_child] pub goal_progress_label:  TemplateChild<gtk::Label>,
    #[template_child] pub goal_sub_label:       TemplateChild<gtk::Label>,
    // Contribution grid
    #[template_child] pub contrib_range_label:  TemplateChild<gtk::Label>,
    #[template_child] pub contrib_grid:         TemplateChild<gtk::Grid>,
    #[template_child] pub contrib_legend_box:   TemplateChild<gtk::Box>,
    // Insights
    #[template_child] pub insights_list:        TemplateChild<gtk::ListBox>,
    // Chart
    #[template_child] pub period_toggle_group:  TemplateChild<adw::ToggleGroup>,
    #[template_child] pub chart_kind_toggle:    TemplateChild<adw::ToggleGroup>,
    #[template_child] pub chart_unit_label:     TemplateChild<gtk::Label>,
    #[template_child] pub chart_container:      TemplateChild<gtk::Box>,
    // Mini-stats
    #[template_child] pub mini_streak_value:    TemplateChild<gtk::Label>,
    #[template_child] pub mini_total_value:     TemplateChild<gtk::Label>,
    #[template_child] pub mini_sessions_value:  TemplateChild<gtk::Label>,
    // By-label breakdown
    #[template_child] pub label_totals_section: TemplateChild<gtk::Box>,
    #[template_child] pub label_totals_list:    TemplateChild<gtk::ListBox>,

    // State
    /// 91 contribution cells, column-major (col × 7 + row). Each cell is a
    /// Gtk.Label: the background colour comes from .contrib-cell.level-*
    /// and the text holds the optional achievement glyph (✔ / ★).
    pub contrib_cells:  RefCell<Vec<gtk::Label>>,
    /// Current daily-goal progress ratio (0.0..=1.0) — redrawn each refresh.
    pub goal_pct:       Cell<f64>,
    /// True once the 91 contribution cells + legend swatches have been built.
    cells_built:        Cell<bool>,
    /// The chart on screen and its period: redrawn for Bars/Line, and
    /// the period a toggle whose read failed goes back to.
    shown:              RefCell<Option<ShownChart>>,
}

#[glib::object_subclass]
impl ObjectSubclass for StatsView {
    const NAME: &'static str = "StatsView";
    type Type = super::StatsView;
    type ParentType = gtk::Widget;

    fn class_init(klass: &mut Self::Class) {
        klass.bind_template();
        klass.set_layout_manager_type::<gtk::BinLayout>();
    }

    fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
        obj.init_template();
    }
}

impl ObjectImpl for StatsView {
    fn constructed(&self) {
        self.parent_constructed();
        self.wire_signals();
        self.install_ring_draw();
    }

    fn dispose(&self) {
        if let Some(w) = self.obj().first_child() { w.unparent() }
    }
}

impl WidgetImpl for StatsView {}

// ── One-time setup ────────────────────────────────────────────────────────────

impl StatsView {
    fn wire_signals(&self) {
        let obj = self.obj();
        self.period_toggle_group.connect_active_name_notify(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().reread_chart()
        ));
        // Bars or line: the same bars, drawn again.
        self.chart_kind_toggle.connect_active_name_notify(clone!(
            #[weak(rename_to = this)] obj,
            move |_| if let Some((period, chart)) = &*this.imp().shown.borrow() {
                this.imp().reload_chart(chart, *period);
            }
        ));
    }

    fn install_ring_draw(&self) {
        // Draw function reads the current pct from the Cell each redraw so
        // reloading progress just needs queue_draw(), not a new closure.
        let obj = self.obj();
        self.goal_ring.set_draw_func(clone!(
            #[weak(rename_to = this)] obj,
            move |area, cr, w, h| {
                let pct = this.imp().goal_pct.get().clamp(0.0, 1.0);
                draw_goal_ring(area, cr, w, h, pct);
            }
        ));
    }

    fn build_contrib_cells_and_legend(&self) {
        // 13 columns × 7 rows — column-major fills week-by-week
        let mut cells = self.contrib_cells.borrow_mut();
        for col in 0..13i32 {
            for row in 0..7i32 {
                let cell = gtk::Label::builder()
                    .css_classes(["contrib-cell"])
                    .label("")
                    .xalign(0.5)
                    .yalign(0.5)
                    .hexpand(true)
                    .vexpand(true)
                    .width_request(14)
                    .height_request(14)
                    .build();
                self.contrib_grid.attach(&cell, col, row, 1, 1);
                cells.push(cell);
            }
        }
        // Legend swatches — 5 levels from 0 (empty) to 4 (max)
        for level in 0..=4 {
            let sw = gtk::Box::builder()
                .css_classes(["contrib-swatch", &format!("level-{level}")])
                .height_request(10)
                .width_request(10)
                .build();
            self.contrib_legend_box.append(&sw);
        }
    }
}

// ── Reload entry points ───────────────────────────────────────────────────────

impl StatsView {
    pub fn reload_all(&self) {
        if !self.cells_built.get() {
            self.build_contrib_cells_and_legend();
            self.cells_built.set(true);
        }
        let period = self.current_chart_period();
        let Some(page) = self.read("stats.page", |db, now| {
            meditate_core::insights::stats_page_from_db(db, now, locale_week_start_dow(), period)
        }) else { return };
        self.reload_goal_ring(&page.goal);
        self.reload_contrib_grid(&page.heatmap);
        self.reload_mini_stats(&page);
        self.show_chart(page.chart, period);
        self.reload_insights(page.insights);
        self.reload_label_totals(page.label_totals);
    }

    /// A period change: the chart alone. A failed read puts the toggle
    /// back to the period the bars show.
    fn reread_chart(&self) {
        let period = self.current_chart_period();
        let shown = self.shown.borrow().as_ref().map(|(p, _)| *p);
        if shown == Some(period) {
            return; // the toggle put back
        }
        match self.read("stats.chart", |db, now| meditate_core::insights::chart_from_db(db, now, period)) {
            Some(chart) => self.show_chart(chart, period),
            None => if let Some(shown) = shown {
                self.period_toggle_group.set_active_name(Some(shown.as_db_str()));
            },
        }
    }

    fn show_chart(&self, chart: Vec<(chrono::NaiveDate, i64)>, period: meditate_core::date_math::ChartPeriod) {
        self.reload_chart(&chart, period);
        self.shown.replace(Some((period, chart)));
    }

    /// `read` on the database at the current time. A failure leaves the page as it
    /// was, says "Stats can't be read" while Stats is on screen, and
    /// marks Stats to re-read (and say it) on the next visit.
    fn read<T>(&self, tag: &str, read: impl FnOnce(&meditate_core::Database, i64) -> meditate_core::db::Result<T>) -> Option<T> {
        let app = self.get_app();
        let result = app.as_ref().and_then(|app| app.with_db(|db| read(db, meditate_core::time::unix_now())));
        match result {
            Some(Ok(value)) => Some(value),
            failed => {
                meditate_core::log(tag, &format!("failed: {:?}", failed.map(|r| r.err())));
                if self.obj().is_mapped() {
                    crate::db::show_in_view(gettext("Stats can't be read"));
                }
                if let Some(app) = app {
                    app.mark_stale(meditate_core::db::Refresh::STATS);
                }
                None
            }
        }
    }

    fn reload_goal_ring(&self, g: &meditate_core::goal::GoalProgress) {
        self.goal_pct.set(g.arc_pct);
        self.goal_ring.queue_draw();
        self.goal_pct_label.set_label(&format!("{}%", g.display_pct));

        // "18m / 20m"
        self.goal_progress_label.set_markup(&format!(
            "{} <span alpha=\"60%\" size=\"60%\">/ {}</span>",
            format_hm_mins(g.today_mins),
            format_hm_mins(g.goal_mins),
        ));
        let sub = match g.status {
            GoalStatus::Reached => gettext("Goal reached ✓ · {duration} today")
                .replace("{duration}", &format_hm_mins(g.today_mins)),
            GoalStatus::InProgress => gettext("{duration} to go today")
                .replace("{duration}", &format_hm_mins(g.remaining_mins)),
        };
        self.goal_sub_label.set_label(&sub);

        // Accessible name for the Cairo-drawn ring — no intrinsic text for
        // screen readers to fall back on.
        let ring_name = gettext("Daily goal: {pct}%, {done} of {goal}")
            .replace("{pct}", &g.display_pct.to_string())
            .replace("{done}", &format_hm_mins(g.today_mins))
            .replace("{goal}", &format_hm_mins(g.goal_mins));
        self.goal_ring.update_property(&[gtk::accessible::Property::Label(&ring_name)]);
    }

    fn reload_contrib_grid(&self, core_cells: &[meditate_core::contrib::ContribCell]) {
        let cells = self.contrib_cells.borrow();
        for (idx, c) in core_cells.iter().enumerate() {
            let cell = &cells[idx];
            for l in 0..=4 { cell.remove_css_class(&format!("level-{l}")); }
            cell.remove_css_class("today");
            cell.set_label("");

            if c.is_future {
                cell.add_css_class("level-0");
                cell.set_opacity(0.3);
                continue;
            }
            cell.set_opacity(1.0);
            cell.add_css_class(&format!("level-{}", c.level));
            // ★ only for days that exceed the daily goal by 20 % or more.
            // On-target days rely on colour intensity alone — a wall of
            // glyphs in a 13×7 grid blurs together and dilutes the signal.
            if c.is_goal_exceeded() { cell.set_label("★"); }
            if c.is_today { cell.add_css_class("today"); }

            // Accessible name — without this the ★ reads as "black star"
            // and empty cells announce nothing useful.
            let readable = crate::time::glib_date(c.date)
                .map_or_else(|| c.date.to_string(), |d| crate::format::heatmap_date(&d));
            cell.update_property(&[gtk::accessible::Property::Label(&heatmap_cell_name(c, &readable))]);
        }

        // Date-range caption: "<oldest month> – <current month>". %b
        // renders through the locale's LC_TIME so no msgid is needed.
        // The oldest cell anchors the left edge.
        let month = |c: Option<&meditate_core::contrib::ContribCell>| {
            c.and_then(|c| crate::time::glib_date(c.date)).and_then(|d| d.format("%b").ok()).map(|s| s.to_string()).unwrap_or_default()
        };
        let range = format!("{} – {}", month(core_cells.first()), month(core_cells.iter().find(|c| c.is_today)));
        self.contrib_range_label.set_label(&range);
    }

    fn reload_insights(&self, keys: Vec<meditate_core::insights::InsightKey>) {
        self.insights_list.remove_all();
        for k in keys {
            self.render_insight(k);
        }
    }

    /// Map a `meditate_core::insights::InsightKey` variant to the
    /// gtk shell's gettext-translated card. The portable decision
    /// lives in core; locale-aware strings + glib::DateTime month
    /// formatting stay here.
    fn render_insight(&self, key: meditate_core::insights::InsightKey) {
        use crate::i18n::{gettext, ngettext};
        use meditate_core::insights::{HourBucket, InsightKey, StreakNote, Trend};
        let glyph = key.glyph();
        let accent = key.is_accent();
        let (title, body) = match &key {
            InsightKey::CurrentStreak { days, note } => {
                let body = match note {
                    StreakNote::Record => ngettext("1 day, new record", "{n} days, new record", *days)
                        .replace("{n}", &days.to_string()),
                    StreakNote::BestWas(best) => ngettext("1 day · best was {best}", "{n} days · best was {best}", *days)
                        .replace("{n}", &days.to_string())
                        .replace("{best}", &best.to_string()),
                    StreakNote::KeepGoing => gettext("1 day · keep going"),
                };
                (gettext("Current streak"), body)
            }
            InsightKey::WeekOverWeek { trend, pct, this_secs, last_secs } => {
                let template = match trend {
                    Trend::Up => gettext("{pct}% up vs last week ({this} vs {last})"),
                    Trend::Down => gettext("{pct}% down vs last week ({this} vs {last})"),
                };
                let body = template
                    .replace("{pct}", &pct.to_string())
                    .replace("{this}", &format_hm_secs(*this_secs))
                    .replace("{last}", &format_hm_secs(*last_secs));
                (gettext("This week's practice"), body)
            }
            InsightKey::ThirtyDayTrend { trend, pct, this_secs, last_secs } => {
                let title = match trend {
                    Trend::Up => gettext("Practising more"),
                    Trend::Down => gettext("Practising less"),
                };
                let body = gettext("{pct}% vs the 30 days before ({this} vs {last})")
                    .replace("{pct}", &format!("{}{pct}", trend.sign()))
                    .replace("{this}", &format_hm_secs(*this_secs))
                    .replace("{last}", &format_hm_secs(*last_secs));
                (title, body)
            }
            InsightKey::PreferredTime { bucket, pct } => {
                let template = match bucket {
                    HourBucket::Morning => gettext("{pct}% of sessions are in the morning"),
                    HourBucket::Afternoon => gettext("{pct}% of sessions are in the afternoon"),
                    HourBucket::Evening => gettext("{pct}% of sessions are in the evening"),
                };
                (gettext("Preferred time"), template.replace("{pct}", &pct.to_string()))
            }
            InsightKey::TypicalSession { duration_secs } => {
                let body = gettext("About {duration}")
                    .replace("{duration}", &format_hm_secs(*duration_secs));
                (gettext("Typical session"), body)
            }
            InsightKey::LongestSession { duration_secs, start_unix, with_year } => {
                let when = glib::DateTime::from_unix_local(*start_unix).ok()
                    .map(|d| crate::format::short_date(&d, *with_year));
                let body = match when {
                    Some(d) => gettext("{duration} on {date}")
                        .replace("{duration}", &format_hm_secs(*duration_secs))
                        .replace("{date}", &d),
                    None => format_hm_secs(*duration_secs),
                };
                (gettext("Longest session"), body)
            }
            InsightKey::NextMilestone { target, remaining } => {
                let body = ngettext(
                    "1 session to your {target}th",
                    "{n} sessions to your {target}th",
                    *remaining as u32,
                )
                    .replace("{n}", &remaining.to_string())
                    .replace("{target}", &target.to_string());
                (gettext("Next milestone"), body)
            }
            InsightKey::DailyRhythm { avg_secs } => {
                let body = gettext("{duration} average over last 7 days")
                    .replace("{duration}", &format_hm_secs(*avg_secs));
                (gettext("Daily rhythm"), body)
            }
            InsightKey::NoData => (
                gettext("No sessions yet"),
                gettext("Complete a meditation to start seeing insights here"),
            ),
        };
        self.append_insight(glyph, &title, &body, accent);
    }

    fn append_insight(&self, icon: &str, title: &str, body: &str, accent: bool) {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(body)
            .activatable(false)
            .build();
        let mut classes = vec!["insight-icon"];
        if accent { classes.push("accent"); }
        // xalign / yalign position the glyph *inside* the label's box;
        // halign / valign only position the label inside its parent. We
        // need both for a visibly centred glyph.
        let bubble = gtk::Label::builder()
            .label(icon)
            .css_classes(classes)
            .width_request(28)
            .height_request(28)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .xalign(0.5)
            .yalign(0.5)
            .build();
        row.add_prefix(&bubble);
        self.insights_list.append(&row);
    }

    fn reload_chart(&self, data: &[(chrono::NaiveDate, i64)], period: meditate_core::date_math::ChartPeriod) {
        let days = period.days();
        // Axis caption tracks the aggregation tier — "/ Day" for
        // the daily views, "/ Week" for 3m, "/ Month" for 1y.
        // The unit decision is portable (core); only the
        // gettext rendering is shell-side.
        {
            use meditate_core::date_math::ChartUnit;
            let label = match meditate_core::date_math::chart_unit_for_days(days) {
                ChartUnit::Day => gettext("Minutes / Day"),
                ChartUnit::Week => gettext("Minutes / Week"),
                ChartUnit::Month => gettext("Minutes / Month"),
            };
            self.chart_unit_label.set_label(&label);
        }

        while let Some(child) = self.chart_container.first_child() {
            self.chart_container.remove(&child);
        }

        let bars_h = 120i32;
        let values: Vec<i64> = data.iter().map(|(_, v)| *v).collect();
        let ticks = meditate_core::date_math::chart_y_axis_ticks(&values);

        // Y-axis with max and midpoint labels
        let y_axis = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .width_request(46)
            .height_request(bars_h)
            .valign(gtk::Align::Start)
            .build();
        y_axis.append(&axis_label(format_hm_secs(ticks.max)));
        y_axis.append(&gtk::Box::builder().vexpand(true).build());
        y_axis.append(&axis_label(format_hm_secs(ticks.mid)));
        y_axis.append(&gtk::Box::builder().vexpand(true).build());

        // Plot area — one DrawingArea that can render bars or a line
        // depending on the chart_line_btn state. We snapshot the data +
        // max + mode into the closure so toggling triggers a full
        // reload and a fresh closure.
        let plot = gtk::DrawingArea::builder()
            .height_request(bars_h)
            .hexpand(true)
            .build();
        let is_line = self.chart_kind_toggle.active_name().as_deref() == Some("line");
        let max_val = ticks.max;
        plot.set_draw_func(move |_, cr, w, h| {
            draw_chart_plot(cr, w, h, &values, max_val, is_line);
        });

        // One column per bar, as the plot draws them; a label spans
        // its bars up to the next label, so the labels cover them all.
        let xlabels_box = gtk::Grid::builder().column_homogeneous(true).hexpand(true).build();
        for label in meditate_core::date_math::chart_x_labels(data, period) {
            let text = gtk::Label::builder()
                .label(x_label_text(label))
                .css_classes(["caption", "dimmed"])
                .halign(if label.span == 1 { gtk::Align::Center } else { gtk::Align::Start })
                .build();
            xlabels_box.attach(&text, label.index as i32, 0, label.span as i32, 1);
        }

        let right_area = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .spacing(4)
            .build();
        right_area.append(&plot);
        right_area.append(&xlabels_box);

        self.chart_container.append(&y_axis);
        self.chart_container.append(&right_area);
    }

    fn reload_mini_stats(&self, page: &meditate_core::insights::StatsPage) {
        let (streak, total, sessions) = (page.input.best_streak, page.total_secs, page.input.session_count);
        use meditate_core::format::{mini_stat_value, MiniStatValue, NO_DATA};
        self.mini_streak_value.set_label(&match mini_stat_value(streak.into()) {
            MiniStatValue::NoData => NO_DATA.to_string(),
            MiniStatValue::Value(_) => crate::format::days_text(streak),
        });
        self.mini_total_value.set_label(&format_hm_compact(total));
        self.mini_sessions_value.set_label(&mini_stat_value(sessions).text(crate::format::thousands_separator()));
    }

    fn reload_label_totals(&self, totals: Vec<(String, i64, i64)>) {
        self.label_totals_list.remove_all();
        if totals.is_empty() {
            // No labeled sessions yet — hide the section entirely rather
            // than show an empty list.
            self.label_totals_section.set_visible(false);
            return;
        }
        self.label_totals_section.set_visible(true);

        for (name, total_secs, n) in totals {
            let subtitle = ngettext("{duration} · 1 session", "{duration} · {n} sessions", n as u32)
                .replace("{n}", &n.to_string())
                .replace("{duration}", &format_hm_secs(total_secs));
            let row = adw::ActionRow::builder()
                .use_markup(false)
                .title(&name)
                .subtitle(&subtitle)
                .activatable(false)
                .build();
            self.label_totals_list.append(&row);
        }
    }

    fn current_chart_period(&self) -> meditate_core::date_math::ChartPeriod {
        let name = self.period_toggle_group.active_name();
        meditate_core::date_math::ChartPeriod::from_db_str(name.as_deref().unwrap_or(""))
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

impl StatsView {
    pub(crate) fn get_app(&self) -> Option<crate::application::MeditateApplication> {
        self.obj()
            .root()
            .and_then(|r| r.downcast::<gtk::Window>().ok())
            .and_then(|w| w.application())
            .and_then(|a| a.downcast::<crate::application::MeditateApplication>().ok())
    }
}


/// First day of the week per the active locale (1=Mon..7=Sun). Pure
/// libc bridge — delegates to core so the Android shell inherits
/// the same detection (with its own fallback for bionic).
pub fn locale_week_start_dow() -> i32 {
    meditate_core::date_math::locale_week_start_dow()
}

fn axis_label(text: String) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(["caption", "dimmed"])
        .halign(gtk::Align::Start)
        .build()
}


/// Render the daily/weekly/monthly data either as bars or as a filled
/// line chart. `values` has one entry per slot along the x-axis.
fn draw_chart_plot(cr: &cairo::Context, w: i32, h: i32, values: &[i64], max_val: i64, is_line: bool) {
    let n = values.len();
    if n == 0 || max_val == 0 { return; }

    let w_f = f64::from(w);
    let h_f = f64::from(h);
    let accent = adw::StyleManager::default().accent_color_rgba();
    let (ar, ag, ab) = (
        f64::from(accent.red()),
        f64::from(accent.green()),
        f64::from(accent.blue()),
    );
    let slot_w = w_f / n as f64;

    if is_line {
        // Points: centre x of each slot, y inverted from ratio.
        let points: Vec<(f64, f64)> = values.iter().enumerate().map(|(i, v)| {
            let x = slot_w * (i as f64 + 0.5);
            let ratio = (*v as f64 / max_val as f64).min(1.0);
            let y = h_f - ratio * h_f;
            (x, y)
        }).collect();

        // Soft area fill under the line.
        cr.set_source_rgba(ar, ag, ab, 0.18);
        cr.move_to(points[0].0, h_f);
        for (x, y) in &points { cr.line_to(*x, *y); }
        cr.line_to(points[n - 1].0, h_f);
        cr.close_path();
        let _ = cr.fill();

        // Stroked line on top.
        cr.set_source_rgba(ar, ag, ab, 1.0);
        cr.set_line_width(2.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        cr.move_to(points[0].0, points[0].1);
        for (x, y) in &points[1..] { cr.line_to(*x, *y); }
        let _ = cr.stroke();

        // Dots at each data point.
        for (x, y) in &points {
            cr.arc(*x, *y, 2.2, 0.0, std::f64::consts::PI * 2.0);
            let _ = cr.fill();
        }
    } else {
        // Bars: 70% of slot width, centred, rounded top corners.
        let gutter = slot_w * 0.15;
        let bar_w = (slot_w - gutter * 2.0).max(1.0);
        let corner_r = (bar_w * 0.2).min(3.0);
        cr.set_source_rgba(ar, ag, ab, 1.0);
        for (i, v) in values.iter().enumerate() {
            if *v == 0 { continue; }
            let ratio = (*v as f64 / max_val as f64).min(1.0);
            let bar_h = (ratio * h_f).max(3.0);
            let x = slot_w * i as f64 + gutter;
            let y = h_f - bar_h;
            // Path: rounded top, square bottom.
            cr.new_sub_path();
            cr.arc(x + corner_r, y + corner_r, corner_r,
                   std::f64::consts::PI, 1.5 * std::f64::consts::PI);
            cr.line_to(x + bar_w - corner_r, y);
            cr.arc(x + bar_w - corner_r, y + corner_r, corner_r,
                   1.5 * std::f64::consts::PI, 2.0 * std::f64::consts::PI);
            cr.line_to(x + bar_w, y + bar_h);
            cr.line_to(x, y + bar_h);
            cr.close_path();
            let _ = cr.fill();
        }
    }
}

fn draw_goal_ring(area: &gtk::DrawingArea, cr: &cairo::Context, w: i32, h: i32, pct: f64) {
    use std::f64::consts::PI;
    let stroke = 8.0f64;
    let size = f64::from(w.min(h));
    let r = (size - stroke) / 2.0;
    let cx = f64::from(w) / 2.0;
    let cy = f64::from(h) / 2.0;

    // libadwaita 1.6+ resolves the current accent color for us, honouring
    // the system accent preference set in gnome-control-center.
    let _ = area;
    let accent = adw::StyleManager::default().accent_color_rgba();
    let (fr, fg, fb) = (
        f64::from(accent.red()),
        f64::from(accent.green()),
        f64::from(accent.blue()),
    );

    // Background track: same hue, 15% alpha
    cr.set_source_rgba(fr, fg, fb, 0.15);
    cr.set_line_width(stroke);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    let _ = cr.stroke();

    if pct > 0.0 {
        cr.set_source_rgba(fr, fg, fb, 1.0);
        cr.set_line_width(stroke);
        cr.set_line_cap(cairo::LineCap::Round);
        let start = -PI / 2.0;
        let end   = start + 2.0 * PI * pct.min(1.0);
        cr.arc(cx, cy, r, start, end);
        let _ = cr.stroke();
    }
}

/// The text of a chart label, in the locale.
fn x_label_text(label: meditate_core::date_math::XLabel) -> String {
    use meditate_core::date_math::XLabelKind;
    let Some(date) = crate::time::glib_date(label.date) else { return String::new() };
    match label.kind {
        // %a whole: cutting it repeats labels (Portuguese "se te qu qu se").
        XLabelKind::Weekday => date.format("%a").map(|s| s.to_string()).unwrap_or_default(),
        XLabelKind::MonthShortDay => crate::format::short_date(&date, false),
        XLabelKind::MonthLetter => date
            .format("%b")
            .map(|s| meditate_core::date_math::month_initial(&s))
            .unwrap_or_default(),
    }
}

/// A past heatmap day for screen readers: its minutes, 0 included, since
/// a day under 30 s rounds to 0 but had practice.
fn heatmap_cell_name(c: &meditate_core::contrib::ContribCell, date: &str) -> String {
    let template = if c.is_goal_exceeded() {
        gettext("{date}: goal exceeded, {mins} minutes")
    } else {
        gettext("{date}: {mins} minutes")
    };
    template.replace("{date}", date).replace("{mins}", &c.mins.to_string())
}

// HmKey-rendering shims live in `crate::format`; this view imports them.
use crate::format::{format_hm_compact, format_hm_mins, format_hm_secs};
use meditate_core::goal::GoalStatus;

#[cfg(test)]
mod tests {
    /// A label named with "&" shows in the label totals (#555).
    #[test]
    fn label_totals_show_names_as_written() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            let view: super::super::StatsView = gtk::glib::Object::new();
            view.imp().reload_label_totals(vec![("Work & Study".into(), 3600, 2)]);
            assert!(crate::gtk_test::shown_text(&*view.imp().label_totals_list).contains("Work & Study"));
        });
    }

    #[test]
    fn a_heatmap_day_reads_its_minutes_even_at_zero() {
        let cell = |mins, level| meditate_core::contrib::ContribCell {
            date: chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(),
            is_future: false,
            is_today: false,
            mins,
            level,
        };
        assert_eq!(super::heatmap_cell_name(&cell(0, 0), "Nov 28"), "Nov 28: 0 minutes");
        assert_eq!(super::heatmap_cell_name(&cell(12, 1), "Nov 28"), "Nov 28: 12 minutes");
        assert_eq!(super::heatmap_cell_name(&cell(30, 4), "Nov 28"), "Nov 28: goal exceeded, 30 minutes");
    }

    /// #308: a failed read says so and overwrites nothing; the next
    /// visit reads again. A source check: the view only runs in a window.
    #[test]
    fn a_failed_stats_read_says_so_and_keeps_the_page() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/stats/imp.rs")).unwrap();
        let code = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        let read = &code[code.find("    fn read<T>(").unwrap()..];
        let read = &read[..read.find("\n    }\n").unwrap()];
        assert!(read.contains("show_in_view(gettext(\"Stats can't be read\"))"), "{read}");
        assert!(read.contains("mark_stale(meditate_core::db::Refresh::STATS)"), "the next visit retries");
        let all = &code[code.find("    pub fn reload_all(").unwrap()..code.find("    fn reread_chart(").unwrap()];
        assert_eq!(all.matches("self.read(").count(), 1, "one read, then every part");
        assert!(all.find("else { return }").unwrap() < all.find("self.reload_goal_ring(").unwrap(), "nothing drawn after a failure");
        assert!(!code.contains("with_db(|db| meditate_core::db::"), "no reader of its own outside the page");
        let shown = read.find("if self.obj().is_mapped()").expect("only while Stats is on screen");
        assert!(shown < read.find("show_in_view(").unwrap());
        let kind = &code[code.find("self.chart_kind_toggle.connect_active_name_notify(").unwrap()..code.find("    fn install_ring_draw(").unwrap()];
        assert!(kind.contains("this.imp().shown.borrow()") && !kind.contains("read(") && !kind.contains("reload_all"), "Bars/Line redraws, no read");
        let chart = &code[code.find("    fn reread_chart(").unwrap()..code.find("    fn show_chart(").unwrap()];
        let failed = &chart[chart.find("None =>").unwrap()..];
        assert!(failed.contains("set_active_name(") && !failed.contains("reload_chart("), "the toggle goes back, the bars stay");
        // The toggle names are the periods' own, so going back selects one.
        let blp = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/ui/stats_view.blp")).unwrap();
        let group = &blp[blp.find("Adw.ToggleGroup period_toggle_group").unwrap()..blp.find("Gtk.Box chart_card").unwrap()];
        let names: Vec<&str> = group.match_indices("name: \"").map(|(at, _)| group[at + 7..].split('"').next().unwrap()).collect();
        assert_eq!(names.len(), 4);
        for name in names {
            assert_eq!(meditate_core::date_math::ChartPeriod::from_db_str(name).as_db_str(), name);
        }
    }

    #[test]
    fn a_weekday_label_is_the_whole_short_name() {
        let monday = glib::DateTime::from_local(2026, 10, 19, 0, 0, 0.0).unwrap();
        let week = [(chrono::NaiveDate::from_ymd_opt(2026, 10, 19).unwrap(), 0)];
        let label = meditate_core::date_math::chart_x_labels(&week, meditate_core::date_math::ChartPeriod::Week)[0];
        assert_eq!(super::x_label_text(label), monday.format("%a").unwrap().to_string());
    }
}
