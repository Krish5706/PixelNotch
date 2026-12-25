//! The Habit tab: daily/periodic habits with streaks, checklists, categories,
//! reminders, frequencies and icons.

use std::path::PathBuf;

use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION;

use super::{
    ChecklistItem, Frequency, Habit, HabitType, ICONS, MOST, TimeOfDay, apply_detail_input, duration_text, effective_day, extract_time_meta, flip_ampm, fmt_12h, fmt_hhmm, local_hhmm,
    next_end_time, next_time_slot, parse_hhmm,
};
use crate::todo::TaskStatus;
use crate::calendar::remind;
use crate::clipboard::panel::{now_unix_ms, tick_ms};
use crate::config::{Rgba, data_dir};
use crate::events::AppEvent;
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

#[derive(Clone, Debug, PartialEq)]
pub enum HabitAction {
    Write,
    Toggle(usize),
    ToggleYesterday(usize),
    /// Cycle an earlier day in the last 7 days: Done -> Skipped -> Unmarked.
    ToggleWeekDay(usize, i64),
    Select(usize),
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
    ToggleDay(u8),
    CycleIcon,
    CycleCategory,
    CycleTimeOfDay,
    CycleTodayStatus,
    CycleStartTime,
    FlipStartAmPm,
    CycleEndTime,
    FlipEndAmPm,
    CycleBreakTime,
    FlipBreakAmPm,
    ToggleReminder,
    FlipAlarmAmPm,
    ToggleChecklist(usize, usize),
    RemoveChecklist(usize, usize),
    AddChecklist,
}

const CONFIRM_MS: u64 = 3000;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const CATEGORIES: [&str; 5] = ["General", "Health", "Focus", "Fitness", "Learning"];

#[derive(Default)]
pub struct HabitPanel {
    items: Vec<Habit>,
    file: Option<PathBuf>,
    field: Field,
    /// When `Some(i)`, shows the detail/editor view for habit `i`.
    selected: Option<usize>,
    /// Delete confirmation `(index, armed_at_ms)`.
    confirm_delete: Option<(usize, u64)>,
    show_paused: bool,
    rollover_hour: u8,
    scroll: f32,
    list: RectF,
    over_list: bool,
    last_alarm_min: i64,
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
        let vac_w = if self.items.is_empty() { 0.0 } else { 78.0 };
        let write = RectF { w: (area.w - vac_w - if vac_w > 0.0 { 6.0 } else { 0.0 }).max(120.0), h: HEAD_H, ..area };
        p.round_rect(write, write.h / 2.0, faint(theme.text, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_ADD, RectF { x: write.x + 10.0, w: 14.0, ..write }, 10.0, theme.accent);
        self.field.draw(p, RectF { x: write.x + 30.0, w: write.w - 40.0, ..write }, tr("Add a habit, e.g. Drink water"), 12.5);
        hits.push(HitRegion { rect: write, action: Action::Habit(HabitAction::Write), drag: false });
        if vac_w > 0.0 {
            let vac = RectF { x: write.x + write.w + 6.0, y: write.y, w: vac_w, h: HEAD_H };
            p.round_rect(vac, vac.h / 2.0, faint(if all_paused { theme.accent } else { theme.text }, 0x1A));
            p.text(tr(if all_paused { "Resume all" } else { "Vacation" }), vac, &TextStyle { size: 11.0, weight: 600, color: if all_paused { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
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
            p.icon(if done { GLYPH_TICKED } else { h.icon }, tick, 14.0, if done { theme.accent } else { theme.text });

            let armed = self.confirm_delete.is_some_and(|(di, at)| di == i && tick_ms().saturating_sub(at) <= CONFIRM_MS);
            let remove = RectF { x: row.x + row.w - 26.0, w: 26.0, ..row };
            p.icon(GLYPH_REMOVE, remove, 10.0, if armed { DANGER } else { theme.subtext });
            let edit = RectF { x: remove.x - 26.0, w: 26.0, ..row };
            p.icon(GLYPH_EDIT, edit, 11.0, theme.subtext);
            let skipped_today = h.skipped_on(today);
            let skip_r = RectF { x: edit.x - 36.0, y: row.y + 11.0, w: 32.0, h: 22.0 };
            p.round_rect(skip_r, 6.0, faint(if skipped_today { Rgba(0xF5, 0xA6, 0x23, 0xFF) } else { theme.text }, 0x18));
            p.text(tr("Skip"), skip_r, &TextStyle { size: 10.0, weight: 600, color: if skipped_today { Rgba(0xF5, 0xA6, 0x23, 0xFF) } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
            let yest_done = h.done_on(today - 1);
            let yest = RectF { x: skip_r.x - 38.0, y: row.y + 11.0, w: 34.0, h: 22.0 };
            p.round_rect(yest, 6.0, faint(if yest_done { theme.accent } else { theme.text }, 0x18));
            p.text(tr("Yest"), yest, &TextStyle { size: 10.0, weight: 600, color: if yest_done { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });

            let streak = h.streak(today);
            let st_today = h.status_on(today);
            let streak_text = if h.paused {
                trf("Paused · {}d", &[&streak])
            } else if st_today == TaskStatus::InProgress {
                if streak > 0 { format!("{} · {}d", tr("In progress"), streak) } else { tr("In progress").into() }
            } else if st_today == TaskStatus::Skipped {
                tr("Skipped").into()
            } else if h.habit_type == HabitType::Measure {
                format!("{}/{} · {}d", h.count_on(today), h.target.max(1), streak)
            } else if streak >= 30 {
                tr("30-Day").into()
            } else if streak >= 14 {
                tr("Steady").into()
            } else if streak >= 7 {
                tr("7-Day").into()
            } else if streak >= 3 {
                tr("Spark").into()
            } else if streak > 0 {
                trf("{}d streak", &[&streak])
            } else {
                h.frequency.summary()
            };
            let streak_st = TextStyle { size: 11.0, weight: 600, color: if streak > 0 && !h.paused { theme.accent } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
            let sw = p.text_width(&streak_text, &streak_st).ceil() + 8.0;
            p.text(&streak_text, RectF { x: yest.x - sw - 4.0, w: sw, ..row }, &streak_st);

            // 7-day dot strip when there is horizontal room (clickable to fix earlier days).
            let dots_w = 7.0 * 9.0;
            let dots_x = yest.x - sw - dots_w - 10.0;
            let show_dots = !h.paused && dots_x > row.x + 150.0;
            if show_dots {
                let cy = row.y + row.h / 2.0;
                for (d_idx, day) in ((today - 6)..=today).enumerate() {
                    let cx = dots_x + d_idx as f32 * 9.0 + 3.0;
                    if h.done_on(day) {
                        p.circle(cx, cy, 3.0, theme.accent);
                    } else if h.skipped_on(day) {
                        p.circle(cx, cy, 2.5, Rgba(0xF5, 0xA6, 0x23, 0xD0));
                    } else if !h.due_on(day) {
                        p.round_rect(RectF { x: cx - 2.5, y: cy - 0.75, w: 5.0, h: 1.5 }, 0.75, faint(theme.subtext, 0x60));
                    } else {
                        p.circle(cx, cy, 2.5, faint(theme.subtext, 0x50));
                    }
                    let dot_r = RectF { x: cx - 4.5, y: top, w: 9.0, h: seen_h };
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
            if let Some(rem) = &h.reminder {
                parts.push(format!("\u{E7F4} {}", fmt_12h(rem)));
            }
            let meta = parts.join(" · ");
            let sub_st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            p.text(&meta, RectF { x: tx, y: row.y + 23.0, w: tw, h: 16.0 }, &sub_st);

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

        let title_st = TextStyle { size: 14.0, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(&h.name, RectF { x: head.x + 32.0, w: head.w - 64.0, ..head }, &title_st);
        let icon_btn = RectF { x: head.x + head.w - 28.0, w: 28.0, ..head };
        p.round_rect(icon_btn, 8.0, faint(theme.text, 0x14));
        p.icon(h.icon, icon_btn, 13.0, theme.accent);
        hits.push(HitRegion { rect: icon_btn, action: Action::Habit(HabitAction::CycleIcon), drag: false });

        let today = today_day(self.rollover_hour);
        let best = h.best_streak(today);
        let streak = h.streak(today);
        let left_w = (area.w * 0.54).max(180.0);
        let right_x = area.x + left_w + GAP;
        let right_w = (area.x + area.w - right_x).max(110.0);
        let left_clip = RectF { x: area.x, y: head.y + head.h + GAP, w: left_w, h: (area.h - head.h - GAP).max(40.0) };
        self.list = left_clip;

        let today_label = match h.status_on(today) {
            TaskStatus::Planned => tr("Planned"),
            TaskStatus::InProgress => tr("In progress"),
            TaskStatus::Completed => tr("Completed"),
            TaskStatus::Skipped => tr("Skipped"),
        };
        let mut chips: Vec<(&str, String, HabitAction)> = vec![
            (tr("Type"), h.type_label().into(), HabitAction::CycleType),
            (tr("Category"), h.category.clone(), HabitAction::CycleCategory),
            (tr("Freq"), h.frequency.summary(), HabitAction::CycleFrequency),
            (tr("Time"), tr(h.time_of_day.label()).into(), HabitAction::CycleTimeOfDay),
            (tr("Today"), today_label.into(), HabitAction::CycleTodayStatus),
            (tr("Status"), tr(if h.paused { "Resume" } else { "Pause" }).into(), HabitAction::TogglePause),
        ];
        if h.habit_type == HabitType::Measure {
            chips.push((tr("Goal"), format!("{}/day", h.target.max(1)), HabitAction::CycleTarget));
        }
        let time_rows: [(&str, Option<&str>, HabitAction, HabitAction); 4] = [
            (tr("Start"), h.start_time.as_deref(), HabitAction::CycleStartTime, HabitAction::FlipStartAmPm),
            (tr("End"), h.end_time.as_deref(), HabitAction::CycleEndTime, HabitAction::FlipEndAmPm),
            (tr("Break"), h.break_time.as_deref(), HabitAction::CycleBreakTime, HabitAction::FlipBreakAmPm),
            (tr("Alarm"), h.reminder.as_deref(), HabitAction::ToggleReminder, HabitAction::FlipAlarmAmPm),
        ];
        let chip_rows = chips.len().div_ceil(2);
        let days_h = if matches!(h.frequency, Frequency::Days { .. }) { 22.0 } else { 0.0 };
        let total_left_h = chip_rows as f32 * 25.0 + 4.0 + time_rows.len() as f32 * 25.0 + days_h + 22.0;
        self.scroll = self.scroll.min(total_left_h - left_clip.h).max(0.0);
        crate::ui::scroll::report(left_clip, self.scroll, total_left_h, false, WHEEL_STEP);

        p.push_clip(left_clip);
        let mut cy = left_clip.y - self.scroll;
        let cw = (left_w - GAP) / 2.0;
        for (k, (label, val, act)) in chips.into_iter().enumerate() {
            let r = RectF { x: area.x + (k % 2) as f32 * (cw + GAP), y: cy + (k / 2) as f32 * 25.0, w: cw, h: 22.0 };
            if r.y + r.h > left_clip.y && r.y < left_clip.y + left_clip.h {
                p.round_rect(r, 7.0, faint(theme.text, 0x14));
                let txt = format!("{label}: {val}");
                p.text(&txt, RectF { x: r.x + 8.0, w: r.w - 16.0, ..r }, &TextStyle { size: 11.0, color: theme.text, ..TextStyle::default() });
                let top = r.y.max(left_clip.y);
                hits.push(HitRegion { rect: RectF { y: top, h: (r.y + r.h).min(left_clip.y + left_clip.h) - top, ..r }, action: Action::Habit(act), drag: false });
            }
        }
        cy += chip_rows as f32 * 25.0 + 4.0;
        for (label, val_opt, act, flip_act) in time_rows {
            let r = RectF { x: area.x, y: cy, w: left_w - 42.0, h: 22.0 };
            let ap = RectF { x: r.x + r.w + 4.0, y: cy, w: 38.0, h: 22.0 };
            if r.y + r.h > left_clip.y && r.y < left_clip.y + left_clip.h {
                let top = r.y.max(left_clip.y);
                let seen_h = (r.y + r.h).min(left_clip.y + left_clip.h) - top;
                p.round_rect(r, 7.0, faint(theme.text, 0x14));
                let shown = val_opt.map(fmt_12h).unwrap_or_else(|| tr("Off").into());
                p.text(&format!("{label}: {shown}"), RectF { x: r.x + 8.0, w: r.w - 14.0, ..r }, &TextStyle { size: 11.0, color: theme.text, ..TextStyle::default() });
                hits.push(HitRegion { rect: RectF { y: top, h: seen_h, ..r }, action: Action::Habit(act), drag: false });
                let ap_lbl = val_opt.and_then(|v| parse_hhmm(v)).map(|m| if m >= 12 * 60 { "PM" } else { "AM" }).unwrap_or("AM/PM");
                p.round_rect(ap, 7.0, faint(if val_opt.is_some() { theme.accent } else { theme.text }, 0x18));
                p.text(ap_lbl, ap, &TextStyle { size: 10.0, weight: 600, color: if val_opt.is_some() { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
                hits.push(HitRegion { rect: RectF { y: top, h: seen_h, ..ap }, action: Action::Habit(flip_act), drag: false });
            }
            cy += 25.0;
        }
        if let Frequency::Days { days } = &h.frequency {
            const NAMES: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
            if cy + 19.0 > left_clip.y && cy < left_clip.y + left_clip.h {
                let top = cy.max(left_clip.y);
                let seen_h = (cy + 19.0).min(left_clip.y + left_clip.h) - top;
                for (wd, name) in NAMES.into_iter().enumerate() {
                    let on = days.contains(&(wd as u8));
                    let r = RectF { x: area.x + wd as f32 * 25.0, y: cy, w: 22.0, h: 19.0 };
                    p.round_rect(r, 5.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
                    p.text(name, r, &TextStyle { size: 10.0, weight: 600, color: if on { theme.accent } else { theme.subtext }, align: Align::Center, ..TextStyle::default() });
                    hits.push(HitRegion { rect: RectF { y: top, h: seen_h, ..r }, action: Action::Habit(HabitAction::ToggleDay(wd as u8)), drag: false });
                }
            }
            cy += 22.0;
        }
        let dur = duration_text(h.start_time.as_deref(), h.end_time.as_deref());
        let desc = match dur {
            Some(w) => format!("{w} · {streak}d (Best {best}d)"),
            None => format!("Streak {streak}d · Best {best}d"),
        };
        if cy + 16.0 > left_clip.y && cy < left_clip.y + left_clip.h {
            p.text(&desc, RectF { x: area.x, y: cy, w: left_w, h: 16.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.subtext, ..TextStyle::default() });
        }
        p.pop_clip();

        // Right column: Custom input + Checklist (always visible & clickable inside area).
        let mut ry = head.y + head.h + GAP;
        let done_c = h.checklist.iter().filter(|c| c.done).count();
        p.text(&format!("Checklist ({done_c}/{})", h.checklist.len()), RectF { x: right_x, y: ry, w: right_w, h: 16.0 }, &TextStyle { size: 11.5, weight: 600, color: theme.subtext, ..TextStyle::default() });
        ry += 18.0;
        let input_r = RectF { x: right_x, y: ry, w: right_w, h: 22.0 };
        p.round_rect(input_r, 6.0, faint(theme.text, if self.field.active() { 0x28 } else { 0x16 }));
        self.field.draw(p, RectF { x: input_r.x + 8.0, w: input_r.w - 16.0, ..input_r }, tr("Step or 09:00-09:30 / 08:00"), 11.0);
        hits.push(HitRegion { rect: input_r, action: Action::Habit(HabitAction::Write), drag: false });
        ry += 26.0;
        let max_y = area.y + area.h - 26.0;
        for (ci, item) in h.checklist.iter().enumerate() {
            if ry + CHECK_H > max_y {
                break;
            }
            let r = RectF { x: right_x, y: ry, w: right_w, h: CHECK_H };
            p.round_rect(r, 6.0, faint(theme.text, 0x0E));
            p.icon(if item.done { GLYPH_TICKED } else { GLYPH_OPEN }, RectF { w: 22.0, ..r }, 12.0, if item.done { theme.accent } else { theme.text });
            let del_r = RectF { x: r.x + r.w - 22.0, w: 22.0, ..r };
            p.icon(GLYPH_REMOVE, del_r, 9.5, theme.subtext);
            p.text(&item.text, RectF { x: r.x + 22.0, w: (r.w - 44.0).max(20.0), ..r }, &TextStyle { size: 11.5, color: if item.done { theme.subtext } else { theme.text }, ..TextStyle::default() });
            hits.push(HitRegion { rect: RectF { w: r.w - 22.0, ..r }, action: Action::Habit(HabitAction::ToggleChecklist(idx, ci)), drag: false });
            hits.push(HitRegion { rect: del_r, action: Action::Habit(HabitAction::RemoveChecklist(idx, ci)), drag: false });
            ry += CHECK_H + 3.0;
        }
        let add_r = RectF { x: right_x, y: ry.min(max_y), w: right_w, h: 22.0 };
        p.round_rect(add_r, 7.0, faint(theme.accent, 0x24));
        p.text(tr("+ Checklist step"), add_r, &TextStyle { size: 11.0, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: add_r, action: Action::Habit(HabitAction::AddChecklist), drag: false });
    }
}

impl Panel for HabitPanel {
    fn id(&self) -> PanelId {
        PanelId::Habits
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.rollover_hour = ctx.cfg.habit.rollover_hour;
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
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let now = remind::now();
        if self.last_alarm_min != now {
            let hhmm = local_hhmm(now);
            let due = self.items.iter().any(|h| !h.paused && h.reminder.as_deref() == Some(hhmm.as_str()));
            self.last_alarm_min = now;
            if due {
                unsafe { let _ = MessageBeep(MB_ICONINFORMATION); }
            }
        }
        if let Some(idx) = self.selected {
            self.draw_detail(p, area, idx, hits);
        } else {
            self.draw_list(p, area, hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Habit(a) = a else { return false };
        match *a {
            HabitAction::Write => self.field.focus(ctx.hwnd),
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
                self.scroll = 0.0;
                self.selected = None;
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
            HabitAction::CycleTimeOfDay => {
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    h.time_of_day = h.time_of_day.next();
                    self.save();
                }
            }
            HabitAction::CycleTodayStatus => {
                let today = today_day(self.rollover_hour);
                if let Some(h) = self.selected.and_then(|i| self.items.get_mut(i)) {
                    let next = match h.status_on(today) {
                        TaskStatus::Planned => TaskStatus::InProgress,
                        TaskStatus::InProgress => TaskStatus::Completed,
                        TaskStatus::Completed => TaskStatus::Skipped,
                        TaskStatus::Skipped => TaskStatus::Planned,
                    };
                    h.set_status_on(today, next);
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
                    if let Some(h) = self.items.get_mut(idx)
                        && apply_detail_input(&text, &mut h.start_time, &mut h.end_time, &mut h.reminder, &mut h.checklist)
                    {
                        self.field.text.clear();
                        self.save();
                    }
                } else if self.add(&text) {
                    self.field.text.clear();
                }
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
