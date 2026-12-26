//! The Todo tab: a line to write a task in, and the tasks under it. Done
//! ones fold away under "3 done".

use std::path::PathBuf;

use super::{MOST, TaskPriority, TaskStatus, Todo, daily_streak, ordered, overdue, parse};
use crate::calendar::dates::Day;
use crate::calendar::remind::{self, when_text};
use crate::calendar::words::DAY_MIN;
use crate::clipboard::panel::{now_unix_ms, tick_ms};
use crate::config::{Rgba, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::habit::{AlarmSound, ChecklistItem, TimeOfDay, TimeTarget, adjust_time, apply_detail_input, duration_text, extract_time_meta, flip_ampm, fmt_12h, fmt_hhmm, next_end_time, next_time_slot, parse_hhmm, play_alarm_sound};
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const WRITE_H: f32 = 32.0;
const GAP: f32 = 8.0;
const ROW_H: f32 = 28.0;
const ROW_GAP: f32 = 2.0;
const BOX_W: f32 = 30.0;
const REMOVE_W: f32 = 26.0;
const DUE_W: f32 = 150.0;
const WHEEL_STEP: f32 = 30.0;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const AMBER: Rgba = Rgba(0xF5, 0xA6, 0x23, 0xFF);
const BAR_PLANNED: Rgba = Rgba(0x5E, 0xA8, 0xFF, 0xFF);
const BAR_PROGRESS: Rgba = Rgba(0xF5, 0xA6, 0x23, 0xFF);
const BAR_DONE: Rgba = Rgba(0x4C, 0xD9, 0x64, 0xC0);
const UNDO_MS: u64 = 5000;

const GLYPH_ADD: char = '\u{E710}';
const GLYPH_OPEN: char = '\u{E739}';
const GLYPH_PROGRESS: char = '\u{E768}';
const GLYPH_TICKED: char = '\u{E73A}';
const GLYPH_EDIT: char = '\u{E70F}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_FOLDED: char = '\u{E76C}';
const GLYPH_UNFOLDED: char = '\u{E70D}';
const GLYPH_BACK: char = '\u{E72B}';
const GLYPH_BELL: char = '\u{EA8F}';
const CHECK_H: f32 = 22.0;

#[derive(Clone, Debug, PartialEq)]
pub enum TodoAction {
    /// Type a new one.
    Write,
    /// Cycle a task's status: Planned -> InProgress -> Completed -> Planned.
    Cycle(usize),
    /// Toggle a task's status between open and Skipped.
    Skip(usize),
    /// Edit a task's text and due date in the inline field.
    Edit(usize),
    /// Open detail view (duration, alarm, checklist).
    Select(usize),
    EditDetailTitle,
    EditDue,
    EditStartTime,
    EditEndTime,
    EditBreakTime,
    EditAlarm,
    ToggleAlarmPause,
    ClearAlarm,
    CycleAlarmSound,
    TestAlarmSound,
    ToggleDatePicker,
    ShiftPickerMonth(i32),
    PickDueDay(i64),
    ToggleTimePicker(TimeTarget),
    AdjustTime(TimeTarget, i32),
    ClearTime(TimeTarget),
    EditChecklist(usize),
    Back,
    SetStatus(TaskStatus),
    SetPriority(TaskPriority),
    CycleCategory,
    SetTimeOfDay(TimeOfDay),
    SetDueToday,
    SetDueTomorrow,
    ShiftDueDays(i64),
    ClearDue,
    ToggleOverdueAlert,
    CycleStartTime,
    FlipStartAmPm,
    CycleEndTime,
    FlipEndAmPm,
    CycleBreakTime,
    FlipBreakAmPm,
    ToggleReminder,
    FlipAlarmAmPm,
    ToggleSection(u8),
    ToggleChecklist(usize, usize),
    RemoveChecklist(usize, usize),
    AddChecklist,
    Remove(usize),
    UndoDelete,
    /// Fold or unfold the done ones.
    ShowDone,
    ClearDone,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum DetailField {
    #[default]
    Checklist,
    Title,
    Due,
    Start,
    End,
    Break,
    Alarm,
    EditChecklist(usize),
}

#[derive(Default)]
pub struct TodoPanel {
    /// Always in the order shown (`ordered`), so a row's number is its place.
    items: Vec<Todo>,
    /// Where they are kept, once read.
    file: Option<PathBuf>,
    field: Field,
    /// When `Some(i)`, `field` is editing task `i` (Enter saves, Esc cancels).
    editing: Option<usize>,
    /// When `Some(i)`, shows detail view (start/end duration, alarm, checklist).
    selected: Option<usize>,
    detail_field: DetailField,
    date_picker: Option<(i32, u8)>,
    time_picker: Option<TimeTarget>,
    show_done: bool,
    /// Bitmask of collapsed sections (`0=Planned, 1=InProgress, 2=Completed, 3=Skipped`).
    collapsed_sections: u8,
    /// When false, renders standard checked/unchecked mode while preserving `status` in storage.
    statuses: bool,
    scroll: f32,
    /// The list as drawn last, to know what the wheel is over.
    list: RectF,
    over_list: bool,
    hovered_row: Option<usize>,
    row_rects: Vec<(usize, RectF)>,
    deleted: Option<(Todo, u64)>,
    tx: Option<EventSender>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

impl TodoPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn load(&mut self, file: PathBuf) {
        self.items = ordered(&kept::load::<Vec<Todo>>(&file));
        self.file = Some(file);
    }

    fn changed(&mut self) {
        self.items = ordered(&self.items);
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &self.items) {
            log::debug(&format!("keeping the tasks failed: {e}"));
        } else if let Some(tx) = &self.tx {
            tx.send(AppEvent::AlarmsChanged);
        }
    }

    /// False when nothing was typed, or no more fit.
    fn add(&mut self, text: &str, now: i64) -> bool {
        let (clean, start_time, end_time, reminder) = extract_time_meta(text);
        let Some((text, due)) = parse(&clean, now).filter(|_| self.items.len() < MOST) else { return false };
        // The newest wins ties, also when added within the same millisecond.
        let added_ms = (now_unix_ms() as u64).max(self.items.iter().map(|t| t.added_ms + 1).max().unwrap_or(0));
        self.items.push(Todo {
            text,
            due,
            status: TaskStatus::Planned,
            priority: TaskPriority::Medium,
            category: "General".into(),
            start_time,
            end_time,
            break_time: None,
            time_of_day: TimeOfDay::Anytime,
            reminder,
            alarm_paused: false,
            alarm_sound: AlarmSound::Default,
            overdue_alert: true,
            checklist: Vec::new(),
            completed_at: None,
            added_ms,
        });
        self.changed();
        true
    }

    fn cycle(&mut self, i: usize) {
        let Some(t) = self.items.get_mut(i) else { return };
        t.status = if self.statuses {
            t.status.next()
        } else if t.status.is_done() {
            TaskStatus::Planned
        } else {
            TaskStatus::Completed
        };
        t.completed_at = (t.status == TaskStatus::Completed).then(remind::now);
        self.changed();
    }

    fn save_edit(&mut self, i: usize, text: &str, now: i64) -> bool {
        let Some((text, due)) = parse(text, now) else { return false };
        let Some(t) = self.items.get_mut(i) else { return false };
        t.text = text;
        t.due = due;
        self.editing = None;
        self.changed();
        true
    }

    fn remove(&mut self, i: usize) {
        if i < self.items.len() {
            if self.editing == Some(i) {
                self.editing = None;
                self.field.text.clear();
                self.field.release();
            }
            let gone = self.items.remove(i);
            self.deleted = Some((gone, tick_ms()));
            self.changed();
        }
    }

    fn clear_done(&mut self) {
        self.items.retain(|t| !t.status.is_done());
        self.show_done = false;
        self.changed();
    }

    fn open_count(&self) -> usize {
        self.items.iter().filter(|t| !t.status.is_done()).count()
    }

    fn draw_write(&self, p: &mut Painter, r: RectF, now: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, r.h / 2.0, faint(theme.text, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_ADD, RectF { x: r.x + 10.0, w: 14.0, ..r }, 10.0, theme.accent);
        // While typing, preview parsed due date, time window, and alarm; otherwise show Today X/Y + streak.
        let (clean_for_due, typed_start, typed_end, typed_rem) = extract_time_meta(&self.field.text);
        let parsed_due = parse(&clean_for_due, now).and_then(|(_, due)| due);
        let typed_win = duration_text(typed_start.as_deref(), typed_end.as_deref());
        let when = if self.field.active() {
            let mut parts: Vec<String> = Vec::new();
            if let Some(at) = parsed_due {
                parts.push(format!("{} {}", tr("Due"), when_text(at, now)));
            }
            if let Some(w) = typed_win {
                parts.push(w);
            }
            if let Some(rem) = typed_rem.as_deref() {
                parts.push(format!("{} {}", tr("Alarm"), fmt_12h(rem)));
            }
            if parts.is_empty() { None } else { Some(parts.join(" · ")) }
        } else {
            None
        };
        let pill = if self.statuses && !self.field.active() && !self.items.is_empty() {
            let done = self.items.iter().filter(|t| t.status.is_done()).count();
            let streak = daily_streak(&self.items, now);
            let base = trf("Today {}/{}", &[&done, &self.items.len()]);
            Some(if streak > 0 { format!("{base} · \u{E945} {streak}d") } else { base })
        } else {
            None
        };
        let badge = when.or(pill);
        let st = TextStyle { size: 11.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        let when_w = badge.as_ref().map_or(0.0, |w| p.text_width(w, &st).ceil() + 12.0);
        self.field.draw(
            p,
            RectF { x: r.x + 31.0, w: r.w - 43.0 - when_w, ..r },
            if self.editing.is_some() { tr("Edit task text or date, Enter to save") } else { tr("Add a task, e.g. Pay rent friday") },
            12.5,
        );
        if let Some(w) = &badge {
            p.text(w, RectF { x: r.x + r.w - 14.0 - when_w, w: when_w, ..r }, &st);
        }
        hits.push(HitRegion { rect: r, action: Action::Todo(TodoAction::Write), drag: false });
    }

    fn draw_task(&self, p: &mut Painter, row: RectF, seen: RectF, i: usize, now: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let t = &self.items[i];
        let done = t.status.is_done();
        if self.statuses {
            let bar_col = match t.status {
                TaskStatus::Planned => BAR_PLANNED,
                TaskStatus::InProgress => BAR_PROGRESS,
                TaskStatus::Completed => BAR_DONE,
                TaskStatus::Skipped => Rgba(0x9A, 0xA0, 0xA6, 0xC0),
            };
            p.round_rect(RectF { x: row.x, y: row.y + 4.0, w: 3.0, h: row.h - 8.0 }, 1.5, bar_col);
        }
        let tick = RectF { x: row.x + if self.statuses { 4.0 } else { 0.0 }, w: BOX_W, ..row };
        if self.statuses {
            match t.status {
                TaskStatus::Planned => {
                    let c = RectF { x: tick.x + 8.0, y: tick.y + (tick.h - 14.0) / 2.0, w: 14.0, h: 14.0 };
                    p.round_rect_stroke(c, 7.0, 1.5, theme.subtext);
                }
                TaskStatus::InProgress => {
                    let c = RectF { x: tick.x + 8.0, y: tick.y + (tick.h - 14.0) / 2.0, w: 14.0, h: 14.0 };
                    p.round_rect_stroke(c, 7.0, 1.5, AMBER);
                    p.circle(c.x + 7.0, c.y + 7.0, 3.5, AMBER);
                }
                TaskStatus::Completed => {
                    p.icon(GLYPH_TICKED, tick, 14.0, theme.accent);
                }
                TaskStatus::Skipped => {
                    p.icon(GLYPH_REMOVE, tick, 12.0, theme.subtext);
                }
            }
        } else if done {
            p.icon(GLYPH_TICKED, tick, 14.0, theme.accent);
        } else {
            let c = RectF { x: tick.x + 8.0, y: tick.y + (tick.h - 14.0) / 2.0, w: 14.0, h: 14.0 };
            p.round_rect_stroke(c, 7.0, 1.5, theme.subtext);
        }
        let show_actions = self.hovered_row == Some(i) || self.editing == Some(i);
        let remove = RectF { x: row.x + row.w - REMOVE_W, w: REMOVE_W, ..row };
        let edit = RectF { x: remove.x - REMOVE_W, w: REMOVE_W, ..row };
        if show_actions {
            p.icon(GLYPH_REMOVE, remove, 10.0, theme.subtext);
            p.icon(GLYPH_EDIT, edit, 10.5, if self.editing == Some(i) { theme.accent } else { theme.subtext });
        }
        let right_edge = if show_actions { edit.x - 4.0 } else { row.x + row.w - 6.0 };

        // Separate bell + alarm time (drawn with real Segoe Fluent bell icon, never missing-glyph text).
        let alarm_w = if let Some(rem) = &t.reminder {
            let rem_s = fmt_12h(rem);
            let rem_st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
            let rw = p.text_width(&rem_s, &rem_st).ceil() + 4.0;
            let bell_r = RectF { x: right_edge - rw - 14.0, y: row.y, w: 14.0, h: row.h };
            p.icon(GLYPH_BELL, bell_r, 11.0, theme.subtext);
            p.text(&rem_s, RectF { x: right_edge - rw, w: rw, ..row }, &rem_st);
            rw + 18.0
        } else {
            0.0
        };

        let late = overdue(t, now);
        let is_today = t.due.is_some_and(|d| d.div_euclid(DAY_MIN) == now.div_euclid(DAY_MIN));
        let due_str = t.due.filter(|_| !done).map(|at| {
            let d = when_text(at, now);
            if late { format!("{} · {d}", tr("Overdue")) } else { d }
        });
        let due_col = if late { DANGER } else if is_today { AMBER } else { theme.subtext };
        let due_st = TextStyle { size: 11.0, color: due_col, align: Align::Right, ..TextStyle::default() };
        let due_w = due_str.as_ref().map_or(0.0, |d| (p.text_width(d, &due_st).ceil() + 8.0).min(DUE_W));
        if let Some(d) = &due_str {
            p.text(d, RectF { x: right_edge - alarm_w - due_w, w: due_w, ..row }, &due_st);
        }

        let text_x = tick.x + BOX_W + 4.0;
        let text_w = (right_edge - alarm_w - due_w - text_x - 6.0).max(40.0);
        let st = TextStyle { size: 13.0, color: if done { theme.subtext } else { theme.text }, ..TextStyle::default() };
        p.text(&t.text, RectF { x: text_x, w: text_w, ..row }, &st);

        let clip = |r: RectF| RectF { y: seen.y, h: seen.h, ..r };
        hits.push(HitRegion { rect: clip(RectF { x: row.x, w: tick.x + BOX_W - row.x, ..row }), action: Action::Todo(TodoAction::Cycle(i)), drag: false });
        hits.push(HitRegion { rect: clip(RectF { x: text_x, w: (right_edge - text_x).max(0.0), ..row }), action: Action::Todo(TodoAction::Select(i)), drag: false });
        if show_actions {
            hits.push(HitRegion { rect: clip(edit), action: Action::Todo(TodoAction::Edit(i)), drag: false });
            hits.push(HitRegion { rect: clip(remove), action: Action::Todo(TodoAction::Remove(i)), drag: false });
        }
    }

    fn draw_detail(&mut self, p: &mut Painter, area: RectF, idx: usize, hits: &mut Vec<HitRegion>) {
        let Some(t) = self.items.get(idx) else {
            self.selected = None;
            return;
        };
        let theme = p.theme.clone();
        let head = RectF { h: 28.0, ..area };
        let back = RectF { w: 28.0, ..head };
        p.icon(GLYPH_BACK, back, 12.0, theme.text);
        hits.push(HitRegion { rect: back, action: Action::Todo(TodoAction::Back), drag: false });

        let saved_r = RectF { x: head.x + head.w - 48.0, y: head.y + 4.0, w: 48.0, h: 20.0 };
        p.round_rect(saved_r, 10.0, faint(theme.text, 0x10));
        p.text(tr("Saved"), saved_r, &TextStyle { size: 10.0, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        let title_r = RectF { x: head.x + 32.0, w: head.w - 86.0, ..head };
        if self.detail_field == DetailField::Title {
            p.round_rect(title_r, 6.0, faint(theme.text, 0x1E));
            self.field.draw(p, RectF { x: title_r.x + 6.0, w: title_r.w - 12.0, ..title_r }, tr("Task title"), 13.0);
        } else {
            p.text(&t.text, title_r, &TextStyle { size: 14.0, weight: 700, color: theme.text, ..TextStyle::default() });
            hits.push(HitRegion { rect: title_r, action: Action::Todo(TodoAction::EditDetailTitle), drag: false });
        }

        let body = RectF { x: area.x, y: head.y + head.h + 8.0, w: area.w, h: (area.y + area.h - (head.y + head.h + 8.0)).max(40.0) };
        self.list = body;
        let cw = (body.w - 10.0).max(200.0);
        let row_h = 26.0;
        let sec_h = 16.0;
        let mut y = body.y - self.scroll;
        let push_hit = |hits: &mut Vec<HitRegion>, r: RectF, action: Action| {
            let top = r.y.max(body.y);
            let bot = (r.y + r.h).min(body.y + body.h);
            if bot > top {
                hits.push(HitRegion { rect: RectF { y: top, h: bot - top, ..r }, action, drag: false });
            }
        };

        p.push_clip(body);

        // Section 1: Basics
        p.text(tr("Basics"), RectF { x: body.x, y, w: cw, h: sec_h }, &TextStyle { size: 11.5, weight: 700, color: theme.subtext, ..TextStyle::default() });
        y += sec_h + 4.0;
        p.text(tr("Status"), RectF { x: body.x, y, w: cw, h: 14.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        y += 16.0;
        let statuses = [
            (tr("Planned"), TaskStatus::Planned),
            (tr("In progress"), TaskStatus::InProgress),
            (tr("Completed"), TaskStatus::Completed),
            (tr("Skipped"), TaskStatus::Skipped),
        ];
        let sw = (cw - 12.0) / 4.0;
        for (k, (lbl, st)) in statuses.into_iter().enumerate() {
            let r = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: row_h };
            let on = t.status == st;
            p.round_rect(r, 7.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            p.text(lbl, r, &TextStyle { size: 11.0, weight: 600, color: if on { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, r, Action::Todo(TodoAction::SetStatus(st)));
        }
        y += row_h + 6.0;

        p.text(tr("Priority"), RectF { x: body.x, y, w: cw, h: 14.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        y += 16.0;
        let prios = [
            (tr("Low"), TaskPriority::Low),
            (tr("Medium"), TaskPriority::Medium),
            (tr("High"), TaskPriority::High),
            (tr("Urgent"), TaskPriority::Urgent),
        ];
        for (k, (lbl, pr)) in prios.into_iter().enumerate() {
            let r = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: row_h };
            let on = t.priority == pr;
            p.round_rect(r, 7.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            p.text(lbl, r, &TextStyle { size: 11.0, weight: 600, color: if on { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, r, Action::Todo(TodoAction::SetPriority(pr)));
        }
        y += row_h + 6.0;

        let half_w = (cw - 6.0) / 2.0;
        let cat_r = RectF { x: body.x, y, w: half_w, h: row_h };
        p.round_rect(cat_r, 7.0, faint(theme.text, 0x14));
        p.text(&format!("{}: {}", tr("Category"), t.category), RectF { x: cat_r.x + 10.0, w: cat_r.w - 20.0, ..cat_r }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
        push_hit(hits, cat_r, Action::Todo(TodoAction::CycleCategory));
        let ov_r = RectF { x: body.x + half_w + 6.0, y, w: half_w, h: row_h };
        p.round_rect(ov_r, 7.0, faint(if t.overdue_alert { theme.accent } else { theme.text }, if t.overdue_alert { 0x22 } else { 0x14 }));
        p.text(&format!("{}: {}", tr("Overdue alert"), tr(if t.overdue_alert { "On" } else { "Off" })), RectF { x: ov_r.x + 10.0, w: ov_r.w - 20.0, ..ov_r }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
        push_hit(hits, ov_r, Action::Todo(TodoAction::ToggleOverdueAlert));
        y += row_h + 12.0;

        // Section 2: Schedule
        p.text(tr("Schedule"), RectF { x: body.x, y, w: cw, h: sec_h }, &TextStyle { size: 11.5, weight: 700, color: theme.subtext, ..TextStyle::default() });
        y += sec_h + 4.0;
        p.text(tr("Time of day"), RectF { x: body.x, y, w: cw, h: 14.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        y += 16.0;
        let times = [
            (tr("Anytime"), TimeOfDay::Anytime),
            (tr("Morning"), TimeOfDay::Morning),
            (tr("Afternoon"), TimeOfDay::Afternoon),
            (tr("Evening"), TimeOfDay::Evening),
        ];
        for (k, (lbl, tod)) in times.into_iter().enumerate() {
            let r = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: row_h };
            let on = t.time_of_day == tod;
            p.round_rect(r, 7.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            p.text(lbl, r, &TextStyle { size: 11.0, weight: 600, color: if on { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, r, Action::Todo(TodoAction::SetTimeOfDay(tod)));
        }
        y += row_h + 6.0;

        let now = remind::now();
        let due_lbl = t.due.map(|d| when_text(d, now)).unwrap_or_else(|| tr("No date").into());
        if self.detail_field == DetailField::Due {
            let due_box = RectF { x: body.x, y, w: cw, h: row_h };
            p.round_rect(due_box, 7.0, faint(theme.accent, 0x22));
            self.field.draw(p, RectF { x: due_box.x + 10.0, w: due_box.w - 20.0, ..due_box }, tr("Type date (e.g. tomorrow, friday 6pm)"), 11.5);
        } else {
            let btns: [(&str, f32, TodoAction); 5] = [
                (tr("Today"), 54.0, TodoAction::SetDueToday),
                (tr("Tomorrow"), 68.0, TodoAction::SetDueTomorrow),
                ("-", 24.0, TodoAction::ShiftDueDays(-1)),
                (&format!("{}: {due_lbl}", tr("Due date")), (cw - 216.0).max(86.0), TodoAction::ToggleDatePicker),
                ("+", 24.0, TodoAction::ShiftDueDays(1)),
            ];
            let mut dx = body.x;
            for (lbl, bw, act) in btns {
                let r = RectF { x: dx, y, w: bw, h: row_h };
                p.round_rect(r, 7.0, faint(theme.text, 0x14));
                p.text(lbl, r, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, r, Action::Todo(act));
                dx += bw + 4.0;
            }
            let cal_edit = RectF { x: dx, y, w: 26.0, h: row_h };
            p.round_rect(cal_edit, 7.0, faint(theme.text, 0x14));
            p.icon(GLYPH_EDIT, cal_edit, 10.5, theme.subtext);
            push_hit(hits, cal_edit, Action::Todo(TodoAction::EditDue));
        }
        y += row_h + 6.0;

        if let Some((py, pm)) = self.date_picker {
            let first = Day { year: py, month: pm, day: 1 };
            let head_r = RectF { x: body.x, y, w: cw, h: 24.0 };
            p.round_rect(head_r, 7.0, faint(theme.text, 0x10));
            let prev_r = RectF { x: head_r.x, y, w: 28.0, h: 24.0 };
            let next_r = RectF { x: head_r.x + head_r.w - 76.0, y, w: 28.0, h: 24.0 };
            let clr_r = RectF { x: head_r.x + head_r.w - 46.0, y, w: 46.0, h: 24.0 };
            p.text("<", prev_r, &TextStyle { size: 11.5, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
            p.text(&first.text("MMMM yyyy"), RectF { x: prev_r.x + 28.0, y, w: (head_r.w - 108.0).max(60.0), h: 24.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
            p.text(">", next_r, &TextStyle { size: 11.5, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
            p.text(tr("Clear"), clr_r, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, prev_r, Action::Todo(TodoAction::ShiftPickerMonth(-1)));
            push_hit(hits, next_r, Action::Todo(TodoAction::ShiftPickerMonth(1)));
            push_hit(hits, clr_r, Action::Todo(TodoAction::ClearDue));
            y += 26.0;
            let cell_w = (cw - 12.0) / 7.0;
            let mut d = first.number() - i64::from(first.weekday());
            let sel_day = t.due.map(|m| m.div_euclid(DAY_MIN));
            for _row in 0..6 {
                for col in 0..7 {
                    let day = Day::from_number(d);
                    let r = RectF { x: body.x + col as f32 * (cell_w + 2.0), y, w: cell_w, h: 20.0 };
                    let in_month = day.month == pm;
                    let is_sel = sel_day == Some(d);
                    p.round_rect(r, 5.0, faint(if is_sel { theme.accent } else { theme.text }, if is_sel { 0x3A } else if in_month { 0x10 } else { 0x06 }));
                    p.text(&day.day.to_string(), r, &TextStyle { size: 10.0, weight: if is_sel { 700 } else { 500 }, color: if is_sel { theme.accent } else if in_month { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
                    push_hit(hits, r, Action::Todo(TodoAction::PickDueDay(d)));
                    d += 1;
                }
                y += 22.0;
            }
            y += 4.0;
        }

        let sched_rows: [(&str, &str, Option<&str>, DetailField, TimeTarget, TodoAction, TodoAction, TodoAction); 3] = [
            (tr("Start time"), tr("Add start time"), t.start_time.as_deref(), DetailField::Start, TimeTarget::Start, TodoAction::EditStartTime, TodoAction::CycleStartTime, TodoAction::FlipStartAmPm),
            (tr("End time"), tr("Add end time"), t.end_time.as_deref(), DetailField::End, TimeTarget::End, TodoAction::EditEndTime, TodoAction::CycleEndTime, TodoAction::FlipEndAmPm),
            (tr("Break time"), tr("Add break time"), t.break_time.as_deref(), DetailField::Break, TimeTarget::Break, TodoAction::EditBreakTime, TodoAction::CycleBreakTime, TodoAction::FlipBreakAmPm),
        ];
        for (label, add_lbl, val_opt, df, target, edit_act, _cycle_act, flip_act) in sched_rows {
            if self.detail_field == df {
                let r = RectF { x: body.x, y, w: cw, h: row_h };
                p.round_rect(r, 7.0, faint(theme.accent, 0x22));
                p.text(&format!("{label}:"), RectF { x: r.x + 10.0, w: 78.0, ..r }, &TextStyle { size: 11.0, weight: 600, color: theme.accent, ..TextStyle::default() });
                self.field.draw(p, RectF { x: r.x + 90.0, w: (r.w - 100.0).max(60.0), ..r }, tr("e.g. 9:30 am, 14:00"), 11.5);
            } else {
                let has_val = val_opt.is_some();
                let right_btns = if has_val { 76.0 } else { 30.0 };
                let r = RectF { x: body.x, y, w: cw - right_btns, h: row_h };
                p.round_rect(r, 7.0, faint(theme.text, 0x14));
                let txt = match val_opt {
                    Some(v) => format!("{label}: {}", fmt_12h(v)),
                    None => format!("{label}: {add_lbl}"),
                };
                p.text(&txt, RectF { x: r.x + 10.0, w: r.w - 20.0, ..r }, &TextStyle { size: 11.5, color: if has_val { theme.text } else { theme.subtext }, ..TextStyle::default() });
                push_hit(hits, r, Action::Todo(TodoAction::ToggleTimePicker(target)));
                let edit_b = RectF { x: r.x + r.w + 4.0, y, w: 26.0, h: row_h };
                p.round_rect(edit_b, 7.0, faint(theme.text, 0x14));
                p.icon(GLYPH_EDIT, edit_b, 10.5, theme.subtext);
                push_hit(hits, edit_b, Action::Todo(edit_act));
                if let Some(v) = val_opt {
                    let ap = RectF { x: edit_b.x + 30.0, y, w: 42.0, h: row_h };
                    let ap_lbl = parse_hhmm(v).map(|m| if m >= 12 * 60 { "PM" } else { "AM" }).unwrap_or("AM");
                    p.round_rect(ap, 7.0, faint(theme.accent, 0x22));
                    p.text(ap_lbl, ap, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                    push_hit(hits, ap, Action::Todo(flip_act));
                }
            }
            y += row_h + 6.0;
            if self.time_picker == Some(target) {
                let steps: [(&str, TodoAction); 5] = [
                    ("-1h", TodoAction::AdjustTime(target, -60)),
                    ("+1h", TodoAction::AdjustTime(target, 60)),
                    ("-5m", TodoAction::AdjustTime(target, -5)),
                    ("+5m", TodoAction::AdjustTime(target, 5)),
                    (tr("Clear"), TodoAction::ClearTime(target)),
                ];
                let sw = (cw - 16.0) / 5.0;
                for (k, (lbl, act)) in steps.into_iter().enumerate() {
                    let sr = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: 22.0 };
                    p.round_rect(sr, 6.0, faint(theme.accent, 0x1E));
                    p.text(lbl, sr, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                    push_hit(hits, sr, Action::Todo(act));
                }
                y += 26.0;
            }
        }
        if let Some(win) = duration_text(t.start_time.as_deref(), t.end_time.as_deref()) {
            p.text(&win, RectF { x: body.x, y, w: cw, h: 18.0 }, &TextStyle { size: 11.5, weight: 600, color: theme.accent, ..TextStyle::default() });
            y += 22.0;
        }
        y += 6.0;

        // Section 3: Reminders
        p.text(tr("Reminders"), RectF { x: body.x, y, w: cw, h: sec_h }, &TextStyle { size: 11.5, weight: 700, color: theme.subtext, ..TextStyle::default() });
        y += sec_h + 4.0;
        if self.detail_field == DetailField::Alarm {
            let r = RectF { x: body.x, y, w: cw - 30.0, h: row_h };
            p.round_rect(r, 7.0, faint(theme.accent, 0x22));
            p.text(&format!("{}:", tr("Alarm")), RectF { x: r.x + 10.0, w: 56.0, ..r }, &TextStyle { size: 11.0, weight: 600, color: theme.accent, ..TextStyle::default() });
            self.field.draw(p, RectF { x: r.x + 68.0, w: (r.w - 78.0).max(60.0), ..r }, tr("e.g. 8:00 am, 20:30"), 11.5);
            let cancel_r = RectF { x: r.x + r.w + 4.0, y, w: 26.0, h: row_h };
            p.round_rect(cancel_r, 7.0, faint(theme.text, 0x14));
            p.icon(GLYPH_REMOVE, cancel_r, 10.5, theme.subtext);
            push_hit(hits, cancel_r, Action::Todo(TodoAction::ClearAlarm));
        } else {
            let has_alarm = t.reminder.is_some();
            let right_btns = if has_alarm { 134.0 } else { 60.0 };
            let alarm_r = RectF { x: body.x, y, w: cw - right_btns, h: row_h };
            p.round_rect(alarm_r, 7.0, faint(theme.text, 0x14));
            let alarm_txt = match (t.reminder.as_deref(), t.alarm_paused) {
                (Some(v), true) => format!("{}: {} ({})", tr("Alarm"), fmt_12h(v), tr("Paused")),
                (Some(v), false) => format!("{}: {}", tr("Alarm"), fmt_12h(v)),
                (None, _) => format!("{}: {}", tr("Alarm"), tr("Add alarm")),
            };
            p.text(&alarm_txt, RectF { x: alarm_r.x + 10.0, w: alarm_r.w - 20.0, ..alarm_r }, &TextStyle { size: 11.5, color: if has_alarm && !t.alarm_paused { theme.text } else { theme.subtext }, ..TextStyle::default() });
            push_hit(hits, alarm_r, Action::Todo(TodoAction::ToggleTimePicker(TimeTarget::Alarm)));
            let edit_b = RectF { x: alarm_r.x + alarm_r.w + 4.0, y, w: 26.0, h: row_h };
            p.round_rect(edit_b, 7.0, faint(theme.text, 0x14));
            p.icon(GLYPH_EDIT, edit_b, 10.5, theme.subtext);
            push_hit(hits, edit_b, Action::Todo(TodoAction::EditAlarm));
            let play_b = RectF { x: edit_b.x + 30.0, y, w: 26.0, h: row_h };
            let active = has_alarm && !t.alarm_paused;
            p.round_rect(play_b, 7.0, faint(if active { theme.accent } else { theme.text }, if active { 0x22 } else { 0x14 }));
            p.icon(if active { '\u{E769}' } else { '\u{E768}' }, play_b, 10.5, if active { theme.accent } else { theme.text });
            push_hit(hits, play_b, Action::Todo(TodoAction::ToggleAlarmPause));
            if let Some(v) = t.reminder.as_deref() {
                let cancel_b = RectF { x: play_b.x + 30.0, y, w: 26.0, h: row_h };
                p.round_rect(cancel_b, 7.0, faint(theme.text, 0x14));
                p.icon(GLYPH_REMOVE, cancel_b, 10.5, theme.subtext);
                push_hit(hits, cancel_b, Action::Todo(TodoAction::ClearAlarm));
                let ap = RectF { x: cancel_b.x + 30.0, y, w: 40.0, h: row_h };
                let ap_lbl = parse_hhmm(v).map(|m| if m >= 12 * 60 { "PM" } else { "AM" }).unwrap_or("AM");
                p.round_rect(ap, 7.0, faint(theme.accent, 0x22));
                p.text(ap_lbl, ap, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, ap, Action::Todo(TodoAction::FlipAlarmAmPm));
            }
        }
        y += row_h + 6.0;
        if self.time_picker == Some(TimeTarget::Alarm) {
            let steps: [(&str, TodoAction); 5] = [
                ("-1h", TodoAction::AdjustTime(TimeTarget::Alarm, -60)),
                ("+1h", TodoAction::AdjustTime(TimeTarget::Alarm, 60)),
                ("-5m", TodoAction::AdjustTime(TimeTarget::Alarm, -5)),
                ("+5m", TodoAction::AdjustTime(TimeTarget::Alarm, 5)),
                (tr("Clear"), TodoAction::ClearTime(TimeTarget::Alarm)),
            ];
            let sw = (cw - 16.0) / 5.0;
            for (k, (lbl, act)) in steps.into_iter().enumerate() {
                let sr = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: 22.0 };
                p.round_rect(sr, 6.0, faint(theme.accent, 0x1E));
                p.text(lbl, sr, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, sr, Action::Todo(act));
            }
            y += 26.0;
        }
        let snd_r = RectF { x: body.x, y, w: cw - 30.0, h: row_h };
        p.round_rect(snd_r, 7.0, faint(theme.text, 0x14));
        p.text(&format!("{}: {}", tr("Sound"), tr(t.alarm_sound.label())), RectF { x: snd_r.x + 10.0, w: snd_r.w - 20.0, ..snd_r }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
        push_hit(hits, snd_r, Action::Todo(TodoAction::CycleAlarmSound));
        let tst_r = RectF { x: snd_r.x + snd_r.w + 4.0, y, w: 26.0, h: row_h };
        p.round_rect(tst_r, 7.0, faint(theme.accent, 0x1E));
        p.icon('\u{E768}', tst_r, 10.5, theme.accent);
        push_hit(hits, tst_r, Action::Todo(TodoAction::TestAlarmSound));
        y += row_h + 12.0;

        // Section 4: Checklist
        let done_c = t.checklist.iter().filter(|c| c.done).count();
        let chk_title = if t.checklist.is_empty() { tr("Checklist").into() } else { format!("{} ({done_c}/{})", tr("Checklist"), t.checklist.len()) };
        p.text(&chk_title, RectF { x: body.x, y, w: cw, h: sec_h }, &TextStyle { size: 11.5, weight: 700, color: theme.subtext, ..TextStyle::default() });
        y += sec_h + 4.0;

        let add_btn_w = 112.0;
        let input_r = RectF { x: body.x, y, w: (cw - add_btn_w - 6.0).max(120.0), h: row_h };
        let chk_active = self.field.active() && self.detail_field == DetailField::Checklist;
        p.round_rect(input_r, 7.0, faint(theme.text, if chk_active { 0x28 } else { 0x16 }));
        if self.detail_field == DetailField::Checklist {
            self.field.draw(p, RectF { x: input_r.x + 10.0, w: input_r.w - 20.0, ..input_r }, tr("Add a step"), 11.5);
        } else {
            p.text(tr("Add a step"), RectF { x: input_r.x + 10.0, w: input_r.w - 20.0, ..input_r }, &TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() });
        }
        push_hit(hits, input_r, Action::Todo(TodoAction::Write));
        let add_r = RectF { x: input_r.x + input_r.w + 6.0, y, w: add_btn_w, h: row_h };
        p.round_rect(add_r, 7.0, faint(theme.accent, 0x24));
        p.text(tr("+ Checklist step"), add_r, &TextStyle { size: 11.0, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
        push_hit(hits, add_r, Action::Todo(TodoAction::AddChecklist));
        y += row_h + 6.0;

        for (ci, item) in t.checklist.iter().enumerate() {
            let r = RectF { x: body.x, y, w: cw, h: CHECK_H };
            if self.detail_field == DetailField::EditChecklist(ci) {
                p.round_rect(r, 7.0, faint(theme.accent, 0x22));
                self.field.draw(p, RectF { x: r.x + 10.0, w: r.w - 20.0, ..r }, tr("Edit step"), 12.0);
            } else {
                p.round_rect(r, 7.0, faint(theme.text, 0x0E));
                p.icon(if item.done { GLYPH_TICKED } else { GLYPH_OPEN }, RectF { w: 26.0, ..r }, 13.0, if item.done { theme.accent } else { theme.text });
                let del_r = RectF { x: r.x + r.w - 26.0, w: 26.0, ..r };
                let edit_r = RectF { x: del_r.x - 24.0, w: 24.0, ..r };
                p.icon(GLYPH_EDIT, edit_r, 10.5, theme.subtext);
                p.icon(GLYPH_REMOVE, del_r, 10.0, theme.subtext);
                p.text(&item.text, RectF { x: r.x + 26.0, w: (r.w - 76.0).max(20.0), ..r }, &TextStyle { size: 12.0, color: if item.done { theme.subtext } else { theme.text }, ..TextStyle::default() });
                push_hit(hits, RectF { w: r.w - 50.0, ..r }, Action::Todo(TodoAction::ToggleChecklist(idx, ci)));
                push_hit(hits, edit_r, Action::Todo(TodoAction::EditChecklist(ci)));
                push_hit(hits, del_r, Action::Todo(TodoAction::RemoveChecklist(idx, ci)));
            }
            y += CHECK_H + 4.0;
        }

        p.pop_clip();

        let total_h = (y + self.scroll) - body.y;
        self.scroll = self.scroll.min((total_h - body.h).max(0.0)).max(0.0);
        crate::ui::scroll::report(body, self.scroll, total_h, false, WHEEL_STEP);
        if total_h > body.h {
            let thumb_h = (body.h * body.h / total_h).max(22.0);
            let thumb_y = body.y + (body.h - thumb_h) * (self.scroll / (total_h - body.h));
            p.round_rect(RectF { x: body.x + body.w - 4.0, y: thumb_y, w: 3.0, h: thumb_h }, 1.5, faint(theme.text, 0x44));
        }
    }

    fn draw_done_line(&self, p: &mut Painter, row: RectF, seen: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let done = self.items.len() - self.open_count();
        p.icon(if self.show_done { GLYPH_UNFOLDED } else { GLYPH_FOLDED }, RectF { w: BOX_W, ..row }, 10.0, theme.subtext);
        let st = TextStyle { size: 12.0, weight: 600, color: theme.subtext, ..TextStyle::default() };
        p.text(&trf("{} done", &[&done]), RectF { x: row.x + BOX_W + 4.0, w: row.w - BOX_W - 90.0, ..row }, &st);
        let fold = RectF { y: seen.y, h: seen.h, w: row.w - 80.0, ..row };
        hits.push(HitRegion { rect: fold, action: Action::Todo(TodoAction::ShowDone), drag: false });
        if self.show_done {
            let b = RectF { x: row.x + row.w - 70.0, y: row.y + 3.0, w: 66.0, h: row.h - 6.0 };
            p.round_rect(b, b.h / 2.0, faint(theme.text, 0x1C));
            p.text(tr("Clear"), b, &TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: RectF { y: seen.y.max(b.y), h: b.h.min(seen.h), ..b }, action: Action::Todo(TodoAction::ClearDone), drag: false });
        }
    }

    fn draw_list(&mut self, p: &mut Painter, list: RectF, now: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        self.list = list;
        self.row_rects.clear();
        let has_undo = self.deleted.as_ref().is_some_and(|(_, at)| tick_ms().saturating_sub(*at) <= UNDO_MS);
        let list_h = if has_undo { (list.h - 28.0).max(28.0) } else { list.h };
        let body = RectF { h: list_h, ..list };
        if self.items.is_empty() {
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("No tasks yet — try \"Pay rent friday\""), RectF { h: ROW_H, ..body }, &st);
        } else if !self.statuses {
            let open = self.open_count();
            let done = self.items.len() - open;
            // The open tasks, the "done" line, and the done tasks while unfolded.
            let rows: Vec<Option<usize>> = (0..open).map(Some).chain((done > 0).then_some(None)).chain((open..self.items.len()).filter(|_| self.show_done).map(Some)).collect();
            let all = rows.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
            self.scroll = self.scroll.min(all - body.h).max(0.0);
            crate::ui::scroll::report(body, self.scroll, all, false, WHEEL_STEP);
            p.push_clip(body);
            for (k, what) in rows.iter().enumerate() {
                let row = RectF { y: body.y + k as f32 * (ROW_H + ROW_GAP) - self.scroll, h: ROW_H, ..body };
                if row.y + row.h <= body.y || row.y >= body.y + body.h {
                    continue;
                }
                let top = row.y.max(body.y);
                let seen = RectF { y: top, h: (row.y + row.h).min(body.y + body.h) - top, ..row };
                match what {
                    Some(i) => {
                        self.row_rects.push((*i, seen));
                        self.draw_task(p, row, seen, *i, now, hits);
                    }
                    None => self.draw_done_line(p, row, seen, hits),
                }
            }
            p.pop_clip();
        } else {
            #[derive(Clone, Copy)]
            enum RowKind {
                Head(u8, &'static str, Rgba, usize, bool),
                Task(usize),
            }
            let in_prog: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::InProgress).collect();
            let planned: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::Planned).collect();
            let completed: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::Completed).collect();
            let skipped: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::Skipped).collect();
            let mut rows: Vec<RowKind> = Vec::new();
            for (bit, title, dot_col, list_idx, can_clear) in [
                (0u8, tr("Planned"), BAR_PLANNED, &planned, false),
                (1u8, tr("In progress"), BAR_PROGRESS, &in_prog, false),
                (2u8, tr("Completed"), BAR_DONE, &completed, !completed.is_empty()),
                (3u8, tr("Skipped"), Rgba(0x9A, 0xA0, 0xA6, 0xC0), &skipped, !skipped.is_empty()),
            ] {
                rows.push(RowKind::Head(bit, title, dot_col, list_idx.len(), can_clear));
                if self.collapsed_sections & (1 << bit) == 0 {
                    rows.extend(list_idx.iter().copied().map(RowKind::Task));
                }
            }
            let all = rows.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
            self.scroll = self.scroll.min(all - body.h).max(0.0);
            crate::ui::scroll::report(body, self.scroll, all, false, WHEEL_STEP);
            p.push_clip(body);
            for (k, what) in rows.iter().enumerate() {
                let row = RectF { y: body.y + k as f32 * (ROW_H + ROW_GAP) - self.scroll, h: ROW_H, ..body };
                if row.y + row.h <= body.y || row.y >= body.y + body.h {
                    continue;
                }
                let top = row.y.max(body.y);
                let seen = RectF { y: top, h: (row.y + row.h).min(body.y + body.h) - top, ..row };
                match *what {
                    RowKind::Head(bit, title, dot_col, count, can_clear) => {
                        p.circle(row.x + 10.0, row.y + row.h / 2.0, 4.5, dot_col);
                        let st = TextStyle { size: 12.0, weight: 700, color: theme.text, ..TextStyle::default() };
                        let tw = p.text_width(title, &st).ceil();
                        p.text(title, RectF { x: row.x + 20.0, w: tw + 4.0, ..row }, &st);
                        let pill = RectF { x: row.x + 26.0 + tw, y: row.y + 5.0, w: 22.0, h: row.h - 10.0 };
                        p.round_rect(pill, pill.h / 2.0, faint(theme.text, 0x18));
                        p.text(&count.to_string(), pill, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
                        let fold_w = if can_clear { row.w - 72.0 } else { row.w };
                        hits.push(HitRegion { rect: RectF { y: seen.y, h: seen.h, w: fold_w, ..row }, action: Action::Todo(TodoAction::ToggleSection(bit)), drag: false });
                        if can_clear {
                            let b = RectF { x: row.x + row.w - 66.0, y: row.y + 4.0, w: 62.0, h: row.h - 8.0 };
                            p.round_rect(b, b.h / 2.0, faint(theme.text, 0x1C));
                            p.text(tr("Clear"), b, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                            hits.push(HitRegion { rect: RectF { y: seen.y.max(b.y), h: b.h.min(seen.h), ..b }, action: Action::Todo(TodoAction::ClearDone), drag: false });
                        }
                    }
                    RowKind::Task(i) => {
                        self.row_rects.push((i, seen));
                        self.draw_task(p, row, seen, i, now, hits);
                    }
                }
            }
            p.pop_clip();
        }
        if has_undo {
            let ur = RectF { x: list.x, y: list.y + list.h - 24.0, w: list.w, h: 24.0 };
            p.round_rect(ur, 6.0, faint(theme.accent, 0x20));
            p.text(tr("Deleted · Undo"), ur, &TextStyle { size: 11.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: ur, action: Action::Todo(TodoAction::UndoDelete), drag: false });
        }
    }
}

impl Panel for TodoPanel {
    fn id(&self) -> PanelId {
        PanelId::Todo
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.statuses = ctx.cfg.todo.statuses;
        self.tx = Some(ctx.tx.clone());
        if self.file.is_none() {
            self.load(data_dir().join("todos.json"));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.editing = None;
        self.selected = None;
        self.field.release();
        self.scroll = 0.0;
        self.items.clear();
        self.items.shrink_to_fit();
        self.file = None;
        self.tx = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let now = remind::now();
        if let Some(idx) = self.selected {
            self.draw_detail(p, area, idx, hits);
        } else {
            self.draw_write(p, RectF { h: WRITE_H, ..area }, now, hits);
            let list = RectF { y: area.y + WRITE_H + GAP, h: area.h - WRITE_H - GAP, ..area };
            self.draw_list(p, list, now, hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Todo(a) = a else { return false };
        match a {
            TodoAction::Write => {
                self.editing = None;
                self.detail_field = DetailField::Checklist;
                self.field.focus(ctx.hwnd);
            }
            TodoAction::EditDetailTitle => {
                if let Some(t) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Title;
                    self.field.text = t.text.clone();
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::EditDue => {
                self.detail_field = DetailField::Due;
                self.field.text.clear();
                self.field.focus(ctx.hwnd);
            }
            TodoAction::EditStartTime => {
                if let Some(t) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Start;
                    self.field.text = t.start_time.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::EditEndTime => {
                if let Some(t) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::End;
                    self.field.text = t.end_time.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::EditBreakTime => {
                if let Some(t) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Break;
                    self.field.text = t.break_time.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::EditAlarm => {
                if let Some(t) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Alarm;
                    self.field.text = t.reminder.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::ToggleAlarmPause => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if t.reminder.is_none() {
                        t.reminder = Some("08:00".into());
                        t.alarm_paused = false;
                    } else {
                        t.alarm_paused = !t.alarm_paused;
                    }
                    self.changed();
                }
            }
            TodoAction::ClearAlarm => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.reminder = None;
                    t.alarm_paused = false;
                    self.detail_field = DetailField::Checklist;
                    self.time_picker = None;
                    self.field.text.clear();
                    self.field.release();
                    self.changed();
                }
            }
            TodoAction::CycleAlarmSound => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.alarm_sound = t.alarm_sound.next();
                    self.changed();
                }
            }
            TodoAction::TestAlarmSound => {
                if let Some(t) = self.selected.and_then(|i| self.items.get(i)) {
                    play_alarm_sound(t.alarm_sound);
                }
            }
            TodoAction::ToggleDatePicker => {
                if self.date_picker.is_some() {
                    self.date_picker = None;
                } else {
                    let base = self.selected.and_then(|i| self.items.get(i)).and_then(|t| t.due).map(|d| Day::from_number(d.div_euclid(DAY_MIN))).unwrap_or_else(Day::today);
                    self.date_picker = Some((base.year, base.month));
                }
            }
            TodoAction::ShiftPickerMonth(delta) => {
                if let Some((y, m)) = self.date_picker {
                    let total = y * 12 + (m as i32 - 1) + delta;
                    self.date_picker = Some((total.div_euclid(12), (total.rem_euclid(12) + 1) as u8));
                }
            }
            TodoAction::PickDueDay(day_num) => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    let tod = t.due.map(|m| m.rem_euclid(DAY_MIN)).unwrap_or(18 * 60);
                    t.due = Some(day_num * DAY_MIN + tod);
                    self.date_picker = None;
                    self.changed();
                }
            }
            TodoAction::ToggleTimePicker(target) => {
                self.time_picker = if self.time_picker == Some(*target) { None } else { Some(*target) };
            }
            TodoAction::AdjustTime(target, delta) => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    match target {
                        TimeTarget::Start => adjust_time(&mut t.start_time, *delta, "09:00"),
                        TimeTarget::End => adjust_time(&mut t.end_time, *delta, t.start_time.as_deref().unwrap_or("09:30")),
                        TimeTarget::Break => adjust_time(&mut t.break_time, *delta, "12:00"),
                        TimeTarget::Alarm => {
                            adjust_time(&mut t.reminder, *delta, "08:00");
                            t.alarm_paused = false;
                        }
                    }
                    self.changed();
                }
            }
            TodoAction::ClearTime(target) => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    match target {
                        TimeTarget::Start => t.start_time = None,
                        TimeTarget::End => t.end_time = None,
                        TimeTarget::Break => t.break_time = None,
                        TimeTarget::Alarm => {
                            t.reminder = None;
                            t.alarm_paused = false;
                        }
                    }
                    self.time_picker = None;
                    self.changed();
                }
            }
            TodoAction::EditChecklist(ci) => {
                if let Some(item) = self.selected.and_then(|i| self.items.get(i)).and_then(|t| t.checklist.get(*ci)) {
                    self.detail_field = DetailField::EditChecklist(*ci);
                    self.field.text = item.text.clone();
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::Cycle(i) => self.cycle(*i),
            TodoAction::Skip(i) => {
                if let Some(t) = self.items.get_mut(*i) {
                    t.status = if t.status == TaskStatus::Skipped { TaskStatus::Planned } else { TaskStatus::Skipped };
                    self.changed();
                }
            }
            TodoAction::Edit(i) => {
                if let Some(t) = self.items.get(*i) {
                    let now = remind::now();
                    let draft = match t.due {
                        Some(at) => format!("{} {}", t.text, when_text(at, now)),
                        None => t.text.clone(),
                    };
                    self.editing = Some(*i);
                    self.field.text = draft;
                    self.field.focus(ctx.hwnd);
                }
            }
            TodoAction::Select(i) => {
                if *i < self.items.len() {
                    self.editing = None;
                    self.detail_field = DetailField::Checklist;
                    self.scroll = 0.0;
                    self.selected = Some(*i);
                }
            }
            TodoAction::Back => {
                self.detail_field = DetailField::Checklist;
                self.field.release();
                self.scroll = 0.0;
                self.selected = None;
            }
            TodoAction::SetStatus(st) => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.status = *st;
                    t.completed_at = (*st == TaskStatus::Completed).then(remind::now);
                    self.changed();
                }
            }
            TodoAction::SetPriority(pr) => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.priority = *pr;
                    self.changed();
                }
            }
            TodoAction::CycleCategory => {
                const CATS: [&str; 4] = ["General", "Work", "Study", "Personal"];
                let typed = self.field.text.trim().to_string();
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if !typed.is_empty() && parse_hhmm(&typed).is_none() {
                        t.category = typed;
                        self.field.text.clear();
                    } else {
                        let pos = CATS.iter().position(|&c| c == t.category).unwrap_or(0);
                        t.category = CATS[(pos + 1) % CATS.len()].into();
                    }
                    self.changed();
                }
            }
            TodoAction::SetTimeOfDay(tod) => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.time_of_day = *tod;
                    self.changed();
                }
            }
            TodoAction::SetDueToday => {
                let day = remind::now().div_euclid(DAY_MIN);
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.due = Some(day * DAY_MIN + 18 * 60);
                    self.changed();
                }
            }
            TodoAction::SetDueTomorrow => {
                let day = remind::now().div_euclid(DAY_MIN) + 1;
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.due = Some(day * DAY_MIN + 18 * 60);
                    self.changed();
                }
            }
            TodoAction::ShiftDueDays(delta) => {
                let today_min = remind::now().div_euclid(DAY_MIN) * DAY_MIN + 18 * 60;
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.due = Some(t.due.unwrap_or(today_min) + delta * DAY_MIN);
                    self.changed();
                }
            }
            TodoAction::ClearDue => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.due = None;
                    self.changed();
                }
            }
            TodoAction::ToggleOverdueAlert => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.overdue_alert = !t.overdue_alert;
                    self.changed();
                }
            }
            TodoAction::CycleStartTime => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        t.start_time = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        t.start_time = next_time_slot(t.start_time.as_deref());
                        if t.start_time.is_none() {
                            t.end_time = None;
                        }
                    }
                    self.changed();
                }
            }
            TodoAction::FlipStartAmPm => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.start_time = t.start_time.as_deref().and_then(flip_ampm).or_else(|| Some("09:00".into()));
                    self.changed();
                }
            }
            TodoAction::CycleEndTime => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        t.end_time = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        let (s, e) = next_end_time(t.start_time.as_deref(), t.end_time.as_deref());
                        t.start_time = s;
                        t.end_time = e;
                    }
                    self.changed();
                }
            }
            TodoAction::FlipEndAmPm => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.end_time = t.end_time.as_deref().and_then(flip_ampm).or_else(|| Some("09:30".into()));
                    self.changed();
                }
            }
            TodoAction::CycleBreakTime => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        t.break_time = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        t.break_time = next_time_slot(t.break_time.as_deref());
                    }
                    self.changed();
                }
            }
            TodoAction::FlipBreakAmPm => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.break_time = t.break_time.as_deref().and_then(flip_ampm).or_else(|| Some("12:00".into()));
                    self.changed();
                }
            }
            TodoAction::ToggleReminder => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        t.reminder = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        t.reminder = next_time_slot(t.reminder.as_deref());
                    }
                    self.changed();
                }
            }
            TodoAction::FlipAlarmAmPm => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    t.reminder = t.reminder.as_deref().and_then(flip_ampm).or_else(|| Some("08:00".into()));
                    self.changed();
                }
            }
            TodoAction::ToggleSection(bit) => {
                self.collapsed_sections ^= 1 << bit;
            }
            TodoAction::ToggleChecklist(ti, ci) => {
                if let Some(item) = self.items.get_mut(*ti).and_then(|t| t.checklist.get_mut(*ci)) {
                    item.done = !item.done;
                    self.changed();
                }
            }
            TodoAction::RemoveChecklist(ti, ci) => {
                if let Some(t) = self.items.get_mut(*ti)
                    && *ci < t.checklist.len()
                {
                    t.checklist.remove(*ci);
                    self.changed();
                }
            }
            TodoAction::AddChecklist => {
                if let Some(t) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    let n = t.checklist.len() + 1;
                    let text = self.field.text.trim();
                    let label = if text.is_empty() { format!("Step {n}") } else { text.to_string() };
                    t.checklist.push(ChecklistItem { text: label, done: false });
                    self.field.text.clear();
                    self.changed();
                }
            }
            TodoAction::Remove(i) => {
                if self.selected == Some(*i) {
                    self.selected = None;
                }
                self.remove(*i);
            }
            TodoAction::UndoDelete => {
                if let Some((t, _)) = self.deleted.take() {
                    self.items.push(t);
                    self.changed();
                }
            }
            TodoAction::ShowDone => self.show_done = !self.show_done,
            TodoAction::ClearDone => self.clear_done(),
        }
        true
    }

    fn on_event(&mut self, _e: &AppEvent, _ctx: &mut Ctx) -> bool {
        false
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => {
                let text = self.field.text.clone();
                if let Some(idx) = self.selected {
                    let df = self.detail_field;
                    let trimmed = text.trim();
                    if let Some(t) = self.items.get_mut(idx) {
                        match df {
                            DetailField::Title => {
                                if !trimmed.is_empty() {
                                    t.text = trimmed.to_string();
                                    self.changed();
                                }
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Due => {
                                if trimmed.is_empty() {
                                    t.due = None;
                                    self.changed();
                                } else {
                                    let now = remind::now();
                                    let today = crate::calendar::dates::Day::from_number(now.div_euclid(DAY_MIN));
                                    if let Ok((_, at)) = crate::calendar::words::read(trimmed, today, now) {
                                        t.due = Some(at);
                                        self.changed();
                                    }
                                }
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Start => {
                                t.start_time = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| t.start_time.clone()) };
                                self.changed();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::End => {
                                t.end_time = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| t.end_time.clone()) };
                                self.changed();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Break => {
                                t.break_time = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| t.break_time.clone()) };
                                self.changed();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Alarm => {
                                t.reminder = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| t.reminder.clone()) };
                                self.changed();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::EditChecklist(ci) => {
                                if !trimmed.is_empty()
                                    && let Some(item) = t.checklist.get_mut(ci)
                                {
                                    item.text = trimmed.to_string();
                                    self.changed();
                                }
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Checklist => {
                                let now = remind::now();
                                let today = crate::calendar::dates::Day::from_number(now.div_euclid(DAY_MIN));
                                if !trimmed.is_empty()
                                    && let Ok((rest, at)) = crate::calendar::words::read(trimmed, today, now)
                                    && rest.trim().is_empty()
                                {
                                    t.due = Some(at);
                                    self.field.text.clear();
                                    self.changed();
                                } else if apply_detail_input(&text, &mut t.start_time, &mut t.end_time, &mut t.reminder, &mut t.checklist) {
                                    self.field.text.clear();
                                    self.changed();
                                }
                            }
                        }
                    }
                } else {
                    let ok = match self.editing {
                        Some(i) => self.save_edit(i, &text, remind::now()),
                        None => self.add(&text, remind::now()),
                    };
                    if ok {
                        self.field.text.clear();
                        if self.editing.is_none() {
                            self.field.release();
                        }
                    }
                }
            }
            '\u{1b}' if self.selected.is_some() && self.detail_field != DetailField::Checklist => {
                self.detail_field = DetailField::Checklist;
                self.field.text.clear();
                self.field.release();
            }
            '\u{1b}' if self.editing.is_some() => {
                self.editing = None;
                self.field.text.clear();
                self.field.release();
            }
            '\u{1b}' if self.field.text.is_empty() && self.selected.is_some() => {
                self.field.release();
                self.selected = None;
            }
            '\u{1b}' if self.field.text.is_empty() => self.field.release(),
            c => self.field.type_char(c),
        }
        true
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_list = self.list.contains(x, y);
        self.hovered_row = self.row_rects.iter().find(|(_, r)| r.contains(x, y)).map(|(i, _)| *i);
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if !self.over_list {
            return false;
        }
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::words::DAY_MIN;

    /// A Monday, 14:05, in minutes of local time.
    const NOW: i64 = 20_794 * DAY_MIN + 14 * 60 + 5;

    fn panel(name: &str) -> TodoPanel {
        let mut t = TodoPanel::new();
        t.load(kept::test_file(name));
        t
    }

    fn texts(t: &TodoPanel) -> Vec<(&str, TaskStatus)> {
        t.items.iter().map(|i| (i.text.as_str(), i.status)).collect()
    }

    #[test]
    fn what_is_added_is_there_next_time() {
        let mut t = panel("todo-again");
        assert!(t.add("buy milk", NOW));
        assert!(t.add("pay rent friday", NOW));
        assert!(!t.add("   ", NOW));
        drop(t);
        let t = panel("todo-again");
        assert_eq!(texts(&t), [("Pay rent", TaskStatus::Planned), ("buy milk", TaskStatus::Planned)]);
        std::fs::remove_file(kept::test_file("todo-again")).unwrap();
    }

    #[test]
    fn cycling_moves_a_task_through_statuses_and_back() {
        let mut t = panel("todo-tick");
        t.statuses = true;
        t.add("a", NOW);
        t.add("b", NOW);
        // "b" is the newest, so it is first.
        t.cycle(0);
        assert_eq!(texts(&t), [("b", TaskStatus::InProgress), ("a", TaskStatus::Planned)]);
        t.cycle(0);
        assert_eq!(texts(&t), [("a", TaskStatus::Planned), ("b", TaskStatus::Completed)]);
        t.cycle(1);
        assert_eq!(texts(&t), [("b", TaskStatus::Planned), ("a", TaskStatus::Planned)]);
        t.cycle(9);
        assert_eq!(t.items.len(), 2);
        std::fs::remove_file(kept::test_file("todo-tick")).unwrap();
    }

    #[test]
    fn clearing_removes_only_done_tasks() {
        let mut t = panel("todo-clear");
        t.statuses = true;
        for s in ["a", "b", "c"] {
            t.add(s, NOW);
        }
        t.cycle(0);
        t.cycle(0);
        t.cycle(0);
        t.cycle(0);
        t.clear_done();
        assert_eq!(texts(&t), [("a", TaskStatus::Planned)]);
        t.remove(0);
        t.remove(0);
        assert!(t.items.is_empty());
        std::fs::remove_file(kept::test_file("todo-clear")).unwrap();
    }

    #[test]
    fn no_more_than_the_most_are_taken() {
        let mut t = TodoPanel::new();
        t.items = (0..MOST).map(|i| Todo { text: i.to_string(), due: None, status: TaskStatus::Planned, priority: TaskPriority::Medium, category: "General".into(), start_time: None, end_time: None, break_time: None, time_of_day: TimeOfDay::Anytime, reminder: None, alarm_paused: false, alarm_sound: AlarmSound::Default, overdue_alert: true, checklist: Vec::new(), completed_at: None, added_ms: 0 }).collect();
        assert!(!t.add("one too many", NOW));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_todo() {
        let now = remind::now();
        let mut t = TodoPanel::new();
        t.statuses = true;
        let ms = now_unix_ms() as u64;
        t.items = ordered(&[
            Todo { text: "Pay rent".into(), due: Some(now + 3 * DAY_MIN), status: TaskStatus::InProgress, priority: TaskPriority::High, category: "General".into(), start_time: Some("09:00".into()), end_time: Some("09:30".into()), break_time: None, time_of_day: TimeOfDay::Morning, reminder: Some("08:55".into()), alarm_paused: false, alarm_sound: AlarmSound::Default, overdue_alert: true, checklist: Vec::new(), completed_at: None, added_ms: ms },
            Todo { text: "Call the dentist".into(), due: Some(now - 60), status: TaskStatus::Planned, priority: TaskPriority::Urgent, category: "Personal".into(), start_time: None, end_time: None, break_time: None, time_of_day: TimeOfDay::Anytime, reminder: None, alarm_paused: false, alarm_sound: AlarmSound::Default, overdue_alert: true, checklist: Vec::new(), completed_at: None, added_ms: ms },
            Todo { text: "Buy a birthday present for Mira".into(), due: None, status: TaskStatus::Planned, priority: TaskPriority::Medium, category: "Personal".into(), start_time: None, end_time: None, break_time: None, time_of_day: TimeOfDay::Anytime, reminder: None, alarm_paused: false, alarm_sound: AlarmSound::Default, overdue_alert: true, checklist: Vec::new(), completed_at: None, added_ms: ms },
            Todo { text: "Water the plants".into(), due: None, status: TaskStatus::Completed, priority: TaskPriority::Low, category: "General".into(), start_time: None, end_time: None, break_time: None, time_of_day: TimeOfDay::Anytime, reminder: None, alarm_paused: false, alarm_sound: AlarmSound::Default, overdue_alert: true, checklist: Vec::new(), completed_at: None, added_ms: ms },
            Todo { text: "Send the report".into(), due: None, status: TaskStatus::Completed, priority: TaskPriority::Medium, category: "Work".into(), start_time: None, end_time: None, break_time: None, time_of_day: TimeOfDay::Anytime, reminder: None, alarm_paused: false, alarm_sound: AlarmSound::Default, overdue_alert: true, checklist: Vec::new(), completed_at: None, added_ms: ms },
        ]);
        crate::ui::painter::shot::tab(PanelId::Todo, |p, area, hits| t.draw(p, area, hits));
    }
}
