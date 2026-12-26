//! The Habit tab: daily/periodic habits with streaks, checklists, categories,
//! reminders, frequencies and icons.

use std::path::PathBuf;

use super::{
    ChecklistItem, Frequency, Habit, HabitType, ICONS, MOST, TimeOfDay, TimeTarget, adjust_time, apply_detail_input, duration_text, effective_day, extract_time_meta, flip_ampm, fmt_12h, fmt_hhmm,
    next_end_time, next_time_slot, parse_hhmm, play_alarm_sound, weekday_initial,
};
use crate::todo::TaskStatus;
use crate::calendar::remind;
use crate::clipboard::panel::{now_unix_ms, tick_ms};
use crate::config::{Rgba, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 30.0;
const ROW_H: f32 = 44.0;
const CHECK_H: f32 = 22.0;
const GAP: f32 = 6.0;
const WHEEL_STEP: f32 = 32.0;
const GLYPH_ADD: char = '\u{E710}';
const GLYPH_TICKED: char = '\u{E73A}';
const GLYPH_OPEN: char = '\u{E739}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_EDIT: char = '\u{E70F}';
const GLYPH_BACK: char = '\u{E72B}';
const GLYPH_BELL: char = '\u{EA8F}';
const AMBER: Rgba = Rgba(0xF5, 0xA6, 0x23, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum HabitAction {
    Write,
    Toggle(usize),
    ToggleYesterday(usize),
    /// Cycle an earlier day in the last 7 days: Done -> Skipped -> Unmarked.
    ToggleWeekDay(usize, i64),
    Select(usize),
    EditDetailTitle,
    Remove(usize),
    SkipMissed,
    SkipToday,
    SkipRow(usize),
    TogglePause,
    ToggleVacation,
    ToggleShowPaused,
    Back,
    CycleType,
    CycleTarget,
    CycleFrequency,
    SetFrequency(Frequency),
    SetWeeklyDay(u8),
    AdjustMonthlyDay(i8),
    ToggleDay(u8),
    CycleIcon,
    CycleCategory,
    SetTimeOfDay(TimeOfDay),
    SetTodayStatus(TaskStatus),
    CycleStartTime,
    FlipStartAmPm,
    CycleEndTime,
    FlipEndAmPm,
    CycleBreakTime,
    FlipBreakAmPm,
    ToggleReminder,
    FlipAlarmAmPm,
    ToggleChecklist(usize, usize),
    EditChecklist(usize),
    RemoveChecklist(usize, usize),
    AddChecklist,
    EditStartTime,
    EditEndTime,
    EditBreakTime,
    EditAlarm,
    ToggleAlarmPause,
    ClearAlarm,
    CycleAlarmSound,
    TestAlarmSound,
    ToggleTimePicker(TimeTarget),
    AdjustTime(TimeTarget, i32),
    ClearTime(TimeTarget),
}

const CONFIRM_MS: u64 = 3000;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const CATEGORIES: [&str; 5] = ["General", "Health", "Focus", "Fitness", "Learning"];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum DetailField {
    #[default]
    Checklist,
    Title,
    Start,
    End,
    Break,
    Alarm,
    EditChecklist(usize),
}

#[derive(Default)]
pub struct HabitPanel {
    items: Vec<Habit>,
    file: Option<PathBuf>,
    field: Field,
    /// When `Some(i)`, shows the detail/editor view for habit `i`.
    selected: Option<usize>,
    detail_field: DetailField,
    time_picker: Option<TimeTarget>,
    /// Delete confirmation `(index, armed_at_ms)`.
    confirm_delete: Option<(usize, u64)>,
    show_paused: bool,
    rollover_hour: u8,
    scroll: f32,
    list: RectF,
    over_list: bool,
    tx: Option<EventSender>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn today_day(rollover_hour: u8) -> i64 {
    effective_day(remind::now(), rollover_hour)
}

impl HabitPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn load(&mut self, file: PathBuf) {
        self.items = kept::load::<Vec<Habit>>(&file);
        self.file = Some(file);
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &self.items) {
            log::debug(&format!("keeping habits failed: {e}"));
        } else if let Some(tx) = &self.tx {
            tx.send(AppEvent::AlarmsChanged);
        }
    }

    fn add(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.items.len() >= MOST {
            return false;
        }
        let (clean, start_time, end_time, reminder) = extract_time_meta(name);
        let added_ms = now_unix_ms() as u64;
        let mut h = Habit::new(clean, added_ms);
        h.created_day = Some(today_day(self.rollover_hour));
        h.start_time = start_time;
        h.end_time = end_time;
        h.reminder = reminder;
        self.items.insert(0, h);
        self.save();
        true
    }

    fn draw_list(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let all_paused = !self.items.is_empty() && self.items.iter().all(|h| h.paused);
        let vac_w = if self.items.is_empty() { 0.0 } else { 92.0 };
        let write = RectF { w: (area.w - vac_w - if vac_w > 0.0 { 6.0 } else { 0.0 }).max(120.0), h: HEAD_H, ..area };
        p.round_rect(write, write.h / 2.0, faint(theme.text, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_ADD, RectF { x: write.x + 10.0, w: 14.0, ..write }, 10.0, theme.accent);
        let (_, typed_start, typed_end, typed_rem) = extract_time_meta(&self.field.text);
        let typed_win = duration_text(typed_start.as_deref(), typed_end.as_deref());
        let badge = if self.field.active() {
            let mut parts: Vec<String> = Vec::new();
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
        let badge_st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        let badge_w = badge.as_ref().map_or(0.0, |b| p.text_width(b, &badge_st).ceil() + 12.0);
        self.field.draw(p, RectF { x: write.x + 30.0, w: (write.w - 40.0 - badge_w).max(60.0), ..write }, tr("Add a habit, e.g. Drink water"), 12.5);
        if let Some(b) = &badge {
            p.text(b, RectF { x: write.x + write.w - 12.0 - badge_w, w: badge_w, ..write }, &badge_st);
        }
        hits.push(HitRegion { rect: write, action: Action::Habit(HabitAction::Write), drag: false });
        if vac_w > 0.0 {
            let vac = RectF { x: write.x + write.w + 6.0, y: write.y, w: vac_w, h: HEAD_H };
            p.round_rect(vac, vac.h / 2.0, faint(if all_paused { theme.accent } else { theme.text }, 0x1A));
            p.text(tr(if all_paused { "Vacation: On" } else { "Vacation: Off" }), vac, &TextStyle { size: 10.5, weight: 600, color: if all_paused { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: vac, action: Action::Habit(HabitAction::ToggleVacation), drag: false });
        }

        let today = today_day(self.rollover_hour);
        let missed_name = self.items.iter().find(|h| !h.paused && !h.missed_days(today, 7).is_empty()).map(|h| h.name.clone());
        let mut list = RectF { y: area.y + HEAD_H + GAP, h: area.h - HEAD_H - GAP, ..area };
        if let Some(name) = missed_name {
            let banner = RectF { h: 24.0, ..list };
            p.round_rect(banner, 8.0, faint(theme.accent, 0x22));
            p.text(&trf("Missed {} — Mark skipped", &[&name]), banner, &TextStyle { size: 11.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: banner, action: Action::Habit(HabitAction::SkipMissed), drag: false });
            list = RectF { y: list.y + 28.0, h: (list.h - 28.0).max(0.0), ..list };
        }
        self.list = list;
        if self.items.is_empty() {
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("No habits yet"), RectF { h: 28.0, ..list }, &st);
            return;
        }
        let visible: Vec<usize> = self.items.iter().enumerate().filter(|(_, h)| !h.paused || self.show_paused).map(|(i, _)| i).collect();
        let paused_count = self.items.iter().filter(|h| h.paused).count();
        let total = visible.len() as f32 * (ROW_H + GAP) + if paused_count > 0 { 26.0 } else { 0.0 };
        self.scroll = self.scroll.min(total - list.h).max(0.0);
        crate::ui::scroll::report(list, self.scroll, total, false, WHEEL_STEP);
        p.push_clip(list);
        for (k, &i) in visible.iter().enumerate() {
            let h = &self.items[i];
            let row = RectF { y: list.y + k as f32 * (ROW_H + GAP) - self.scroll, h: ROW_H, ..list };
            if row.y + row.h <= list.y || row.y >= list.y + list.h {
                continue;
            }
            let top = row.y.max(list.y);
            let seen_h = (row.y + row.h).min(list.y + list.h) - top;
            let done = h.done_on(today);
            p.round_rect(row, 10.0, faint(theme.text, if done { 0x18 } else { 0x10 }));

            let tick = RectF { w: 32.0, ..row };
            if done {
                p.icon(GLYPH_TICKED, tick, 15.0, theme.accent);
            } else {
                let c = RectF { x: tick.x + 9.0, y: tick.y + (tick.h - 14.0) / 2.0, w: 14.0, h: 14.0 };
                p.round_rect_stroke(c, 7.0, 1.5, theme.subtext);
            }

            let armed = self.confirm_delete.is_some_and(|(di, at)| di == i && tick_ms().saturating_sub(at) <= CONFIRM_MS);
            let remove = RectF { x: row.x + row.w - 26.0, w: 26.0, ..row };
            p.icon(GLYPH_REMOVE, remove, 10.0, if armed { DANGER } else { theme.subtext });
            let edit = RectF { x: remove.x - 26.0, w: 26.0, ..row };
            p.icon(GLYPH_EDIT, edit, 11.0, theme.subtext);
            let skipped_today = h.skipped_on(today);
            let skip_r = RectF { x: edit.x - 36.0, y: row.y + 11.0, w: 32.0, h: 22.0 };
            p.round_rect(skip_r, 6.0, faint(if skipped_today { AMBER } else { theme.text }, 0x18));
            p.text(tr("Skip"), skip_r, &TextStyle { size: 10.0, weight: 600, color: if skipped_today { AMBER } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
            let yest_done = h.done_on(today - 1);
            let yest_w = if row.w >= 480.0 { 56.0 } else { 34.0 };
            let yest = RectF { x: skip_r.x - yest_w - 4.0, y: row.y + 11.0, w: yest_w, h: 22.0 };
            p.round_rect(yest, 6.0, faint(if yest_done { theme.accent } else { theme.text }, 0x18));
            p.text(if row.w >= 480.0 { tr("Yesterday") } else { tr("Yest") }, yest, &TextStyle { size: 10.0, weight: 600, color: if yest_done { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });

            let streak = h.streak(today);
            let st_today = h.status_on(today);
            let streak_text = if h.paused {
                trf("Paused · {}d", &[&streak])
            } else if st_today == TaskStatus::InProgress {
                format!("{} · {streak}d", tr("In progress"))
            } else if st_today == TaskStatus::Skipped {
                tr("Skipped").into()
            } else if h.habit_type == HabitType::Measure {
                format!("{}/{} · {}d", h.count_on(today), h.target.max(1), streak)
            } else if streak >= 30 {
                format!("{streak}d · {}", tr("30-Day"))
            } else if streak >= 14 {
                format!("{streak}d · {}", tr("Steady"))
            } else if streak >= 7 {
                format!("{streak}d · {}", tr("7-Day"))
            } else if streak >= 3 {
                format!("{streak}d · {}", tr("Spark"))
            } else if streak > 0 {
                format!("{streak}d")
            } else {
                h.frequency.summary()
            };
            let streak_st = TextStyle { size: 11.0, weight: 600, color: if streak > 0 && !h.paused { theme.accent } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
            let sw = p.text_width(&streak_text, &streak_st).ceil() + 8.0;
            p.text(&streak_text, RectF { x: yest.x - sw - 4.0, w: sw, ..row }, &streak_st);

            // 7-day strip: weekday initials + distinct done/skipped/missed/unscheduled/today states, 24px+ click targets.
            let day_step = 24.0;
            let dots_w = 7.0 * day_step;
            let dots_x = yest.x - sw - dots_w - 8.0;
            let show_dots = !h.paused && dots_x > row.x + 140.0;
            if show_dots {
                let cy = row.y + row.h / 2.0;
                for (d_idx, day) in ((today - 6)..=today).enumerate() {
                    let cx = dots_x + d_idx as f32 * day_step + day_step / 2.0;
                    let pill = RectF { x: cx - 10.0, y: cy - 10.0, w: 20.0, h: 20.0 };
                    let letter = weekday_initial(day);
                    let l_col = if h.done_on(day) {
                        p.circle(cx, cy, 10.0, theme.accent);
                        Rgba(0x12, 0x12, 0x18, 0xFF)
                    } else if h.skipped_on(day) {
                        p.round_rect_stroke(pill, 10.0, 1.5, AMBER);
                        AMBER
                    } else if !h.due_on(day) {
                        faint(theme.subtext, 0x55)
                    } else if day == today {
                        p.round_rect_stroke(pill, 10.0, 1.5, theme.accent);
                        theme.text
                    } else {
                        p.round_rect_stroke(pill, 10.0, 1.0, faint(theme.subtext, 0x55));
                        theme.subtext
                    };
                    p.text(letter, pill, &TextStyle { size: 10.0, weight: 700, color: l_col, align: Align::Center, ..TextStyle::default() });
                    let dot_r = RectF { x: cx - 12.0, y: top, w: 24.0, h: seen_h };
                    hits.push(HitRegion { rect: dot_r, action: Action::Habit(HabitAction::ToggleWeekDay(i, day)), drag: false });
                }
            }

            let tx = row.x + 34.0;
            let right_bound = if show_dots { dots_x - 8.0 } else { yest.x - sw - 8.0 };
            let tw = (right_bound - tx).max(40.0);
            let title_st = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
            p.text(&h.name, RectF { x: tx, y: row.y + 5.0, w: tw, h: 18.0 }, &title_st);
            let mut parts = vec![h.category.clone(), h.type_label().to_string()];
            if h.time_of_day != TimeOfDay::Anytime {
                parts.push(h.time_of_day.label().into());
            }
            if let Some(win) = duration_text(h.start_time.as_deref(), h.end_time.as_deref()) {
                parts.push(win);
            } else if !h.description.is_empty() {
                parts.push(h.description.clone());
            }
            if let Some(brk) = &h.break_time {
                parts.push(format!("{} {}", tr("Break"), fmt_12h(brk)));
            }
            let meta = parts.join(" · ");
            let sub_st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            let alarm_w = if let Some(rem) = &h.reminder {
                let rem_s = fmt_12h(rem);
                let rw = p.text_width(&rem_s, &sub_st).ceil() + 4.0;
                let mw = (tw - rw - 18.0).max(20.0);
                p.text(&meta, RectF { x: tx, y: row.y + 23.0, w: mw, h: 16.0 }, &sub_st);
                p.icon(GLYPH_BELL, RectF { x: tx + mw + 2.0, y: row.y + 23.0, w: 13.0, h: 16.0 }, 10.5, theme.subtext);
                p.text(&rem_s, RectF { x: tx + mw + 16.0, y: row.y + 23.0, w: rw, h: 16.0 }, &sub_st);
                rw
            } else {
                p.text(&meta, RectF { x: tx, y: row.y + 23.0, w: tw, h: 16.0 }, &sub_st);
                0.0
            };
            let _ = alarm_w;

            let clip = |r: RectF| RectF { y: top, h: seen_h, ..r };
            hits.push(HitRegion { rect: clip(RectF { w: right_bound - row.x, ..row }), action: Action::Habit(HabitAction::Toggle(i)), drag: false });
            hits.push(HitRegion { rect: clip(yest), action: Action::Habit(HabitAction::ToggleYesterday(i)), drag: false });
            hits.push(HitRegion { rect: clip(skip_r), action: Action::Habit(HabitAction::SkipRow(i)), drag: false });
            hits.push(HitRegion { rect: clip(edit), action: Action::Habit(HabitAction::Select(i)), drag: false });
            hits.push(HitRegion { rect: clip(remove), action: Action::Habit(HabitAction::Remove(i)), drag: false });
        }
        if paused_count > 0 {
            let py = list.y + visible.len() as f32 * (ROW_H + GAP) - self.scroll;
            if py + 24.0 > list.y && py < list.y + list.h {
                let pr = RectF { y: py, h: 24.0, ..list };
                let label = if self.show_paused { tr("Hide paused") } else { tr("Show paused") };
                p.text(label, pr, &TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() });
                hits.push(HitRegion { rect: pr, action: Action::Habit(HabitAction::ToggleShowPaused), drag: false });
            }
        }
        p.pop_clip();
    }

    fn draw_detail(&mut self, p: &mut Painter, area: RectF, idx: usize, hits: &mut Vec<HitRegion>) {
        let Some(h) = self.items.get(idx) else {
            self.selected = None;
            return;
        };
        let theme = p.theme.clone();
        let head = RectF { h: 28.0, ..area };
        let back = RectF { w: 28.0, ..head };
        p.icon(GLYPH_BACK, back, 12.0, theme.text);
        hits.push(HitRegion { rect: back, action: Action::Habit(HabitAction::Back), drag: false });

        let saved_r = RectF { x: head.x + head.w - 82.0, y: head.y + 4.0, w: 48.0, h: 20.0 };
        p.round_rect(saved_r, 10.0, faint(theme.text, 0x10));
        p.text(tr("Saved"), saved_r, &TextStyle { size: 10.0, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        let title_r = RectF { x: head.x + 36.0, w: head.w - 122.0, ..head };
        if self.detail_field == DetailField::Title {
            p.round_rect(title_r, 6.0, faint(theme.text, 0x1E));
            self.field.draw(p, RectF { x: title_r.x + 6.0, w: title_r.w - 12.0, ..title_r }, tr("Habit name"), 13.0);
        } else {
            p.text(&h.name, title_r, &TextStyle { size: 14.0, weight: 700, color: theme.text, ..TextStyle::default() });
            hits.push(HitRegion { rect: title_r, action: Action::Habit(HabitAction::EditDetailTitle), drag: false });
        }
        let icon_btn = RectF { x: head.x + head.w - 28.0, w: 28.0, ..head };
        p.round_rect(icon_btn, 8.0, faint(theme.text, 0x14));
        p.icon(h.icon, icon_btn, 13.0, theme.accent);
        hits.push(HitRegion { rect: icon_btn, action: Action::Habit(HabitAction::CycleIcon), drag: false });

        // Scrollable single-column layout with clear section titles and full labels.
        let today = today_day(self.rollover_hour);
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
        let half_w = (cw - 6.0) / 2.0;
        let r1 = RectF { x: body.x, y, w: half_w, h: row_h };
        let r2 = RectF { x: body.x + half_w + 6.0, y, w: half_w, h: row_h };
        p.round_rect(r1, 7.0, faint(theme.text, 0x14));
        p.text(&format!("{}: {}", tr("Type"), h.type_label()), RectF { x: r1.x + 10.0, w: r1.w - 20.0, ..r1 }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
        push_hit(hits, r1, Action::Habit(HabitAction::CycleType));
        p.round_rect(r2, 7.0, faint(theme.text, 0x14));
        p.text(&format!("{}: {}", tr("Category"), h.category), RectF { x: r2.x + 10.0, w: r2.w - 20.0, ..r2 }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
        push_hit(hits, r2, Action::Habit(HabitAction::CycleCategory));
        y += row_h + 6.0;

        p.text(tr("Status"), RectF { x: body.x, y, w: cw, h: 14.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        y += 16.0;
        let cur_st = h.status_on(today);
        let statuses = [
            (tr("Planned"), TaskStatus::Planned),
            (tr("In progress"), TaskStatus::InProgress),
            (tr("Completed"), TaskStatus::Completed),
            (tr("Skipped"), TaskStatus::Skipped),
        ];
        let sw = (cw - 12.0) / 4.0;
        for (k, (lbl, st)) in statuses.into_iter().enumerate() {
            let r = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: row_h };
            let on = cur_st == st;
            p.round_rect(r, 7.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            p.text(lbl, r, &TextStyle { size: 11.0, weight: 600, color: if on { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, r, Action::Habit(HabitAction::SetTodayStatus(st)));
        }
        y += row_h + 6.0;

        p.text(tr("Actions"), RectF { x: body.x, y, w: cw, h: 14.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        y += 16.0;
        let skip_b = RectF { x: body.x, y, w: half_w, h: row_h };
        let paused_b = RectF { x: body.x + half_w + 6.0, y, w: half_w, h: row_h };
        let is_skip = h.skipped_on(today);
        p.round_rect(skip_b, 7.0, faint(if is_skip { AMBER } else { theme.text }, 0x1A));
        p.text(tr(if is_skip { "Skipped" } else { "Skip" }), skip_b, &TextStyle { size: 11.0, weight: 600, color: if is_skip { AMBER } else { theme.text }, align: Align::Center, ..TextStyle::default() });
        push_hit(hits, skip_b, Action::Habit(HabitAction::SkipToday));
        p.round_rect(paused_b, 7.0, faint(if h.paused { theme.accent } else { theme.text }, 0x1A));
        p.text(tr(if h.paused { "Resume habit" } else { "Pause habit" }), paused_b, &TextStyle { size: 11.0, weight: 600, color: if h.paused { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
        push_hit(hits, paused_b, Action::Habit(HabitAction::TogglePause));
        y += row_h + 12.0;

        // Section 2: Schedule
        p.text(tr("Schedule"), RectF { x: body.x, y, w: cw, h: sec_h }, &TextStyle { size: 11.5, weight: 700, color: theme.subtext, ..TextStyle::default() });
        y += sec_h + 4.0;
        p.text(tr("Frequency"), RectF { x: body.x, y, w: cw, h: 14.0 }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        y += 16.0;
        let freqs: [(&str, bool, HabitAction); 5] = [
            (tr("Daily"), matches!(h.frequency, Frequency::Daily), HabitAction::SetFrequency(Frequency::Daily)),
            (tr("Weekly"), matches!(h.frequency, Frequency::Weekly), HabitAction::SetFrequency(Frequency::Weekly)),
            (tr("Monthly"), matches!(h.frequency, Frequency::Monthly), HabitAction::SetFrequency(Frequency::Monthly)),
            (tr("Days"), matches!(h.frequency, Frequency::Days { .. }), HabitAction::SetFrequency(Frequency::Days { days: vec![0, 1, 2, 3, 4] })),
            (tr("Every N days"), matches!(h.frequency, Frequency::Interval { .. }), HabitAction::CycleFrequency),
        ];
        let fw = (cw - 16.0) / 5.0;
        for (k, (lbl, on, act)) in freqs.into_iter().enumerate() {
            let r = RectF { x: body.x + k as f32 * (fw + 4.0), y, w: fw, h: row_h };
            p.round_rect(r, 7.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            p.text(lbl, r, &TextStyle { size: 10.5, weight: 600, color: if on { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, r, Action::Habit(act));
        }
        y += row_h + 6.0;

        if matches!(h.frequency, Frequency::Monthly) {
            let md = h.effective_monthly_day();
            let mr = RectF { x: body.x, y, w: cw - 68.0, h: row_h };
            p.round_rect(mr, 7.0, faint(theme.text, 0x12));
            p.text(&format!("{}: {md}", tr("Monthly")), RectF { x: mr.x + 10.0, w: mr.w - 20.0, ..mr }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
            let minus = RectF { x: mr.x + mr.w + 4.0, y, w: 30.0, h: row_h };
            let plus = RectF { x: minus.x + 34.0, y, w: 30.0, h: row_h };
            p.round_rect(minus, 7.0, faint(theme.text, 0x18));
            p.text("-", minus, &TextStyle { size: 13.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, minus, Action::Habit(HabitAction::AdjustMonthlyDay(-1)));
            p.round_rect(plus, 7.0, faint(theme.text, 0x18));
            p.text("+", plus, &TextStyle { size: 13.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, plus, Action::Habit(HabitAction::AdjustMonthlyDay(1)));
            y += row_h + 6.0;
        } else if matches!(h.frequency, Frequency::Weekly) {
            const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
            let sel = h.effective_weekly_day();
            let dw = (cw - 18.0) / 7.0;
            for (wd, name) in NAMES.into_iter().enumerate() {
                let on = sel == wd as u8;
                let r = RectF { x: body.x + wd as f32 * (dw + 3.0), y, w: dw, h: 24.0 };
                p.round_rect(r, 6.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
                p.text(name, r, &TextStyle { size: 10.5, weight: 600, color: if on { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, r, Action::Habit(HabitAction::SetWeeklyDay(wd as u8)));
            }
            y += 30.0;
        } else if let Frequency::Days { days } = &h.frequency {
            const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
            let dw = (cw - 18.0) / 7.0;
            for (wd, name) in NAMES.into_iter().enumerate() {
                let on = days.contains(&(wd as u8));
                let r = RectF { x: body.x + wd as f32 * (dw + 3.0), y, w: dw, h: 24.0 };
                p.round_rect(r, 6.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
                p.text(name, r, &TextStyle { size: 10.5, weight: 600, color: if on { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, r, Action::Habit(HabitAction::ToggleDay(wd as u8)));
            }
            y += 30.0;
        } else if h.habit_type == HabitType::Measure {
            let gr = RectF { x: body.x, y, w: cw, h: row_h };
            p.round_rect(gr, 7.0, faint(theme.text, 0x14));
            p.text(&format!("{}: {}/day", tr("Goal"), h.target.max(1)), RectF { x: gr.x + 10.0, w: gr.w - 20.0, ..gr }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
            push_hit(hits, gr, Action::Habit(HabitAction::CycleTarget));
            y += row_h + 6.0;
        }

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
            let on = h.time_of_day == tod;
            p.round_rect(r, 7.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            p.text(lbl, r, &TextStyle { size: 11.0, weight: 600, color: if on { theme.accent } else { theme.text }, align: Align::Center, ..TextStyle::default() });
            push_hit(hits, r, Action::Habit(HabitAction::SetTimeOfDay(tod)));
        }
        y += row_h + 6.0;

        let sched_rows: [(&str, &str, Option<&str>, DetailField, TimeTarget, HabitAction, HabitAction, HabitAction); 3] = [
            (tr("Start time"), tr("Add start time"), h.start_time.as_deref(), DetailField::Start, TimeTarget::Start, HabitAction::EditStartTime, HabitAction::CycleStartTime, HabitAction::FlipStartAmPm),
            (tr("End time"), tr("Add end time"), h.end_time.as_deref(), DetailField::End, TimeTarget::End, HabitAction::EditEndTime, HabitAction::CycleEndTime, HabitAction::FlipEndAmPm),
            (tr("Break time"), tr("Add break time"), h.break_time.as_deref(), DetailField::Break, TimeTarget::Break, HabitAction::EditBreakTime, HabitAction::CycleBreakTime, HabitAction::FlipBreakAmPm),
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
                let shown = match val_opt {
                    Some(v) => format!("{label}: {}", fmt_12h(v)),
                    None => format!("{label}: {add_lbl}"),
                };
                p.text(&shown, RectF { x: r.x + 10.0, w: r.w - 20.0, ..r }, &TextStyle { size: 11.5, color: if has_val { theme.text } else { theme.subtext }, ..TextStyle::default() });
                push_hit(hits, r, Action::Habit(HabitAction::ToggleTimePicker(target)));
                let edit_b = RectF { x: r.x + r.w + 4.0, y, w: 26.0, h: row_h };
                p.round_rect(edit_b, 7.0, faint(theme.text, 0x14));
                p.icon(GLYPH_EDIT, edit_b, 10.5, theme.subtext);
                push_hit(hits, edit_b, Action::Habit(edit_act));
                if let Some(v) = val_opt {
                    let ap = RectF { x: edit_b.x + 30.0, y, w: 42.0, h: row_h };
                    let ap_lbl = parse_hhmm(v).map(|m| if m >= 12 * 60 { "PM" } else { "AM" }).unwrap_or("AM");
                    p.round_rect(ap, 7.0, faint(theme.accent, 0x22));
                    p.text(ap_lbl, ap, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                    push_hit(hits, ap, Action::Habit(flip_act));
                }
            }
            y += row_h + 6.0;
            if self.time_picker == Some(target) {
                let steps: [(&str, HabitAction); 5] = [
                    ("-1h", HabitAction::AdjustTime(target, -60)),
                    ("+1h", HabitAction::AdjustTime(target, 60)),
                    ("-5m", HabitAction::AdjustTime(target, -5)),
                    ("+5m", HabitAction::AdjustTime(target, 5)),
                    (tr("Clear"), HabitAction::ClearTime(target)),
                ];
                let sw = (cw - 16.0) / 5.0;
                for (k, (lbl, act)) in steps.into_iter().enumerate() {
                    let sr = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: 22.0 };
                    p.round_rect(sr, 6.0, faint(theme.accent, 0x1E));
                    p.text(lbl, sr, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                    push_hit(hits, sr, Action::Habit(act));
                }
                y += 26.0;
            }
        }
        if let Some(win) = duration_text(h.start_time.as_deref(), h.end_time.as_deref()) {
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
            push_hit(hits, cancel_r, Action::Habit(HabitAction::ClearAlarm));
        } else {
            let has_alarm = h.reminder.is_some();
            let right_btns = if has_alarm { 134.0 } else { 60.0 };
            let alarm_r = RectF { x: body.x, y, w: cw - right_btns, h: row_h };
            p.round_rect(alarm_r, 7.0, faint(theme.text, 0x14));
            let alarm_txt = match (h.reminder.as_deref(), h.alarm_paused) {
                (Some(v), true) => format!("{}: {} ({})", tr("Alarm"), fmt_12h(v), tr("Paused")),
                (Some(v), false) => format!("{}: {}", tr("Alarm"), fmt_12h(v)),
                (None, _) => format!("{}: {}", tr("Alarm"), tr("Add alarm")),
            };
            p.text(&alarm_txt, RectF { x: alarm_r.x + 10.0, w: alarm_r.w - 20.0, ..alarm_r }, &TextStyle { size: 11.5, color: if has_alarm && !h.alarm_paused { theme.text } else { theme.subtext }, ..TextStyle::default() });
            push_hit(hits, alarm_r, Action::Habit(HabitAction::ToggleTimePicker(TimeTarget::Alarm)));
            let edit_b = RectF { x: alarm_r.x + alarm_r.w + 4.0, y, w: 26.0, h: row_h };
            p.round_rect(edit_b, 7.0, faint(theme.text, 0x14));
            p.icon(GLYPH_EDIT, edit_b, 10.5, theme.subtext);
            push_hit(hits, edit_b, Action::Habit(HabitAction::EditAlarm));
            let play_b = RectF { x: edit_b.x + 30.0, y, w: 26.0, h: row_h };
            let active = has_alarm && !h.alarm_paused;
            p.round_rect(play_b, 7.0, faint(if active { theme.accent } else { theme.text }, if active { 0x22 } else { 0x14 }));
            p.icon(if active { '\u{E769}' } else { '\u{E768}' }, play_b, 10.5, if active { theme.accent } else { theme.text });
            push_hit(hits, play_b, Action::Habit(HabitAction::ToggleAlarmPause));
            if let Some(v) = h.reminder.as_deref() {
                let cancel_b = RectF { x: play_b.x + 30.0, y, w: 26.0, h: row_h };
                p.round_rect(cancel_b, 7.0, faint(theme.text, 0x14));
                p.icon(GLYPH_REMOVE, cancel_b, 10.5, theme.subtext);
                push_hit(hits, cancel_b, Action::Habit(HabitAction::ClearAlarm));
                let ap = RectF { x: cancel_b.x + 30.0, y, w: 40.0, h: row_h };
                let ap_lbl = parse_hhmm(v).map(|m| if m >= 12 * 60 { "PM" } else { "AM" }).unwrap_or("AM");
                p.round_rect(ap, 7.0, faint(theme.accent, 0x22));
                p.text(ap_lbl, ap, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, ap, Action::Habit(HabitAction::FlipAlarmAmPm));
            }
        }
        y += row_h + 6.0;
        if self.time_picker == Some(TimeTarget::Alarm) {
            let steps: [(&str, HabitAction); 5] = [
                ("-1h", HabitAction::AdjustTime(TimeTarget::Alarm, -60)),
                ("+1h", HabitAction::AdjustTime(TimeTarget::Alarm, 60)),
                ("-5m", HabitAction::AdjustTime(TimeTarget::Alarm, -5)),
                ("+5m", HabitAction::AdjustTime(TimeTarget::Alarm, 5)),
                (tr("Clear"), HabitAction::ClearTime(TimeTarget::Alarm)),
            ];
            let sw = (cw - 16.0) / 5.0;
            for (k, (lbl, act)) in steps.into_iter().enumerate() {
                let sr = RectF { x: body.x + k as f32 * (sw + 4.0), y, w: sw, h: 22.0 };
                p.round_rect(sr, 6.0, faint(theme.accent, 0x1E));
                p.text(lbl, sr, &TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
                push_hit(hits, sr, Action::Habit(act));
            }
            y += 26.0;
        }
        let snd_r = RectF { x: body.x, y, w: cw - 30.0, h: row_h };
        p.round_rect(snd_r, 7.0, faint(theme.text, 0x14));
        p.text(&format!("{}: {}", tr("Sound"), tr(h.alarm_sound.label())), RectF { x: snd_r.x + 10.0, w: snd_r.w - 20.0, ..snd_r }, &TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() });
        push_hit(hits, snd_r, Action::Habit(HabitAction::CycleAlarmSound));
        let tst_r = RectF { x: snd_r.x + snd_r.w + 4.0, y, w: 26.0, h: row_h };
        p.round_rect(tst_r, 7.0, faint(theme.accent, 0x1E));
        p.icon('\u{E768}', tst_r, 10.5, theme.accent);
        push_hit(hits, tst_r, Action::Habit(HabitAction::TestAlarmSound));
        y += row_h + 12.0;

        // Section 4: Checklist
        let done_c = h.checklist.iter().filter(|c| c.done).count();
        let chk_title = if h.checklist.is_empty() { tr("Checklist").into() } else { format!("{} ({done_c}/{})", tr("Checklist"), h.checklist.len()) };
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
        push_hit(hits, input_r, Action::Habit(HabitAction::Write));
        let add_r = RectF { x: input_r.x + input_r.w + 6.0, y, w: add_btn_w, h: row_h };
        p.round_rect(add_r, 7.0, faint(theme.accent, 0x24));
        p.text(tr("+ Checklist step"), add_r, &TextStyle { size: 11.0, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
        push_hit(hits, add_r, Action::Habit(HabitAction::AddChecklist));
        y += row_h + 6.0;

        for (ci, item) in h.checklist.iter().enumerate() {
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
                push_hit(hits, RectF { w: r.w - 50.0, ..r }, Action::Habit(HabitAction::ToggleChecklist(idx, ci)));
                push_hit(hits, edit_r, Action::Habit(HabitAction::EditChecklist(ci)));
                push_hit(hits, del_r, Action::Habit(HabitAction::RemoveChecklist(idx, ci)));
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
}

impl Panel for HabitPanel {
    fn id(&self) -> PanelId {
        PanelId::Habits
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.rollover_hour = ctx.cfg.habit.rollover_hour.min(6);
        self.tx = Some(ctx.tx.clone());
        if self.file.is_none() {
            self.load(data_dir().join("habits.json"));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.confirm_delete = None;
        self.scroll = 0.0;
        self.selected = None;
        self.items.clear();
        self.items.shrink_to_fit();
        self.file = None;
        self.tx = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if let Some(idx) = self.selected {
            self.draw_detail(p, area, idx, hits);
        } else {
            self.draw_list(p, area, hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Habit(a) = a else { return false };
        match a.clone() {
            HabitAction::Write => {
                self.detail_field = DetailField::Checklist;
                self.field.focus(ctx.hwnd);
            }
            HabitAction::EditDetailTitle => {
                if let Some(h) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Title;
                    self.field.text = h.name.clone();
                    self.field.focus(ctx.hwnd);
                }
            }
            HabitAction::EditStartTime => {
                if let Some(h) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Start;
                    self.field.text = h.start_time.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            HabitAction::EditEndTime => {
                if let Some(h) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::End;
                    self.field.text = h.end_time.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            HabitAction::EditBreakTime => {
                if let Some(h) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Break;
                    self.field.text = h.break_time.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            HabitAction::EditAlarm => {
                if let Some(h) = self.selected.and_then(|i| self.items.get(i)) {
                    self.detail_field = DetailField::Alarm;
                    self.field.text = h.reminder.as_deref().map(fmt_12h).unwrap_or_default();
                    self.field.focus(ctx.hwnd);
                }
            }
            HabitAction::ToggleAlarmPause => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if h.reminder.is_none() {
                        h.reminder = Some("08:00".into());
                        h.alarm_paused = false;
                    } else {
                        h.alarm_paused = !h.alarm_paused;
                    }
                    self.save();
                }
            }
            HabitAction::ClearAlarm => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.reminder = None;
                    h.alarm_paused = false;
                    self.detail_field = DetailField::Checklist;
                    self.time_picker = None;
                    self.field.text.clear();
                    self.field.release();
                    self.save();
                }
            }
            HabitAction::CycleAlarmSound => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.alarm_sound = h.alarm_sound.next();
                    self.save();
                }
            }
            HabitAction::TestAlarmSound => {
                if let Some(h) = self.selected.and_then(|i| self.items.get(i)) {
                    play_alarm_sound(h.alarm_sound);
                }
            }
            HabitAction::ToggleTimePicker(target) => {
                self.time_picker = if self.time_picker == Some(target) { None } else { Some(target) };
            }
            HabitAction::AdjustTime(target, delta) => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    match target {
                        TimeTarget::Start => adjust_time(&mut h.start_time, delta, "09:00"),
                        TimeTarget::End => adjust_time(&mut h.end_time, delta, h.start_time.as_deref().unwrap_or("09:30")),
                        TimeTarget::Break => adjust_time(&mut h.break_time, delta, "12:00"),
                        TimeTarget::Alarm => {
                            adjust_time(&mut h.reminder, delta, "08:00");
                            h.alarm_paused = false;
                        }
                    }
                    self.save();
                }
            }
            HabitAction::ClearTime(target) => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    match target {
                        TimeTarget::Start => h.start_time = None,
                        TimeTarget::End => h.end_time = None,
                        TimeTarget::Break => h.break_time = None,
                        TimeTarget::Alarm => {
                            h.reminder = None;
                            h.alarm_paused = false;
                        }
                    }
                    self.time_picker = None;
                    self.save();
                }
            }
            HabitAction::EditChecklist(ci) => {
                if let Some(item) = self.selected.and_then(|i| self.items.get(i)).and_then(|h| h.checklist.get(ci)) {
                    self.detail_field = DetailField::EditChecklist(ci);
                    self.field.text = item.text.clone();
                    self.field.focus(ctx.hwnd);
                }
            }
            HabitAction::Toggle(i) => {
                let today = today_day(self.rollover_hour);
                if let Some(h) = self.items.get_mut(i) {
                    if h.habit_type == HabitType::Measure {
                        h.log_measure(today);
                    } else {
                        h.toggle_day(today);
                    }
                    self.save();
                }
            }
            HabitAction::ToggleYesterday(i) => {
                let yest = today_day(self.rollover_hour) - 1;
                if let Some(h) = self.items.get_mut(i) {
                    if h.habit_type == HabitType::Measure {
                        h.log_measure(yest);
                    } else {
                        h.toggle_day(yest);
                    }
                    self.save();
                }
            }
            HabitAction::ToggleWeekDay(i, day) => {
                if let Some(h) = self.items.get_mut(i) {
                    if h.done_on(day) {
                        h.toggle_day(day);
                        h.toggle_skip(day);
                    } else if h.skipped_on(day) {
                        h.toggle_skip(day);
                    } else {
                        h.toggle_day(day);
                    }
                    self.save();
                }
            }
            HabitAction::Select(i) => {
                if i < self.items.len() {
                    self.confirm_delete = None;
                    self.detail_field = DetailField::Checklist;
                    self.scroll = 0.0;
                    self.selected = Some(i);
                }
            }
            HabitAction::Remove(i) => {
                let now = tick_ms();
                let armed = self.confirm_delete.is_some_and(|(di, at)| di == i && now.saturating_sub(at) <= CONFIRM_MS);
                if !armed {
                    self.confirm_delete = Some((i, now));
                } else if i < self.items.len() {
                    self.confirm_delete = None;
                    if self.selected == Some(i) {
                        self.selected = None;
                    }
                    self.items.remove(i);
                    self.save();
                }
            }
            HabitAction::ToggleVacation => {
                let all_paused = !self.items.is_empty() && self.items.iter().all(|h| h.paused);
                for h in &mut self.items {
                    h.paused = !all_paused;
                }
                self.save();
            }
            HabitAction::SkipMissed => {
                let today = today_day(self.rollover_hour);
                for h in &mut self.items {
                    if !h.paused {
                        for d in h.missed_days(today, 7) {
                            h.toggle_skip(d);
                        }
                    }
                }
                self.save();
            }
            HabitAction::SkipToday => {
                let today = today_day(self.rollover_hour);
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.toggle_skip(today);
                    self.save();
                }
            }
            HabitAction::SkipRow(i) => {
                let today = today_day(self.rollover_hour);
                if let Some(h) = self.items.get_mut(i) {
                    h.toggle_skip(today);
                    self.save();
                }
            }
            HabitAction::TogglePause => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.paused = !h.paused;
                    self.save();
                }
            }
            HabitAction::ToggleShowPaused => self.show_paused = !self.show_paused,
            HabitAction::Back => {
                self.detail_field = DetailField::Checklist;
                self.field.release();
                self.scroll = 0.0;
                self.selected = None;
            }
            HabitAction::SetFrequency(freq) => {
                let today = today_day(self.rollover_hour);
                let wd = (today + 3).rem_euclid(7) as u8;
                let md = crate::calendar::dates::Day::from_number(today).day;
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.frequency = freq.clone();
                    if matches!(freq, Frequency::Weekly) && h.weekly_day.is_none() {
                        h.weekly_day = Some(wd);
                    }
                    if matches!(freq, Frequency::Monthly) && h.monthly_day.is_none() {
                        h.monthly_day = Some(md);
                    }
                    self.save();
                }
            }
            HabitAction::AdjustMonthlyDay(delta) => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    let cur = i16::from(h.effective_monthly_day());
                    let next = ((cur - 1 + i16::from(delta)).rem_euclid(31) + 1) as u8;
                    h.monthly_day = Some(next);
                    self.save();
                }
            }
            HabitAction::SetWeeklyDay(wd) => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.weekly_day = Some(wd.min(6));
                    self.save();
                }
            }
            HabitAction::CycleType => {
                let typed = self.field.text.trim().to_string();
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if !typed.is_empty() && parse_hhmm(&typed).is_none() {
                        h.custom_type = Some(typed);
                        self.field.text.clear();
                    } else {
                        h.custom_type = None;
                        h.habit_type = h.habit_type.next();
                    }
                    self.save();
                }
            }
            HabitAction::CycleTarget => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.target = if h.target >= 10 { 1 } else { h.target + 1 };
                    self.save();
                }
            }
            HabitAction::ToggleDay(wd) => {
                if let Some(Frequency::Days { days }) = self.selected.and_then(|i| self.items.get_mut(i)).map(|h| &mut h.frequency) {
                    if let Some(pos) = days.iter().position(|&d| d == wd) {
                        if days.len() > 1 {
                            days.remove(pos);
                        }
                    } else {
                        days.push(wd);
                        days.sort_unstable();
                    }
                    self.save();
                }
            }
            HabitAction::CycleFrequency => {
                let typed = self.field.text.trim().to_string();
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Ok(n) = typed.parse::<u16>()
                        && (1..=365).contains(&n)
                    {
                        h.frequency = Frequency::Interval { every: n };
                        self.field.text.clear();
                    } else {
                        h.frequency = h.frequency.next_kind();
                    }
                    self.save();
                }
            }
            HabitAction::CycleIcon => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    let pos = ICONS.iter().position(|&c| c == h.icon).unwrap_or(0);
                    h.icon = ICONS[(pos + 1) % ICONS.len()];
                    self.save();
                }
            }
            HabitAction::CycleCategory => {
                let typed = self.field.text.trim().to_string();
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if !typed.is_empty() && parse_hhmm(&typed).is_none() {
                        h.category = typed;
                        self.field.text.clear();
                    } else {
                        let pos = CATEGORIES.iter().position(|&c| c == h.category).unwrap_or(0);
                        h.category = CATEGORIES[(pos + 1) % CATEGORIES.len()].into();
                    }
                    self.save();
                }
            }
            HabitAction::SetTimeOfDay(tod) => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.time_of_day = tod;
                    self.save();
                }
            }
            HabitAction::SetTodayStatus(st) => {
                let today = today_day(self.rollover_hour);
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.set_status_on(today, st);
                    self.save();
                }
            }
            HabitAction::CycleStartTime => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        h.start_time = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        h.start_time = next_time_slot(h.start_time.as_deref());
                        if h.start_time.is_none() {
                            h.end_time = None;
                        }
                    }
                    self.save();
                }
            }
            HabitAction::FlipStartAmPm => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.start_time = h.start_time.as_deref().and_then(flip_ampm).or_else(|| Some("09:00".into()));
                    self.save();
                }
            }
            HabitAction::CycleEndTime => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        h.end_time = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        let (s, e) = next_end_time(h.start_time.as_deref(), h.end_time.as_deref());
                        h.start_time = s;
                        h.end_time = e;
                    }
                    self.save();
                }
            }
            HabitAction::FlipEndAmPm => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.end_time = h.end_time.as_deref().and_then(flip_ampm).or_else(|| Some("09:30".into()));
                    self.save();
                }
            }
            HabitAction::CycleBreakTime => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        h.break_time = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        h.break_time = next_time_slot(h.break_time.as_deref());
                    }
                    self.save();
                }
            }
            HabitAction::FlipBreakAmPm => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.break_time = h.break_time.as_deref().and_then(flip_ampm).or_else(|| Some("12:00".into()));
                    self.save();
                }
            }
            HabitAction::ToggleReminder => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    if let Some(m) = parse_hhmm(&self.field.text) {
                        h.reminder = Some(fmt_hhmm(m));
                        self.field.text.clear();
                    } else {
                        h.reminder = next_time_slot(h.reminder.as_deref());
                    }
                    self.save();
                }
            }
            HabitAction::FlipAlarmAmPm => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.reminder = h.reminder.as_deref().and_then(flip_ampm).or_else(|| Some("08:00".into()));
                    self.save();
                }
            }
            HabitAction::ToggleChecklist(hi, ci) => {
                if let Some(item) = self.items.get_mut(hi).and_then(|h| h.checklist.get_mut(ci)) {
                    item.done = !item.done;
                    self.save();
                }
            }
            HabitAction::RemoveChecklist(hi, ci) => {
                if let Some(h) = self.items.get_mut(hi)
                    && ci < h.checklist.len()
                {
                    h.checklist.remove(ci);
                    self.save();
                }
            }
            HabitAction::AddChecklist => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    let n = h.checklist.len() + 1;
                    let text = self.field.text.trim();
                    let label = if text.is_empty() { format!("Step {n}") } else { text.to_string() };
                    h.checklist.push(ChecklistItem { text: label, done: false });
                    self.field.text.clear();
                    self.save();
                }
            }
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
                    if let Some(h) = self.items.get_mut(idx) {
                        match df {
                            DetailField::Title => {
                                if !trimmed.is_empty() {
                                    h.name = trimmed.to_string();
                                    self.save();
                                }
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Start => {
                                h.start_time = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| h.start_time.clone()) };
                                self.save();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::End => {
                                h.end_time = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| h.end_time.clone()) };
                                self.save();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Break => {
                                h.break_time = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| h.break_time.clone()) };
                                self.save();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Alarm => {
                                h.reminder = if trimmed.is_empty() { None } else { parse_hhmm(trimmed).map(fmt_hhmm).or_else(|| h.reminder.clone()) };
                                self.save();
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::EditChecklist(ci) => {
                                if !trimmed.is_empty()
                                    && let Some(item) = h.checklist.get_mut(ci)
                                {
                                    item.text = trimmed.to_string();
                                    self.save();
                                }
                                self.detail_field = DetailField::Checklist;
                                self.field.text.clear();
                                self.field.release();
                            }
                            DetailField::Checklist => {
                                if apply_detail_input(&text, &mut h.start_time, &mut h.end_time, &mut h.reminder, &mut h.checklist) {
                                    self.field.text.clear();
                                    self.save();
                                }
                            }
                        }
                    }
                } else if self.add(&text) {
                    self.field.text.clear();
                }
            }
            '\u{1b}' if self.selected.is_some() && self.detail_field != DetailField::Checklist => {
                self.detail_field = DetailField::Checklist;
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

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_habits() {
        let today = today_day(0);
        let mut p = HabitPanel::new();
        let mut h1 = Habit::new("Morning meditation", 3);
        h1.description = "10 min breathing".into();
        h1.category = "Health".into();
        h1.frequency = Frequency::TimeOfDay { part: super::super::TimeOfDay::Morning };
        h1.reminder = Some("07:30".into());
        h1.completions = vec![today - 4, today - 3, today - 2, today - 1, today];
        let mut h2 = Habit::new("Deep focus block", 2);
        h2.category = "Focus".into();
        h2.frequency = Frequency::Daily;
        h2.completions = vec![today - 2, today - 1];
        let mut h3 = Habit::new("Read 20 pages", 1);
        h3.category = "Learning".into();
        h3.frequency = Frequency::Days { days: vec![0, 2, 4] };
        p.items = vec![h1, h2, h3];
        crate::ui::painter::shot::tab(PanelId::Habits, |painter, area, hits| p.draw(painter, area, hits));
    }
}
