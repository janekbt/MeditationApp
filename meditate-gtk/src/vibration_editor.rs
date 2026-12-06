//! Vibration-pattern editor — `Adw.NavigationPage` pushed when the
//! user picks "Create custom pattern…" or "Edit" in the chooser. Drives
//! the chart canvas (Cairo polyline / filled-bar rendering with
//! Gtk.GestureDrag handles), Duration / Points spin rows, Line / Bar
//! toggle, and Save → DB insert/update path.
//!
//! Drag is the only intensity input — handles snap to 10% steps
//! and the Points spin row resamples the curve linearly when the
//! point count changes. Save returns the saved pattern's UUID via
//! the caller's `on_saved` callback so the chooser can re-select.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::application::MeditateApplication;
use crate::db::{ChartKind, VibrationPattern};
use crate::i18n::gettext;

// ── Tunables ──────────────────────────────────────────────────────────────
// The editor's rules (limits, pick, snap, resample) live in core, shared
// with the Android editor.
use meditate_core::vibration::{
    duration_ms, editor_start, editor_start_new, nearest_point, point_x_fraction,
    points_limits, resample_envelope, select_xlabel_indices, snap_intensity, EditorStart, Shape, XLabelLayout,
    EDITOR_DURATION_MAX_MS, EDITOR_DURATION_MIN_MS, EDITOR_HIT_RADIUS_PX,
};

const HANDLE_R: f64               = 6.0;
const HANDLE_R_SELECTED: f64      = 8.0;

const CHART_HEIGHT: i32           = 220;
const Y_LABEL_W: f64              = 38.0;
const X_LABEL_H: f64              = 18.0;
const PAD: f64                    = 10.0;

/// Single preview-playback slot id for the editor. The PreviewToggle
/// state machine keys on this so a stop/start/stop sequence stays
/// associated with the same play.
const EDITOR_SLOT: &str           = "editor";

/// Minimum horizontal gap between adjacent X-axis labels (px). The
/// label-thinning helper drops interior labels that would otherwise
/// overlap a neighbouring anchor.
const X_LABEL_MIN_GAP: f64        = 6.0;

// ── State ────────────────────────────────────────────────────────────────

struct Editor {
    /// `None` = create-new (Save inserts), `Some(uuid)` = edit-existing
    /// (Save updates that uuid in place).
    edit_uuid: Option<String>,
    /// The length as stored, on the 0.1 s step.
    duration_ms: Cell<u32>,
    intensities: RefCell<Vec<f32>>,
    selected: Cell<Option<usize>>,
    chart_kind: Cell<ChartKind>,
    /// The x-axis texts, one per point: redone when Duration or
    /// Points change, not on every drag motion.
    x_labels: RefCell<Vec<String>>,
}

impl Editor {
    /// The editor, the name its field starts with, and core's start
    /// (its fields' limits; the points moved into the editor).
    fn new(initial: Option<VibrationPattern>) -> (Rc<Self>, String, EditorStart) {
        // A stored pattern opens as core's `editor_start` gives it.
        let open = |p: &VibrationPattern| editor_start(p.duration_ms, &p.intensities);
        let (edit_uuid, name, mut start, chart_kind) = match initial {
            // A bundled pattern is changed through a copy: a new
            // pattern with its shape.
            Some(p) if p.is_bundled => (None, gettext("{name} copy").replace("{name}", &p.name), open(&p), p.chart_kind),
            Some(p) => (Some(p.uuid.0.clone()), p.name.clone(), open(&p), p.chart_kind),
            None => (None, String::new(), editor_start_new(), ChartKind::Bar),
        };
        let editor = Rc::new(Self {
            edit_uuid,
            duration_ms: Cell::new(start.duration_ms),
            intensities: RefCell::new(std::mem::take(&mut start.intensities)),
            selected: Cell::new(None),
            chart_kind: Cell::new(chart_kind),
            x_labels: RefCell::default(),
        });
        editor.relabel();
        (editor, name, start)
    }

    fn resample_to(&self, new_n: usize) {
        let next = resample_envelope(&self.intensities.borrow(), new_n);
        *self.intensities.borrow_mut() = next;
        self.relabel();
    }

    /// The seconds at each point, for the x axis.
    fn relabel(&self) {
        let n = self.intensities.borrow().len();
        let d = f64::from(self.duration_ms.get()) / 1000.0;
        *self.x_labels.borrow_mut() = (0..n).map(|i| format_seconds(d * point_x_fraction(i, n))).collect();
    }

    /// Run `f` with the pattern as it stands (its length as stored).
    fn with_shape<R>(&self, f: impl FnOnce(Shape) -> R) -> R {
        // A copy: no borrow is held through Save's database write.
        let points = self.intensities.borrow().clone();
        f(Shape { duration_ms: self.duration_ms.get(), intensities: &points, chart_kind: self.chart_kind.get() })
    }
}

// ── Public entry point ───────────────────────────────────────────────────

/// Push the editor onto `nav_view`. `initial` populates the form for
/// edit-existing flow (and routes Save through `update_vibration_pattern`);
/// `None` is create-new (routes through `insert_vibration_pattern`).
/// `on_saved` fires with the resulting uuid and whether anything
/// changed (an unchanged edit writes nothing), so the caller (the
/// chooser) can rebuild, re-select and offer Undo.
pub fn push_pattern_editor(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    initial: Option<VibrationPattern>,
    on_saved: impl Fn(String, bool) + 'static,
) {
    let (editor, name, start) = Editor::new(initial);

    // ── Header ────────────────────────────────────────────────────────
    let header = adw::HeaderBar::builder()
        .show_back_button(false)
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();

    let cancel_btn = gtk::Button::with_label(&gettext("Cancel"));
    let save_btn = gtk::Button::with_label(&gettext("Save"));
    save_btn.add_css_class("suggested-action");
    save_btn.set_sensitive(false);

    header.pack_start(&cancel_btn);
    header.pack_end(&save_btn);

    // ── Body: vertical Box of Adw.Clamps ─────────────────────────────
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .margin_top(18)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();

    // Name field — pre-populated for edit, empty for create.
    let name_group = adw::PreferencesGroup::new();
    let name_row = adw::EntryRow::builder()
        .title(gettext("Name"))
        .text(&name)
        .build();
    name_group.add(&name_row);
    // Why Save is off: the name is another pattern's.
    let name_hint = gtk::Label::builder()
        .css_classes(["error", "caption"])
        .halign(gtk::Align::Start)
        .wrap(true)
        .margin_top(6)
        .visible(false)
        .build();
    let name_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    name_box.append(&name_group);
    name_box.append(&name_hint);
    body.append(&clamp(360, &name_box));

    // Shape group: Duration + Points.
    let shape_group = adw::PreferencesGroup::builder()
        .title(gettext("Shape"))
        .build();

    let duration_row = adw::SpinRow::builder()
        .title(gettext("Duration"))
        .subtitle(gettext("Seconds"))
        .digits(1)
        // A typed length lands on the 0.1 s step it shows and Save keeps.
        .snap_to_ticks(true)
        .build();
    duration_row.set_adjustment(Some(&gtk::Adjustment::new(
        f64::from(start.duration_ms) / 1000.0,
        f64::from(start.min_ms) / 1000.0,
        f64::from(start.max_ms) / 1000.0,
        0.1,
        0.5,
        0.0,
    )));

    let points_row = adw::SpinRow::builder()
        .title(gettext("Points"))
        .build();
    points_row.set_adjustment(Some(&gtk::Adjustment::new(
        editor.intensities.borrow().len() as f64,
        f64::from(start.points_min),
        f64::from(start.points_max),
        1.0,
        1.0,
        0.0,
    )));
    // Subtitle communicates the dynamic cap. Adjustment refuses
    // values past it, but the user needs to see *why*.
    // The length's cap (an opened pattern may hold more points, #497).
    points_row.set_subtitle(&points_subtitle(points_limits(start.duration_ms).1));

    shape_group.add(&duration_row);
    shape_group.add(&points_row);
    body.append(&clamp(360, &shape_group));

    // Chart card with a Line/Bar toggle pill at the top-right.
    let chart_card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["card"])
        .build();

    // Header strip: "Pattern" heading on the left, Preview button +
    // Bar/Line toggle on the right. Single row keeps the chart card
    // compact — the previous descriptive subtitle was redundant once
    // users understood the toggle.
    let header_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .margin_top(10)
        .margin_start(12)
        .margin_end(8)
        .margin_bottom(4)
        .build();

    let header_title = gtk::Label::builder()
        .label(gettext("Pattern"))
        .css_classes(["heading"])
        .halign(gtk::Align::Start)
        .hexpand(true)
        .xalign(0.0)
        .build();
    header_row.append(&header_title);

    let preview_btn = gtk::Button::builder()
        .css_classes(["circular"])
        .valign(gtk::Align::Center)
        .build();
    header_row.append(&preview_btn);

    let chart_kind_toggle = adw::ToggleGroup::builder()
        .css_classes(["round"])
        .valign(gtk::Align::Center)
        .build();
    chart_kind_toggle.add(
        adw::Toggle::builder()
            .name("bar")
            .label(gettext("Bar"))
            .build(),
    );
    chart_kind_toggle.add(
        adw::Toggle::builder()
            .name("line")
            .label(gettext("Line"))
            .build(),
    );
    chart_kind_toggle.set_active_name(Some(match editor.chart_kind.get() {
        ChartKind::Line => "line",
        ChartKind::Bar  => "bar",
    }));
    header_row.append(&chart_kind_toggle);

    chart_card.append(&header_row);

    let drawing_area = gtk::DrawingArea::builder()
        .content_height(CHART_HEIGHT)
        .hexpand(true)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(8)
        .build();
    chart_card.append(&drawing_area);
    body.append(&clamp(420, &chart_card));

    // No-haptic banner — only shown when the device can't actually
    // play the pattern (laptop authoring path).
    if !app.has_haptic() {
        let banner = gtk::Label::builder()
            .label(gettext(
                "This device doesn't support vibration. Patterns sync to phones.",
            ))
            .css_classes(["dim-label", "caption"])
            .wrap(true)
            .justify(gtk::Justification::Center)
            .halign(gtk::Align::Center)
            .build();
        body.append(&clamp(360, &banner));
    }

    // ── Page chrome ───────────────────────────────────────────────────
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&body)
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    // Its own overlay: a failed save must show on this page.
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&scrolled));
    toolbar.set_content(Some(&toast_overlay));

    let page = adw::NavigationPage::builder()
        .tag("vibration-pattern-editor")
        .title(if editor.edit_uuid.is_some() {
            gettext("Edit pattern")
        } else {
            gettext("New pattern")
        })
        .child(&toolbar)
        .build();

    // ── Drawing ───────────────────────────────────────────────────────
    let editor_for_draw = editor.clone();
    drawing_area.set_draw_func(move |area, cr, w, h| {
        draw_chart(area, cr, f64::from(w), f64::from(h), &editor_for_draw);
    });

    // ── Drag interaction (handle pick + drag-y to adjust intensity) ───
    let drag = gtk::GestureDrag::new();
    drawing_area.add_controller(drag.clone());

    let drag_start_intensity = Rc::new(Cell::new(0.0_f32));

    // The page's widgets are held weakly from their own handlers, so a
    // closed editor is freed; a handler only fires while they live.
    let area = drawing_area.downgrade();

    let editor_for_begin = editor.clone();
    let area_for_begin = area.clone();
    let dsi_begin = drag_start_intensity.clone();
    drag.connect_drag_begin(move |drag, x, y| {
        let Some(area_for_begin) = area_for_begin.upgrade() else { return };
        let (cx, cy, cw, ch) = chart_rect(
            f64::from(area_for_begin.width()),
            f64::from(area_for_begin.height()),
        );
        let intensities = editor_for_begin.intensities.borrow();
        if let Some(i) = nearest_point(&intensities, x - cx, y - cy, cw, ch, EDITOR_HIT_RADIUS_PX) {
            editor_for_begin.selected.set(Some(i));
            dsi_begin.set(intensities[i]);
            area_for_begin.queue_draw();
            // Claim the touch sequence so the surrounding ScrolledWindow
            // doesn't steal the vertical drag once it crosses ITS scroll
            // threshold. Without this, dragging a handle up by ~1 step
            // hands the pointer to the scrolled view and the editor
            // never sees subsequent motion events.
            drag.set_state(gtk::EventSequenceState::Claimed);
        }
    });

    let editor_for_update = editor.clone();
    let area_for_update = area.clone();
    let dsi_update = drag_start_intensity.clone();
    drag.connect_drag_update(move |_drag, _ox, oy| {
        let (Some(i), Some(area_for_update)) = (editor_for_update.selected.get(), area_for_update.upgrade()) else {
            return;
        };
        let (_cx, _cy, _cw, ch) = chart_rect(
            f64::from(area_for_update.width()),
            f64::from(area_for_update.height()),
        );
        // Negative oy = drag up = higher intensity, in chart heights.
        let clamped = snap_intensity(dsi_update.get() + (-oy / ch) as f32);
        let mut intensities = editor_for_update.intensities.borrow_mut();
        if let Some(slot) = intensities.get_mut(i) {
            if (*slot - clamped).abs() > 1e-6 {
                *slot = clamped;
                area_for_update.queue_draw();
            }
        }
    });

    // ── Spin row wiring ───────────────────────────────────────────────
    let editor_for_dur = editor.clone();
    let area_for_dur = area.clone();
    let points_row_for_dur = points_row.clone();
    duration_row.connect_notify_local(Some("value"), move |row, _| {
        let Some(area_for_dur) = area_for_dur.upgrade() else { return };
        // A change: the editor's own limits again (an opened pattern's
        // field reached its stored length); a clamp comes round again.
        let (lo, hi) = (f64::from(EDITOR_DURATION_MIN_MS) / 1000.0, f64::from(EDITOR_DURATION_MAX_MS) / 1000.0);
        let adj = row.adjustment();
        adj.set_lower(lo);
        adj.set_upper(hi);
        if !(lo..=hi).contains(&row.value()) {
            row.set_value(row.value().clamp(lo, hi));
            return;
        }
        // The length as stored: the tenth the field shows, without a
        // +/- step's float residue (1.4 - 0.1 = 1.2999…).
        let d = duration_ms(row.value());
        editor_for_dur.duration_ms.set(d);

        // A change: Points back within the editor's limits for the
        // new length; a clamp resamples through the Points handler.
        let (min, new_max) = points_limits(d);
        let adj = points_row_for_dur.adjustment();
        adj.set_lower(f64::from(min));
        adj.set_upper(f64::from(new_max));
        let clamped = adj.value().clamp(f64::from(min), f64::from(new_max));
        if adj.value() != clamped {
            adj.set_value(clamped);
        }
        points_row_for_dur.set_subtitle(&points_subtitle(new_max));
        editor_for_dur.relabel();
        area_for_dur.queue_draw();
    });

    let editor_for_pts = editor.clone();
    let area_for_pts = area.clone();
    points_row.connect_notify_local(Some("value"), move |row, _| {
        let Some(area_for_pts) = area_for_pts.upgrade() else { return };
        // A change: the editor's own limits for the length (an opened
        // pattern's field reached its stored points, #497).
        let (min, cap) = points_limits(editor_for_pts.duration_ms.get());
        let adj = row.adjustment();
        adj.set_lower(f64::from(min));
        adj.set_upper(f64::from(cap));
        let new_n = row.value().round().clamp(f64::from(min), f64::from(cap));
        if row.value() != new_n {
            row.set_value(new_n); // comes round again
            return;
        }
        let new_n = new_n as usize;
        editor_for_pts.resample_to(new_n);
        // Selected index may now be out of range — clear it.
        if let Some(idx) = editor_for_pts.selected.get() {
            if idx >= new_n {
                editor_for_pts.selected.set(None);
            }
        }
        area_for_pts.queue_draw();
    });

    // Line / Bar toggle.
    let editor_for_kind = editor.clone();
    let area_for_kind = area.clone();
    chart_kind_toggle.connect_active_name_notify(move |tg| {
        let Some(area_for_kind) = area_for_kind.upgrade() else { return };
        let kind = match tg.active_name().as_deref() {
            Some("bar") => ChartKind::Bar,
            _ => ChartKind::Line,
        };
        editor_for_kind.chart_kind.set(kind);
        area_for_kind.queue_draw();
    });

    // Live name validation: Save gates on core's name rule (no other
    // row holds the name, case-insensitive), the hint says why.
    let revalidate = {
        let app = app.clone();
        let except = editor.edit_uuid.clone().unwrap_or_default();
        let save_btn = save_btn.clone();
        let name_hint = name_hint.clone();
        move |name: &str| {
            let except = except.clone();
            let taken = crate::name_dialog::taken_in(&app, move |db, name| {
                meditate_core::db::is_vibration_pattern_name_taken_from_db(db, name, &except)
            });
            gate_name(&save_btn, &name_hint, name, taken);
        }
    };
    revalidate(&name);
    name_row.connect_changed(move |row| revalidate(&row.text()));

    // ── Cancel / Save / Preview wiring ────────────────────────────────
    let nav_for_cancel = nav_view.clone();
    cancel_btn.connect_clicked(move |_| {
        nav_for_cancel.pop();
    });

    let nav_for_save = nav_view.clone();
    let app_for_save = app.clone();
    let editor_for_save = editor.clone();
    let on_saved = Rc::new(on_saved);
    let on_saved_for_save = on_saved.clone();
    let name_hint_for_save = name_hint.clone();
    let name_row = name_row.downgrade();
    save_btn.connect_clicked(move |save_btn| {
        let Some(name_row) = name_row.upgrade() else { return };
        let name = name_row.text().trim().to_string();
        if name.is_empty() {
            return;
        }
        let e = &editor_for_save;
        let result = e.with_shape(|shape| app_for_save.with_db(|db| db.save_vibration_pattern(e.edit_uuid.as_deref(), &name, shape)));
        match result {
            Some(Ok((uuid, changed))) => {
                on_saved_for_save(uuid, changed);
                nav_for_save.pop();
            }
            // Taken meanwhile (a sync): said under the field.
            Some(Err(e)) if e.is_name_taken() => {
                meditate_core::log("pattern.save", &format!("failed: {e:?}"));
                gate_name(save_btn, &name_hint_for_save, &name, |_| true);
            }
            failed => {
                crate::db::write_ok(save_btn, "pattern.save", failed, crate::db::Failed::Save);
            }
        }
    });

    // Preview slot: replacing the previous handle disarms its Drop
    // cancel, so feedbackd's per-app supersede on the new Vibrate is
    // what stops the old preview. A bare drop here would race the
    // new pattern's call_future and silently kill it.
    let preview_slot: Rc<RefCell<Option<crate::vibration::PatternPlayback>>> =
        Rc::new(RefCell::new(None));
    // Play/Stop, its revert after the pattern's length, and the stop
    // when the page goes (Cancel, Save, Back), as in the lists.
    let slot_for_stop = preview_slot.clone();
    let preview = crate::preview_button::Preview::new(move || *slot_for_stop.borrow_mut() = None);
    crate::preview_button::stop_when_hidden(&page, &preview);
    let editor_for_preview = editor.clone();
    let app_for_preview = app.clone();
    crate::preview_button::preview_button_for(&preview_btn, EDITOR_SLOT, gettext("Preview"), &preview, move || {
        let (handle, duration_ms) = editor_for_preview.with_shape(|shape| {
            (crate::vibration::PatternPlayback::play(&app_for_preview, shape), shape.duration_ms)
        });
        crate::vibration::replace_playback(&mut preview_slot.borrow_mut(), Some(handle));
        crate::preview_button::RevertWhen::After(std::time::Duration::from_millis(u64::from(duration_ms)))
    });

    nav_view.push(&page);
}

// ── Drawing helpers ──────────────────────────────────────────────────────

fn chart_rect(w: f64, h: f64) -> (f64, f64, f64, f64) {
    let cx = Y_LABEL_W;
    let cy = PAD;
    let cw = (w - Y_LABEL_W - PAD).max(1.0);
    let ch = (h - PAD - X_LABEL_H).max(1.0);
    (cx, cy, cw, ch)
}

fn draw_chart(
    _area: &gtk::DrawingArea,
    cr: &gtk::cairo::Context,
    w: f64,
    h: f64,
    editor: &Rc<Editor>,
) {
    let (cx, cy, cw, ch) = chart_rect(w, h);

    let accent = adw::StyleManager::default().accent_color_rgba();
    let (ar, ag, ab) = (
        f64::from(accent.red()),
        f64::from(accent.green()),
        f64::from(accent.blue()),
    );

    let intensities = editor.intensities.borrow();
    let n = intensities.len();
    if n == 0 {
        return;
    }

    // ── Y axis labels + gridlines (0% / 50% / 100%) ──────────────────
    cr.set_font_size(10.0);
    let levels = [(1.0, "100%"), (0.5, "50%"), (0.0, "0%")];
    for (frac, label) in levels {
        let y = cy + (1.0 - frac) * ch;
        cr.set_source_rgba(0.55, 0.55, 0.55, 1.0);
        let extents = cr.text_extents(label).ok();
        let lw = extents.map_or(0.0, |e| e.width());
        cr.move_to(Y_LABEL_W - lw - 4.0, y + 3.5);
        let _ = cr.show_text(label);

        cr.set_source_rgba(0.55, 0.55, 0.55, 0.15);
        cr.set_line_width(0.5);
        cr.move_to(cx, y);
        cr.line_to(cx + cw, y);
        let _ = cr.stroke();
    }

    // ── Geometry ──────────────────────────────────────────────────────
    let xs: Vec<f64> = (0..n).map(|i| cx + point_x_fraction(i, n) * cw).collect();
    let ys: Vec<f64> = intensities.iter().map(|&v| cy + (1.0 - f64::from(v)) * ch).collect();

    // ── Curve ─────────────────────────────────────────────────────────
    match editor.chart_kind.get() {
        ChartKind::Line => {
            cr.set_source_rgba(ar, ag, ab, 0.22);
            cr.move_to(xs[0], cy + ch);
            for i in 0..n {
                cr.line_to(xs[i], ys[i]);
            }
            cr.line_to(xs[n - 1], cy + ch);
            cr.close_path();
            let _ = cr.fill();

            cr.set_source_rgba(ar, ag, ab, 1.0);
            cr.set_line_width(2.0);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            cr.move_to(xs[0], ys[0]);
            for i in 1..n {
                cr.line_to(xs[i], ys[i]);
            }
            let _ = cr.stroke();
        }
        ChartKind::Bar => {
            // Filled bars centered on each control point. Adjacent bars
            // touch (each is half-step on either side; first/last bar
            // clamps to the chart edge).
            let step = if n > 1 { cw / (n - 1) as f64 } else { cw };
            cr.set_source_rgba(ar, ag, ab, 0.55);
            for i in 0..n {
                let center = xs[i];
                let left = if i == 0 { cx } else { center - step / 2.0 };
                let right = if i == n - 1 { cx + cw } else { center + step / 2.0 };
                let height = f64::from(intensities[i]) * ch;
                let top = cy + ch - height;
                cr.rectangle(left, top, (right - left).max(0.0), height);
            }
            let _ = cr.fill();
        }
    }

    // ── Handles ───────────────────────────────────────────────────────
    let selected = editor.selected.get();
    for i in 0..n {
        let r = if Some(i) == selected {
            HANDLE_R_SELECTED
        } else {
            HANDLE_R
        };
        if Some(i) == selected {
            cr.set_source_rgba(ar, ag, ab, 0.30);
            cr.arc(xs[i], ys[i], r + 4.0, 0.0, 2.0 * std::f64::consts::PI);
            let _ = cr.fill();
        }
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        cr.arc(xs[i], ys[i], r + 1.5, 0.0, 2.0 * std::f64::consts::PI);
        let _ = cr.fill();
        cr.set_source_rgba(ar, ag, ab, 1.0);
        cr.arc(xs[i], ys[i], r, 0.0, 2.0 * std::f64::consts::PI);
        let _ = cr.fill();
    }

    // ── X axis labels — actual seconds at each control point ─────────
    // Thin out interior labels so they don't overlap. First and last
    // are always drawn so the user sees the time range at a glance;
    // interior labels are picked greedily left-to-right with a
    // minimum gap. A label that would collide with the forced last
    // is skipped so the right anchor stays unobstructed.
    cr.set_source_rgba(0.55, 0.55, 0.55, 1.0);
    cr.set_font_size(10.0);
    let label_y = cy + ch + X_LABEL_H - 4.0;
    let texts = editor.x_labels.borrow();
    let layouts: Vec<XLabelLayout> = texts.iter().zip(&xs).map(|(text, &x)| {
        let lw = cr.text_extents(text).map_or(0.0, |e| e.width());
        XLabelLayout { lx: (x - lw / 2.0).clamp(cx, cx + cw - lw), lw }
    }).collect();
    for i in select_xlabel_indices(&layouts, X_LABEL_MIN_GAP) {
        cr.move_to(layouts[i].lx, label_y);
        let _ = cr.show_text(&texts[i]);
    }
}

/// A clamp of `max` px around `child`, tightening 60 px below it.
fn clamp(max: i32, child: &impl IsA<gtk::Widget>) -> adw::Clamp {
    adw::Clamp::builder().maximum_size(max).tightening_threshold(max - 60).child(child).build()
}

fn format_seconds(secs: f64) -> String {
    crate::format::secs_text(&format!("{secs:.1}"))
}

fn points_subtitle(max: u32) -> String {
    gettext("Min 100 ms between points (up to {max} for this duration)").replace("{max}", &max.to_string())
}

/// Save's gate on the Name field: core's name rule, with the line
/// under the field saying why Save is off.
fn gate_name(save_btn: &gtk::Button, hint: &gtk::Label, name: &str, is_taken: impl FnOnce(&str) -> bool) {
    let field = meditate_core::naming::NameField::new(name, is_taken);
    save_btn.set_sensitive(field.can_save());
    let text = crate::name_dialog::note_text(field.note);
    hint.set_visible(text.is_some());
    hint.set_label(&text.unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use meditate_core::vibration::max_points_for_duration_s;

    /// A bundled pattern opens as a new pattern with its shape.
    #[test]
    fn a_bundled_pattern_opens_as_a_copy() {
        let pulse = VibrationPattern {
            id: 1,
            uuid: "pulse".into(),
            name: "Pulse".into(),
            duration_ms: 1500,
            intensities: vec![0.2, 0.9, 0.2],
            chart_kind: ChartKind::Line,
            is_bundled: true,
            created_iso: String::new(),
            updated_iso: String::new(),
        };
        let (copy, name, _) = Editor::new(Some(pulse.clone()));
        assert_eq!(copy.edit_uuid, None, "Save inserts");
        assert_eq!(name, "Pulse copy");
        assert_eq!(*copy.intensities.borrow(), [0.2, 0.9, 0.2]);
        assert_eq!(copy.duration_ms.get(), 1500);
        assert_eq!(copy.chart_kind.get(), ChartKind::Line);
        let (own, _, _) = Editor::new(Some(VibrationPattern { is_bundled: false, ..pulse }));
        assert_eq!(own.edit_uuid.as_deref(), Some("pulse"), "your own is edited in place");
    }

    /// Duration shows the length Save stores: an opened pattern as
    /// core's `editor_start` gives it (the field reaching a stored
    /// length outside its limits), a typed one on the field's 0.1 s
    /// step, so the field, the axis and the Points cap agree (#369).
    #[test]
    fn the_duration_field_shows_the_stored_length() {
        let pattern = |ms, points: usize| VibrationPattern {
            id: 1, uuid: "p".into(), name: "P".into(), duration_ms: ms, intensities: vec![0.5; points],
            chart_kind: ChartKind::Bar, is_bundled: false, created_iso: String::new(), updated_iso: String::new(),
        };
        assert_eq!(Editor::new(Some(pattern(1550, 3))).0.duration_ms.get(), 1600);
        crate::gtk_test::run(move || {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            push_pattern_editor(&nav, &app, Some(pattern(400, 3)), |_, _| {});
            let page = nav.visible_page().unwrap();
            let duration = crate::gtk_test::row_in(&page, "Duration").downcast::<adw::SpinRow>().unwrap();
            assert!((duration.value() - 0.4).abs() < 1e-9, "Pulse's 0.4 s shows: {}", duration.value());
            // A change brings the editor's own limits back.
            let d_adj = duration.adjustment();
            d_adj.set_value(d_adj.value() + d_adj.step_increment());
            assert_eq!(d_adj.lower(), 0.5, "back to the shortest after a change");
            d_adj.set_value(0.4);
            assert!((duration.value() - 0.5).abs() < 1e-9);
            // Typed and confirmed, as with Enter.
            duration.set_text("1.45");
            duration.update();
            let shown = duration.value();
            assert!(((shown * 10.0).round() - shown * 10.0).abs() < 1e-9, "on the step: {shown}");
            assert_eq!(format!("{shown:.1}"), duration.text().replace(',', "."), "the field says what it holds");
            let points = crate::gtk_test::row_in(&page, "Points").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(points.adjustment().upper(), f64::from(max_points_for_duration_s(shown)), "the editor took it too");
        });
        // A tap on - from 1.4 s lands on 1.2999…, shown as 1.3: the cap
        // is 1.3 s's, as on the phone.
        crate::gtk_test::run(move || {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let uuid = app.with_db(|db| db.insert_vibration_pattern("Mine", 1400, &[0.5; 14], ChartKind::Bar, false)).unwrap().unwrap();
            push_pattern_editor(&nav, &app, app.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &uuid)).unwrap().unwrap(), |_, _| {});
            let page = nav.visible_page().unwrap();
            let duration = crate::gtk_test::row_in(&page, "Duration").downcast::<adw::SpinRow>().unwrap();
            let adj = duration.adjustment();
            adj.set_value(adj.value() - adj.step_increment());
            let points = crate::gtk_test::row_in(&page, "Points").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(points.adjustment().upper(), 13.0);
            assert_eq!(points.value(), 13.0);
            // Save keeps what the fields show.
            crate::gtk_test::widgets_in(&page).into_iter()
                .find_map(|w| w.downcast::<gtk::Button>().ok().filter(|b| b.label().as_deref() == Some("Save")))
                .expect("Save").emit_clicked();
            let stored = app.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &uuid)).unwrap().unwrap().unwrap();
            assert_eq!((stored.duration_ms, stored.intensities.len()), (1300, 13));
        });
    }

    /// A stored pattern opens with its points, the field showing them
    /// (#497); the length's cap applies once the user changes Points.
    #[test]
    fn opening_a_pattern_keeps_its_points() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let uuid = app.with_db(|db| db.insert_vibration_pattern("Dots", 1000, &[0.5; 24], ChartKind::Bar, false)).unwrap().unwrap();
            let stored = |app: &MeditateApplication| app.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &uuid)).unwrap().unwrap().unwrap();
            let save = |page: &adw::NavigationPage| crate::gtk_test::widgets_in(page).into_iter()
                .find_map(|w| w.downcast::<gtk::Button>().ok().filter(|b| b.label().as_deref() == Some("Save")))
                .expect("Save").emit_clicked();
            push_pattern_editor(&nav, &app, Some(stored(&app)), |_, _| {});
            let page = nav.visible_page().unwrap();
            let points = crate::gtk_test::row_in(&page, "Points").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(points.value(), 24.0, "the stored points show");
            save(&page);
            assert_eq!(stored(&app).intensities.len(), 24, "Save untouched keeps them");
            push_pattern_editor(&nav, &app, Some(stored(&app)), |_, _| {});
            let page = nav.visible_page().unwrap();
            let points = crate::gtk_test::row_in(&page, "Points").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(points.subtitle().as_deref(), Some(points_subtitle(10).as_str()), "the length's cap, not the stored count");
            let adj = points.adjustment();
            adj.set_value(adj.value() - adj.step_increment());
            assert_eq!((points.value(), adj.upper()), (10.0, 10.0), "a change: the cap for 1.0 s");
            save(&page);
            assert_eq!(stored(&app).intensities.len(), 10);
            // An imported 15 s pattern: one - step on Duration brings the
            // editor's own limits back, 10.0 s, and Save keeps it.
            let long = app.with_db(|db| db.insert_vibration_pattern("Long", 15_000, &[0.5; 5], ChartKind::Bar, false)).unwrap().unwrap();
            let long_pattern = app.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &long)).unwrap().unwrap().unwrap();
            push_pattern_editor(&nav, &app, Some(long_pattern), |_, _| {});
            let page = nav.visible_page().unwrap();
            let duration = crate::gtk_test::row_in(&page, "Duration").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(duration.value(), 15.0, "the stored 15 s shows");
            let adj = duration.adjustment();
            adj.set_value(adj.value() - adj.step_increment());
            assert_eq!((duration.value(), adj.upper()), (10.0, 10.0));
            let points = crate::gtk_test::row_in(&page, "Points").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(points.subtitle().as_deref(), Some(points_subtitle(24).as_str()), "the cap for 10 s");
            save(&page);
            let saved = app.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &long)).unwrap().unwrap().unwrap();
            assert_eq!(saved.duration_ms, 10_000);
        });
    }

    /// Leaving the editor frees it and every widget in it.
    #[test]
    fn a_closed_pattern_editor_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::assert_freed_when_popped(&nav, || push_pattern_editor(&nav, &app, None, |_, _| {}));
        });
    }

    #[test]
    fn the_pattern_editor_says_a_taken_name() {
        crate::gtk_test::run(|| {
            let save = gtk::Button::new();
            let hint = gtk::Label::new(None);
            let taken = |n: &str| n.eq_ignore_ascii_case("Pulse");
            gate_name(&save, &hint, "Pulse copy", taken);
            assert!(save.is_sensitive());
            assert!(!hint.is_visible());
            gate_name(&save, &hint, "PULSE ", taken);
            assert!(!save.is_sensitive());
            assert!(hint.is_visible());
            assert_eq!(hint.label(), "This name is already in use");
            gate_name(&save, &hint, "Wave", taken);
            assert!(save.is_sensitive());
            assert!(!hint.is_visible());
            gate_name(&save, &hint, "  ", taken);
            assert!(!save.is_sensitive(), "empty: Save off");
            assert!(!hint.is_visible(), "and no hint");
        });
    }

    #[test]
    fn max_points_floors_to_100ms_spacing() {
        // 0.5 s → 5 max (5 × 100 ms). 0.4 s would round to 4 but the
        // editor's DURATION_MIN is 0.5, so this is the smallest case.
        assert_eq!(max_points_for_duration_s(0.5), 5);
        // 1.0 s → 10 max. 1.5 s → 15. 2.4 s → 24 (the absolute cap).
        assert_eq!(max_points_for_duration_s(1.0), 10);
        assert_eq!(max_points_for_duration_s(1.5), 15);
        assert_eq!(max_points_for_duration_s(2.4), 24);
        // Above 2.4 s, the absolute POINTS_MAX cap kicks in.
        assert_eq!(max_points_for_duration_s(5.0), 24);
        assert_eq!(max_points_for_duration_s(10.0), 24);
    }

    #[test]
    fn max_points_never_drops_below_min() {
        // Floor of 0.5 × 10 = 5, which is above POINTS_MIN=3 — but
        // the math could underflow on shorter durations. Guard.
        assert!(max_points_for_duration_s(0.5) >= meditate_core::vibration::EDITOR_POINTS_MIN);
        assert!(max_points_for_duration_s(0.0) >= meditate_core::vibration::EDITOR_POINTS_MIN);
    }

    #[test]
    fn resample_passes_through_when_n_unchanged() {
        let v = vec![0.0, 0.5, 1.0, 0.5, 0.0];
        assert_eq!(resample_envelope(&v, 5), v);
    }

    #[test]
    fn resample_keeps_endpoints_anchored() {
        // Linear interpolation must preserve the first and last
        // sample exactly, regardless of the new N.
        let v = vec![0.0, 1.0];
        let up = resample_envelope(&v, 7);
        assert_eq!(up.len(), 7);
        assert!((up[0] - 0.0).abs() < 1e-6);
        assert!((up[6] - 1.0).abs() < 1e-6);
        // Midpoint of a 0..1 ramp should be ~0.5.
        assert!((up[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn resample_shortens_a_curve_by_picking_grid_samples() {
        // Source has 5 samples 0, 0.25, 0.5, 0.75, 1.0; downsample to 3.
        // Grid points land at indices 0, 2, 4 in the original.
        let v = vec![0.0, 0.25, 0.5, 0.75, 1.0];
        let down = resample_envelope(&v, 3);
        assert_eq!(down.len(), 3);
        for (got, want) in down.iter().zip([0.0, 0.5, 1.0].iter()) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
    }

    #[test]
    fn resample_handles_single_sample_input() {
        // Pathological input — fill out to N with the same value.
        let v = vec![0.7];
        let up = resample_envelope(&v, 4);
        assert_eq!(up, vec![0.7, 0.7, 0.7, 0.7]);
    }

    #[test]
    fn resample_handles_empty_input() {
        // Pathological — return a default-filled vec, never panic.
        let v: Vec<f32> = vec![];
        let up = resample_envelope(&v, 3);
        assert_eq!(up, vec![0.5, 0.5, 0.5]);
    }

    #[test]
    fn resample_to_zero_returns_empty() {
        let v = vec![0.0, 1.0];
        assert!(resample_envelope(&v, 0).is_empty());
    }
}
