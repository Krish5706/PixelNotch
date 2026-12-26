//! Weekly review summary computed purely from stored local data (tasks,
//! habits, and focus sessions) without inventing past values.

use std::path::Path;

use crate::calendar::words::DAY_MIN;
use crate::habit::Habit;
use crate::todo::{TaskStatus, Todo};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WeeklyStats {
    pub tasks_completed: usize,
    pub habit_done: usize,
    pub habit_due: usize,
    pub focus_minutes: u32,
}

impl WeeklyStats {
    pub fn habit_rate_pct(&self) -> u32 {
        if self.habit_due == 0 {
            0
        } else {
            ((self.habit_done * 100) / self.habit_due) as u32
        }
    }

    pub fn summary_line(&self) -> String {
        format!(
            "{} tasks · {}% habits ({}/{}) · {}m focus",
            self.tasks_completed,
            self.habit_rate_pct(),
            self.habit_done,
            self.habit_due,
            self.focus_minutes
        )
    }
}

/// Computes 7-day stats ending at `today_day` (`today_day - 6 ..= today_day`)
/// purely from stored records.
pub fn compute_pure(
    tasks: &[Todo],
    habits: &[Habit],
    focus_log: &[(i64, u32)],
    today_day: i64,
    rollover_hour: u8,
) -> WeeklyStats {
    let _ = rollover_hour;
    let start_day = today_day - 6;
    let start_min = start_day * DAY_MIN;
    let end_min = (today_day + 1) * DAY_MIN;

    let tasks_completed = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Completed)
        .filter(|t| t.completed_at.is_some_and(|m| m >= start_min && m < end_min))
        .count();

    let mut habit_done = 0usize;
    let mut habit_due = 0usize;
    for h in habits {
        if h.paused {
            continue;
        }
        for d in start_day..=today_day {
            if h.is_due(d) && !h.skipped_on(d) {
                habit_due += 1;
                if h.done_on(d) {
                    habit_done += 1;
                }
            }
        }
    }

    let focus_minutes: u32 = focus_log
        .iter()
        .filter(|(d, _)| *d >= start_day && *d <= today_day)
        .map(|(_, m)| *m)
        .sum();

    WeeklyStats { tasks_completed, habit_done, habit_due, focus_minutes }
}

/// Loads local `todos.json`, `habits.json`, and `focus_log.json` and computes weekly stats.
pub fn compute(dir: &Path, today_day: i64, rollover_hour: u8) -> WeeklyStats {
    let tasks = crate::kept::load::<Vec<Todo>>(&dir.join("todos.json"));
    let habits = crate::kept::load::<Vec<Habit>>(&dir.join("habits.json"));
    let focus_log = crate::kept::load::<Vec<(i64, u32)>>(&dir.join("focus_log.json"));
    compute_pure(&tasks, &habits, &focus_log, today_day, rollover_hour)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::habit::{AlarmSound, TimeOfDay};
    use crate::todo::TaskPriority;

    #[test]
    fn computes_weekly_stats_without_inventing_missing_history() {
        let mut t1 = Todo {
            text: "Done this week".into(),
            due: None,
            status: TaskStatus::Completed,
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
            completed_at: Some(10 * DAY_MIN + 600),
            added_ms: 0,
        };
        // Legacy completed task without `completed_at` is NOT invented into this week.
        let mut t2 = t1.clone();
        t2.completed_at = None;
        t1.text = "A".into();

        let mut h = Habit::new("Read", 1);
        h.toggle_day(8);
        h.toggle_day(10);

        let stats = compute_pure(&[t1, t2], &[h], &[(9, 25), (10, 50)], 10, 0);
        assert_eq!(stats.tasks_completed, 1);
        assert_eq!(stats.habit_done, 2);
        assert_eq!(stats.habit_due, 7);
        assert_eq!(stats.habit_rate_pct(), 28);
        assert_eq!(stats.focus_minutes, 75);
    }
}
