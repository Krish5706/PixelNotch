//! The Habit tab: daily/periodic habits with streaks, checklists, categories,
//! reminders and icons, kept in `data\habits.json`.

pub mod panel;

use serde::{Deserialize, Serialize};

use crate::calendar::dates::Day;
use crate::calendar::words::DAY_MIN;

pub const MOST: usize = 100;

/// Effective habit day number for `now_min` (local minutes since 1970)
/// taking `rollover_hour` (0..=12) into account.
pub fn effective_day(now_min: i64, rollover_hour: u8) -> i64 {
    (now_min - i64::from(rollover_hour.min(12)) * 60).div_euclid(DAY_MIN)
}

/// Preset Segoe Fluent Icons glyphs for habits.
pub const ICONS: [char; 6] = [
    '\u{E73E}', // Checkmark
    '\u{E945}', // Lightning / Energy
    '\u{EB51}', // Heart / Health
    '\u{E736}', // Book / Learn
    '\u{E823}', // Clock / Focus
    '\u{E706}', // Sun / Morning
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HabitType {
    #[default]
    Build,
    Quit,
    Measure,
}

impl HabitType {
    pub const ALL: [HabitType; 3] = [HabitType::Build, HabitType::Quit, HabitType::Measure];

    pub fn next(self) -> Self {
        match self {
            HabitType::Build => HabitType::Quit,
            HabitType::Quit => HabitType::Measure,
            HabitType::Measure => HabitType::Build,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HabitType::Build => "Build",
            HabitType::Quit => "Quit",
            HabitType::Measure => "Measure",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeOfDay {
    #[default]
    Anytime,
    Morning,
    Afternoon,
    Evening,
}

impl TimeOfDay {
    pub fn next(self) -> Self {
        match self {
            TimeOfDay::Anytime => TimeOfDay::Morning,
            TimeOfDay::Morning => TimeOfDay::Afternoon,
            TimeOfDay::Afternoon => TimeOfDay::Evening,
            TimeOfDay::Evening => TimeOfDay::Anytime,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TimeOfDay::Anytime => "Anytime",
            TimeOfDay::Morning => "Morning",
            TimeOfDay::Afternoon => "Afternoon",
            TimeOfDay::Evening => "Evening",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Frequency {
    #[default]
    Daily,
    Weekly,
    Monthly,
    /// Specific weekdays (0 = Mon .. 6 = Sun).
    Days { days: Vec<u8> },
    /// Every N days (>= 1).
    Interval { every: u16 },
    TimeOfDay { part: TimeOfDay },
}

impl Frequency {
    pub fn next_kind(&self) -> Self {
        match self {
            Frequency::Daily => Frequency::Weekly,
            Frequency::Weekly => Frequency::Monthly,
            Frequency::Monthly => Frequency::Days { days: vec![0, 1, 2, 3, 4] },
            Frequency::Days { .. } => Frequency::Interval { every: 2 },
            Frequency::Interval { .. } => Frequency::TimeOfDay { part: TimeOfDay::Morning },
            Frequency::TimeOfDay { .. } => Frequency::Daily,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Frequency::Daily => "Daily".into(),
            Frequency::Weekly => "Weekly".into(),
            Frequency::Monthly => "Monthly".into(),
            Frequency::Days { days } => {
                const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                let s: Vec<&str> = days.iter().filter_map(|&d| NAMES.get(d as usize).copied()).collect();
                if s.is_empty() { "Custom days".into() } else { s.join(", ") }
            }
            Frequency::Interval { every } => format!("Every {every}d"),
            Frequency::TimeOfDay { part } => part.label().into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub habit_type: HabitType,
    #[serde(default)]
    pub frequency: Frequency,
    #[serde(default)]
    pub reminder: Option<String>,
    #[serde(default)]
    pub checklist: Vec<ChecklistItem>,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_icon")]
    pub icon: char,
    /// Epoch day numbers (`Day::number()`) when completed.
    #[serde(default)]
    pub completions: Vec<i64>,
    /// Epoch day numbers explicitly skipped (pauses streak without resetting).
    #[serde(default)]
    pub skipped: Vec<i64>,
    /// Frozen from today's active list until resumed.
    #[serde(default)]
    pub paused: bool,
    pub added_ms: u64,
}

fn default_icon() -> char {
    ICONS[0]
}

impl Habit {
    pub fn new(name: impl Into<String>, added_ms: u64) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            habit_type: HabitType::Build,
            frequency: Frequency::Daily,
            reminder: None,
            checklist: Vec::new(),
            category: "General".into(),
            icon: default_icon(),
            completions: Vec::new(),
            skipped: Vec::new(),
            paused: false,
            added_ms,
        }
    }

    pub fn done_on(&self, day: i64) -> bool {
        self.completions.contains(&day)
    }

    pub fn skipped_on(&self, day: i64) -> bool {
        self.skipped.contains(&day)
    }

    pub fn toggle_day(&mut self, day: i64) {
        if let Some(pos) = self.completions.iter().position(|&d| d == day) {
            self.completions.remove(pos);
        } else {
            self.skipped.retain(|&d| d != day);
            self.completions.push(day);
            self.completions.sort_unstable();
            self.completions.dedup();
        }
    }

    pub fn toggle_skip(&mut self, day: i64) {
        if let Some(pos) = self.skipped.iter().position(|&d| d == day) {
            self.skipped.remove(pos);
        } else {
            self.completions.retain(|&d| d != day);
            self.skipped.push(day);
            self.skipped.sort_unstable();
            self.skipped.dedup();
        }
    }

    /// Consecutive completed scheduled days ending at `today` (or `today - 1`
    /// if `today` is still pending). Skipped and unscheduled days pause the
    /// streak without increasing or resetting it.
    pub fn streak(&self, today: i64) -> u32 {
        let mut cursor = if self.done_on(today) || self.skipped_on(today) || !self.due_on(today) {
            today
        } else {
            today - 1
        };
        let mut count = 0u32;
        for _ in 0..3650 {
            if self.done_on(cursor) {
                count += 1;
            } else if self.skipped_on(cursor) || !self.due_on(cursor) {
                // Paused or unscheduled day: keep walking without breaking.
            } else {
                break;
            }
            cursor -= 1;
        }
        count
    }

    /// Scheduled days in `(today - lookback)..today` that have neither a
    /// completion nor a skip (since the habit existed or first log).
    pub fn missed_days(&self, today: i64, lookback: i64) -> Vec<i64> {
        let floor = self.completions.first().copied().into_iter().chain(self.skipped.first().copied()).min().unwrap_or(today);
        let start = (today - lookback).max(floor);
        (start..today).filter(|&d| self.due_on(d) && !self.done_on(d) && !self.skipped_on(d)).collect()
    }

    /// Whether the habit is scheduled on `day` (epoch day number).
    pub fn due_on(&self, day: i64) -> bool {
        match &self.frequency {
            Frequency::Daily | Frequency::TimeOfDay { .. } => true,
            Frequency::Weekly => day.rem_euclid(7) == 0,
            Frequency::Monthly => Day::from_number(day).day == 1,
            Frequency::Days { days } => {
                // 1970-01-01 was a Thursday (weekday 3).
                let wd = (day + 3).rem_euclid(7) as u8;
                days.contains(&wd)
            }
            Frequency::Interval { every } => {
                let step = i64::from((*every).max(1));
                let anchor = self.completions.first().copied().unwrap_or(day);
                (day - anchor).rem_euclid(step) == 0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streak_counts_consecutive_days() {
        let mut h = Habit::new("Read", 1);
        assert_eq!(h.streak(100), 0);
        h.toggle_day(98);
        h.toggle_day(99);
        assert_eq!(h.streak(100), 2);
        h.toggle_day(100);
        assert_eq!(h.streak(100), 3);
        h.toggle_day(99);
        assert_eq!(h.streak(100), 1);
    }

    #[test]
    fn frequency_cycles_all_modes() {
        let mut f = Frequency::Daily;
        let mut seen = Vec::new();
        for _ in 0..6 {
            seen.push(f.summary());
            f = f.next_kind();
        }
        assert_eq!(f, Frequency::Daily);
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn skipped_and_unscheduled_days_preserve_streak() {
        let mut h = Habit::new("Gym", 1);
        // Monday (0), Wednesday (2), Friday (4)
        h.frequency = Frequency::Days { days: vec![0, 2, 4] };
        // Day 4 is Monday (1970-01-05): (4 + 3) % 7 == 0
        h.toggle_day(4);
        // Day 6 is Wednesday: skipped
        h.toggle_skip(6);
        // Day 8 is Friday: done
        h.toggle_day(8);
        assert_eq!(h.streak(8), 2);
        // Weekend (day 9, 10) does not break streak
        assert_eq!(h.streak(10), 2);
    }

    #[test]
    fn missed_scheduled_days_are_detected_and_reset_streak() {
        let mut h = Habit::new("Read", 1);
        h.toggle_day(10);
        // Day 11 missed, evaluating on day 12 -> streak resets to 0
        assert_eq!(h.missed_days(12, 7), vec![11]);
        assert_eq!(h.streak(12), 0);
    }

    #[test]
    fn rollover_hour_shifts_day_boundary() {
        let day_10_01am = 10 * DAY_MIN + 60;
        assert_eq!(effective_day(day_10_01am, 0), 10);
        assert_eq!(effective_day(day_10_01am, 3), 9);
    }
}
