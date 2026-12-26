//! The Todo tab: tasks to tick off, some with a day ("pay rent friday"),
//! kept in `data\todos.json`.

pub mod panel;

use serde::{Deserialize, Serialize};

use crate::calendar::dates::Day;
use crate::calendar::words::{self, DAY_MIN};
use crate::habit::{AlarmSound, ChecklistItem, TimeOfDay};

/// The most tasks there are; more are not taken.
pub const MOST: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    #[default]
    Medium,
    High,
    Urgent,
}

impl TaskPriority {
    pub fn next(self) -> Self {
        match self {
            TaskPriority::Low => TaskPriority::Medium,
            TaskPriority::Medium => TaskPriority::High,
            TaskPriority::High => TaskPriority::Urgent,
            TaskPriority::Urgent => TaskPriority::Low,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TaskPriority::Low => "Low",
            TaskPriority::Medium => "Medium",
            TaskPriority::High => "High",
            TaskPriority::Urgent => "Urgent",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    InProgress,
    #[default]
    Planned,
    Completed,
    Skipped,
}

impl TaskStatus {
    pub fn next(self) -> Self {
        match self {
            TaskStatus::Planned => TaskStatus::InProgress,
            TaskStatus::InProgress => TaskStatus::Completed,
            TaskStatus::Completed | TaskStatus::Skipped => TaskStatus::Planned,
        }
    }

    pub fn is_done(self) -> bool {
        matches!(self, TaskStatus::Completed | TaskStatus::Skipped)
    }
}

#[derive(Deserialize)]
struct TodoWire {
    text: String,
    due: Option<i64>,
    #[serde(default)]
    status: Option<TaskStatus>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    priority: TaskPriority,
    #[serde(default = "default_category")]
    category: String,
    #[serde(default)]
    start_time: Option<String>,
    #[serde(default)]
    end_time: Option<String>,
    #[serde(default)]
    break_time: Option<String>,
    #[serde(default)]
    time_of_day: TimeOfDay,
    #[serde(default)]
    reminder: Option<String>,
    #[serde(default)]
    alarm_paused: bool,
    #[serde(default)]
    alarm_sound: AlarmSound,
    #[serde(default = "default_true")]
    overdue_alert: bool,
    #[serde(default)]
    checklist: Vec<ChecklistItem>,
    #[serde(default)]
    completed_at: Option<i64>,
    added_ms: u64,
}

fn default_category() -> String {
    "General".into()
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "TodoWire")]
pub struct Todo {
    pub text: String,
    /// Minutes of local time since 1970, as in the calendar's reminders.
    pub due: Option<i64>,
    pub status: TaskStatus,
    #[serde(default)]
    pub priority: TaskPriority,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub end_time: Option<String>,
    #[serde(default)]
    pub break_time: Option<String>,
    #[serde(default)]
    pub time_of_day: TimeOfDay,
    #[serde(default)]
    pub reminder: Option<String>,
    #[serde(default)]
    pub alarm_paused: bool,
    #[serde(default)]
    pub alarm_sound: AlarmSound,
    #[serde(default = "default_true")]
    pub overdue_alert: bool,
    #[serde(default)]
    pub checklist: Vec<ChecklistItem>,
    #[serde(default)]
    pub completed_at: Option<i64>,
    pub added_ms: u64,
}

impl From<TodoWire> for Todo {
    fn from(w: TodoWire) -> Self {
        let status = w.status.unwrap_or(if w.done { TaskStatus::Completed } else { TaskStatus::Planned });
        Self {
            text: w.text,
            due: w.due,
            status,
            priority: w.priority,
            category: w.category,
            start_time: w.start_time,
            end_time: w.end_time,
            break_time: w.break_time,
            time_of_day: w.time_of_day,
            reminder: w.reminder,
            alarm_paused: w.alarm_paused,
            alarm_sound: w.alarm_sound,
            overdue_alert: w.overdue_alert,
            checklist: w.checklist,
            completed_at: w.completed_at,
            added_ms: w.added_ms,
        }
    }
}

/// What to do and when; `None` when nothing is typed. A time that can't be
/// read, or is over, leaves the words as they are, without a day.
pub fn parse(text: &str, now: i64) -> Option<(String, Option<i64>)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let today = Day::from_number(now.div_euclid(DAY_MIN));
    Some(match words::read(text, today, now) {
        Ok((what, at)) => (what, Some(at)),
        Err(_) => (text.into(), None),
    })
}

/// Open tasks first (InProgress & Planned): those with a day by their time,
/// then the newest. Completed ones after, the newest first.
pub fn ordered(list: &[Todo]) -> Vec<Todo> {
    let mut out = list.to_vec();
    out.sort_by_key(|t| {
        let done = t.status.is_done();
        (done, t.status != TaskStatus::InProgress, done || t.due.is_none(), if done { 0 } else { t.due.unwrap_or(0) }, std::cmp::Reverse(t.added_ms))
    });
    out
}

/// Still open, and its time is over.
pub fn overdue(t: &Todo, now: i64) -> bool {
    !t.status.is_done() && t.overdue_alert && t.due.is_some_and(|d| d < now)
}

/// Consecutive days ending today (or yesterday) with at least one Completed task.
pub fn daily_streak(list: &[Todo], now: i64) -> u32 {
    let today = now.div_euclid(DAY_MIN);
    let has_done_on = |day: i64| {
        list.iter().any(|t| {
            t.status == TaskStatus::Completed
                && t.due.map_or_else(
                    || (t.added_ms as i64 / 60_000).div_euclid(DAY_MIN) == day,
                    |d| d.div_euclid(DAY_MIN) == day,
                )
        })
    };
    let mut cur = if has_done_on(today) {
        today
    } else if has_done_on(today - 1) {
        today - 1
    } else {
        return 0;
    };
    let mut streak = 0u32;
    while has_done_on(cur) {
        streak += 1;
        cur -= 1;
    }
    streak
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::words::Why;

    /// A Monday, 14:05.
    const TODAY: Day = Day { year: 2026, month: 12, day: 7 };

    fn now() -> i64 {
        TODAY.number() * DAY_MIN + 14 * 60 + 5
    }

    fn task(text: &str, due: Option<i64>, status: TaskStatus, added_ms: u64) -> Todo {
        Todo {
            text: text.into(),
            due,
            status,
            priority: TaskPriority::Medium,
            category: "General".into(),
            start_time: None,
            end_time: None,
            break_time: None,
            time_of_day: TimeOfDay::Anytime,
            reminder: None,
            alarm_paused: false,
            alarm_sound: AlarmSound::Default,
            overdue_alert: true,
            checklist: Vec::new(),
            completed_at: None,
            added_ms,
        }
    }

    #[test]
    fn a_task_with_a_day_gets_that_day() {
        let (what, due) = parse("pay rent friday", now()).unwrap();
        assert_eq!(what, "Pay rent");
        assert_eq!(due.map(|d| d.div_euclid(DAY_MIN) - TODAY.number()), Some(4));
    }

    #[test]
    fn a_task_without_a_time_has_no_date() {
        assert_eq!(parse("  buy milk ", now()), Some(("buy milk".into(), None)));
        assert_eq!(parse("   ", now()), None);
    }

    #[test]
    fn a_time_that_is_over_keeps_the_words_without_a_date() {
        let text = "report today 9am";
        assert_eq!(words::read(text, TODAY, now()), Err(Why::Past));
        assert_eq!(parse(text, now()), Some((text.into(), None)));
    }

    #[test]
    fn open_tasks_come_first_dated_by_day_then_the_newest() {
        let list = [
            task("done old", None, TaskStatus::Completed, 1),
            task("undated old", None, TaskStatus::Planned, 2),
            task("friday", Some(now() + 4 * DAY_MIN), TaskStatus::Planned, 3),
            task("done new", Some(now()), TaskStatus::Completed, 4),
            task("undated new", None, TaskStatus::Planned, 5),
            task("tomorrow", Some(now() + DAY_MIN), TaskStatus::Planned, 6),
        ];
        let names: Vec<String> = ordered(&list).into_iter().map(|t| t.text).collect();
        assert_eq!(names, ["tomorrow", "friday", "undated new", "undated old", "done new", "done old"]);
    }

    #[test]
    fn only_open_tasks_past_their_time_are_overdue() {
        assert!(overdue(&task("late", Some(now() - 1), TaskStatus::Planned, 0), now()));
        assert!(!overdue(&task("late but done", Some(now() - 1), TaskStatus::Completed, 0), now()));
        assert!(!overdue(&task("later", Some(now() + 1), TaskStatus::InProgress, 0), now()));
        assert!(!overdue(&task("whenever", None, TaskStatus::Planned, 0), now()));
    }
}
