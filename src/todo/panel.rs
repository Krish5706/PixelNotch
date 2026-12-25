//! The Todo tab: a line to write a task in, and the tasks under it. Done
//! ones fold away under "3 done".

use std::path::PathBuf;

use super::{MOST, TaskStatus, Todo, ordered, overdue, parse};
use crate::calendar::remind::{self, when_text};
use crate::clipboard::panel::now_unix_ms;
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

const WRITE_H: f32 = 32.0;
const GAP: f32 = 8.0;
const ROW_H: f32 = 28.0;
const ROW_GAP: f32 = 2.0;
const BOX_W: f32 = 30.0;
const REMOVE_W: f32 = 26.0;
const DUE_W: f32 = 150.0;
const WHEEL_STEP: f32 = 30.0;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const BAR_PLANNED: Rgba = Rgba(0x5E, 0xA8, 0xFF, 0xFF);
const BAR_PROGRESS: Rgba = Rgba(0xF5, 0xA6, 0x23, 0xFF);
const BAR_DONE: Rgba = Rgba(0x4C, 0xD9, 0x64, 0xC0);

const GLYPH_ADD: char = '\u{E710}';
const GLYPH_OPEN: char = '\u{E739}';
const GLYPH_PROGRESS: char = '\u{E768}';
const GLYPH_TICKED: char = '\u{E73A}';
const GLYPH_EDIT: char = '\u{E70F}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_FOLDED: char = '\u{E76C}';
const GLYPH_UNFOLDED: char = '\u{E70D}';

#[derive(Clone, Debug, PartialEq)]
pub enum TodoAction {
    /// Type a new one.
    Write,
    /// Cycle a task's status: Planned -> InProgress -> Completed -> Planned.
    Cycle(usize),
    /// Edit a task's text and due date in the inline field.
    Edit(usize),
    Remove(usize),
    /// Fold or unfold the done ones.
    ShowDone,
    ClearDone,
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
    show_done: bool,
    /// When false, renders standard checked/unchecked mode while preserving `status` in storage.
    statuses: bool,
    scroll: f32,
    /// The list as drawn last, to know what the wheel is over.
    list: RectF,
    over_list: bool,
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
        }
    }

    /// False when nothing was typed, or no more fit.
    fn add(&mut self, text: &str, now: i64) -> bool {
        let Some((text, due)) = parse(text, now).filter(|_| self.items.len() < MOST) else { return false };
        // The newest wins ties, also when added within the same millisecond.
        let added_ms = (now_unix_ms() as u64).max(self.items.iter().map(|t| t.added_ms + 1).max().unwrap_or(0));
        self.items.push(Todo { text, due, status: TaskStatus::Planned, added_ms });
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
            self.items.remove(i);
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
        // While typing, the day that is understood shows at the end; otherwise show Today X/Y when statuses is on.
        let when = parse(&self.field.text, now).and_then(|(_, due)| due).filter(|_| self.field.active()).map(|at| format!("{}  ·  Enter", when_text(at, now)));
        let pill = if self.statuses && !self.field.active() && !self.items.is_empty() {
            let done = self.items.iter().filter(|t| t.status.is_done()).count();
            Some(trf("Today {}/{}", &[&done, &self.items.len()]))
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
            };
            p.round_rect(RectF { x: row.x, y: row.y + 4.0, w: 3.0, h: row.h - 8.0 }, 1.5, bar_col);
        }
        let tick = RectF { x: row.x + if self.statuses { 4.0 } else { 0.0 }, w: BOX_W, ..row };
        let (glyph, color) = if self.statuses {
            match t.status {
                TaskStatus::Planned => (GLYPH_OPEN, theme.text),
                TaskStatus::InProgress => (GLYPH_PROGRESS, theme.accent),
                TaskStatus::Completed => (GLYPH_TICKED, theme.accent),
            }
        } else if done {
            (GLYPH_TICKED, theme.accent)
        } else {
            (GLYPH_OPEN, theme.text)
        };
        p.icon(glyph, tick, 14.0, color);
        let remove = RectF { x: row.x + row.w - REMOVE_W, w: REMOVE_W, ..row };
        p.icon(GLYPH_REMOVE, remove, 10.0, theme.subtext);
        let edit = RectF { x: remove.x - REMOVE_W, w: REMOVE_W, ..row };
        p.icon(GLYPH_EDIT, edit, 10.5, if self.editing == Some(i) { theme.accent } else { theme.subtext });
        let badge_left = if self.statuses {
            let status_label = match t.status {
                TaskStatus::Planned => tr("Planned"),
                TaskStatus::InProgress => tr("In progress"),
                TaskStatus::Completed => tr("Completed"),
            };
            let badge_st = TextStyle {
                size: 10.5,
                weight: 600,
                color: if t.status == TaskStatus::InProgress { theme.accent } else { theme.subtext },
                align: Align::Center,
                ..TextStyle::default()
            };
            let badge_w = p.text_width(status_label, &badge_st).ceil() + 14.0;
            let badge = RectF { x: edit.x - badge_w - 4.0, y: row.y + 5.0, w: badge_w, h: row.h - 10.0 };
            p.round_rect(badge, badge.h / 2.0, faint(if t.status == TaskStatus::InProgress { theme.accent } else { theme.text }, 0x18));
            p.text(status_label, badge, &badge_st);
            badge.x
        } else {
            edit.x
        };
        let late = overdue(t, now);
        let due = t.due.filter(|_| !done).map(|at| when_text(at, now));
        let due_st = TextStyle { size: 11.5, color: if late { DANGER } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
        let due_w = due.as_ref().map_or(0.0, |d| (p.text_width(d, &due_st).ceil() + 8.0).min(DUE_W));
        let text_x = tick.x + BOX_W + 4.0;
        let text_w = badge_left - text_x - due_w - 6.0;
        let st = TextStyle { size: 13.0, color: if done { theme.subtext } else { theme.text }, ..TextStyle::default() };
        p.text(&t.text, RectF { x: text_x, w: text_w, ..row }, &st);
        if let Some(d) = &due {
            p.text(d, RectF { x: badge_left - due_w - 4.0, w: due_w, ..row }, &due_st);
        }
        // The text and the box both cycle status; only the parts on view are clickable.
        let clip = |r: RectF| RectF { y: seen.y, h: seen.h, ..r };
        hits.push(HitRegion { rect: clip(RectF { w: edit.x - row.x, ..row }), action: Action::Todo(TodoAction::Cycle(i)), drag: false });
        hits.push(HitRegion { rect: clip(edit), action: Action::Todo(TodoAction::Edit(i)), drag: false });
        hits.push(HitRegion { rect: clip(remove), action: Action::Todo(TodoAction::Remove(i)), drag: false });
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
        if self.items.is_empty() {
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Nothing to do"), RectF { h: ROW_H, ..list }, &st);
            return;
        }
        if !self.statuses {
            let open = self.open_count();
            let done = self.items.len() - open;
            // The open tasks, the "done" line, and the done tasks while unfolded.
            let rows: Vec<Option<usize>> = (0..open).map(Some).chain((done > 0).then_some(None)).chain((open..self.items.len()).filter(|_| self.show_done).map(Some)).collect();
            let all = rows.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
            self.scroll = self.scroll.min(all - list.h).max(0.0);
            crate::ui::scroll::report(list, self.scroll, all, false, WHEEL_STEP);
            p.push_clip(list);
            for (k, what) in rows.iter().enumerate() {
                let row = RectF { y: list.y + k as f32 * (ROW_H + ROW_GAP) - self.scroll, h: ROW_H, ..list };
                if row.y + row.h <= list.y || row.y >= list.y + list.h {
                    continue;
                }
                let top = row.y.max(list.y);
                let seen = RectF { y: top, h: (row.y + row.h).min(list.y + list.h) - top, ..row };
                match what {
                    Some(i) => self.draw_task(p, row, seen, *i, now, hits),
                    None => self.draw_done_line(p, row, seen, hits),
                }
            }
            p.pop_clip();
            return;
        }
        #[derive(Clone, Copy)]
        enum RowKind {
            Head(&'static str, usize, bool),
            Task(usize),
        }
        let in_prog: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::InProgress).collect();
        let planned: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::Planned).collect();
        let completed: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].status == TaskStatus::Completed).collect();
        let mut rows: Vec<RowKind> = Vec::new();
        if !planned.is_empty() {
            rows.push(RowKind::Head(tr("Planned"), planned.len(), false));
            rows.extend(planned.into_iter().map(RowKind::Task));
        }
        if !in_prog.is_empty() {
            rows.push(RowKind::Head(tr("InProgress"), in_prog.len(), false));
            rows.extend(in_prog.into_iter().map(RowKind::Task));
        }
        if !completed.is_empty() {
            rows.push(RowKind::Head(tr("Completed"), completed.len(), true));
            rows.extend(completed.into_iter().map(RowKind::Task));
        }
        let all = rows.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
        self.scroll = self.scroll.min(all - list.h).max(0.0);
        crate::ui::scroll::report(list, self.scroll, all, false, WHEEL_STEP);
        p.push_clip(list);
        for (k, what) in rows.iter().enumerate() {
            let row = RectF { y: list.y + k as f32 * (ROW_H + ROW_GAP) - self.scroll, h: ROW_H, ..list };
            if row.y + row.h <= list.y || row.y >= list.y + list.h {
                continue;
            }
            let top = row.y.max(list.y);
            let seen = RectF { y: top, h: (row.y + row.h).min(list.y + list.h) - top, ..row };
            match *what {
                RowKind::Head(title, count, can_clear) => {
                    let st = TextStyle { size: 11.5, weight: 600, color: theme.subtext, ..TextStyle::default() };
                    p.text(&format!("{title}  {count}"), RectF { x: row.x + 4.0, w: row.w - 80.0, ..row }, &st);
                    if can_clear {
                        let b = RectF { x: row.x + row.w - 66.0, y: row.y + 4.0, w: 62.0, h: row.h - 8.0 };
                        p.round_rect(b, b.h / 2.0, faint(theme.text, 0x1C));
                        p.text(tr("Clear"), b, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                        hits.push(HitRegion { rect: RectF { y: seen.y.max(b.y), h: b.h.min(seen.h), ..b }, action: Action::Todo(TodoAction::ClearDone), drag: false });
                    }
                }
                RowKind::Task(i) => self.draw_task(p, row, seen, i, now, hits),
            }
        }
        p.pop_clip();
    }
}

impl Panel for TodoPanel {
    fn id(&self) -> PanelId {
        PanelId::Todo
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.statuses = ctx.cfg.todo.statuses;
        if self.file.is_none() {
            self.load(data_dir().join("todos.json"));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.editing = None;
        self.field.release();
        self.scroll = 0.0;
        self.items.clear();
        self.items.shrink_to_fit();
        self.file = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let now = remind::now();
        self.draw_write(p, RectF { h: WRITE_H, ..area }, now, hits);
        let list = RectF { y: area.y + WRITE_H + GAP, h: area.h - WRITE_H - GAP, ..area };
        self.draw_list(p, list, now, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Todo(a) = a else { return false };
        match a {
            TodoAction::Write => {
                self.editing = None;
                self.field.focus(ctx.hwnd);
            }
            TodoAction::Cycle(i) => self.cycle(*i),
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
            TodoAction::Remove(i) => self.remove(*i),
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
            '\u{1b}' if self.editing.is_some() => {
                self.editing = None;
                self.field.text.clear();
                self.field.release();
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
        t.items = (0..MOST).map(|i| Todo { text: i.to_string(), due: None, status: TaskStatus::Planned, added_ms: 0 }).collect();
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
            Todo { text: "Pay rent".into(), due: Some(now + 3 * DAY_MIN), status: TaskStatus::InProgress, added_ms: ms },
            Todo { text: "Call the dentist".into(), due: Some(now - 60), status: TaskStatus::Planned, added_ms: ms },
            Todo { text: "Buy a birthday present for Mira".into(), due: None, status: TaskStatus::Planned, added_ms: ms },
            Todo { text: "Water the plants".into(), due: None, status: TaskStatus::Completed, added_ms: ms },
            Todo { text: "Send the report".into(), due: None, status: TaskStatus::Completed, added_ms: ms },
        ]);
        crate::ui::painter::shot::tab(PanelId::Todo, |p, area, hits| t.draw(p, area, hits));
    }
}
