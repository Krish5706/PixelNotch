//! The Habit tab: daily/periodic habits with streaks, checklists, categories,
//! reminders and icons, kept in `data\habits.json`.

pub mod panel;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::calendar::dates::Day;
use crate::calendar::words::DAY_MIN;
use crate::i18n::tr;

pub const MOST: usize = 100;

/// Effective habit day number for `now_min` (local minutes since 1970)
/// taking `rollover_hour` (0..=6) into account.
pub fn effective_day(now_min: i64, rollover_hour: u8) -> i64 {
    (now_min - i64::from(rollover_hour.min(6)) * 60).div_euclid(DAY_MIN)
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
pub enum AlarmSound {
    #[default]
    Default,
    Chime,
    Alert,
    Gentle,
    Silent,
}

impl AlarmSound {
    pub fn next(self) -> Self {
        match self {
            AlarmSound::Default => AlarmSound::Chime,
            AlarmSound::Chime => AlarmSound::Alert,
            AlarmSound::Alert => AlarmSound::Gentle,
            AlarmSound::Gentle => AlarmSound::Silent,
            AlarmSound::Silent => AlarmSound::Default,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AlarmSound::Default => "Default",
            AlarmSound::Chime => "Chime",
            AlarmSound::Alert => "Alert",
            AlarmSound::Gentle => "Gentle",
            AlarmSound::Silent => "Silent",
        }
    }
}

/// Returns the Windows Media `.wav` filename for an `AlarmSound`, if not silent.
pub fn alarm_media_filename(sound: AlarmSound) -> Option<&'static str> {
    match sound {
        AlarmSound::Default => Some("Alarm01.wav"),
        AlarmSound::Chime => Some("chimes.wav"),
        AlarmSound::Alert => Some("Alarm02.wav"),
        AlarmSound::Gentle => Some("Alarm05.wav"),
        AlarmSound::Silent => None,
    }
}

/// Plays a built-in Windows Media alarm `.wav` (`%WINDIR%\Media\...`) asynchronously,
/// falling back to the system sound alias / `MessageBeep` if the file is unavailable.
pub fn play_alarm_sound(sound: AlarmSound) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION;
    use windows::core::{HSTRING, PCWSTR, w};
    let Some(file) = alarm_media_filename(sound) else { return };
    let windir = std::env::var_os("WINDIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let path = windir.join("Media").join(file);
    let played = if path.is_file() {
        let wide = HSTRING::from(path.to_string_lossy().as_ref());
        unsafe { PlaySoundW(PCWSTR(wide.as_ptr()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT).as_bool() }
    } else {
        false
    };
    if played {
        return;
    }
    let alias = match sound {
        AlarmSound::Default => w!("SystemNotification"),
        AlarmSound::Chime => w!("SystemAsterisk"),
        AlarmSound::Alert => w!("SystemExclamation"),
        AlarmSound::Gentle => w!("SystemQuestion"),
        AlarmSound::Silent => return,
    };
    unsafe {
        if !PlaySoundW(alias, None, SND_ALIAS | SND_ASYNC).as_bool() {
            let _ = MessageBeep(MB_ICONINFORMATION);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimeTarget {
    Start,
    End,
    Break,
    Alarm,
}

/// Steps `slot` by `delta_min` minutes (initializing to `default` if unset).
pub fn adjust_time(slot: &mut Option<String>, delta_min: i32, default: &str) {
    let base = slot.as_deref().and_then(parse_hhmm).or_else(|| parse_hhmm(default)).unwrap_or(9 * 60);
    *slot = Some(fmt_hhmm(base + delta_min));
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
    pub start_time: Option<String>,
    #[serde(default)]
    pub end_time: Option<String>,
    #[serde(default)]
    pub break_time: Option<String>,
    #[serde(default)]
    pub time_of_day: TimeOfDay,
    #[serde(default)]
    pub custom_type: Option<String>,
    #[serde(default)]
    pub reminder: Option<String>,
    #[serde(default)]
    pub alarm_paused: bool,
    #[serde(default)]
    pub alarm_sound: AlarmSound,
    #[serde(default)]
    pub checklist: Vec<ChecklistItem>,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_icon")]
    pub icon: char,
    /// Target count per day for `HabitType::Measure` (default 1).
    #[serde(default = "default_target")]
    pub target: u16,
    /// Per-day progress counts for `HabitType::Measure`.
    #[serde(default)]
    pub counts: BTreeMap<i64, u16>,
    /// Epoch day numbers (`Day::number()`) when completed.
    #[serde(default)]
    pub completions: Vec<i64>,
    /// Epoch day numbers explicitly skipped (pauses streak without resetting).
    #[serde(default)]
    pub skipped: Vec<i64>,
    /// Frozen from today's active list until resumed.
    #[serde(default)]
    pub paused: bool,
    /// Optional per-day status override (`Planned`, `InProgress`, `Completed`, `Skipped`).
    #[serde(default)]
    pub today_status: BTreeMap<i64, crate::todo::TaskStatus>,
    /// Weekday (0=Mon..=6=Sun) for `Frequency::Weekly` (defaults to creation weekday).
    #[serde(default)]
    pub weekly_day: Option<u8>,
    /// Day of month (1..=31) for `Frequency::Monthly` (defaults to creation day or 1).
    #[serde(default)]
    pub monthly_day: Option<u8>,
    /// Epoch day number when the habit was created (for counting initial missed days).
    #[serde(default)]
    pub created_day: Option<i64>,
    pub added_ms: u64,
}

fn default_icon() -> char {
    ICONS[0]
}

fn default_target() -> u16 {
    1
}

/// Parses `"HH:MM"`, `"H:MM am/pm"`, or `"Ham/pm"` into minutes since midnight (`0..1440`).
pub fn parse_hhmm(s: &str) -> Option<i32> {
    let raw = s.trim().to_ascii_lowercase();
    let (core, ampm) = if let Some(rest) = raw.strip_suffix("am") {
        (rest.trim(), Some(false))
    } else if let Some(rest) = raw.strip_suffix("pm") {
        (rest.trim(), Some(true))
    } else {
        (raw.as_str(), None)
    };
    let (h, m): (i32, i32) = if let Some((hs, ms)) = core.split_once(':') {
        (hs.parse().ok()?, ms.parse().ok()?)
    } else if ampm.is_some() {
        (core.parse().ok()?, 0)
    } else {
        return None;
    };
    if !(0..60).contains(&m) {
        return None;
    }
    let h24 = match ampm {
        Some(is_pm) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            match (h, is_pm) {
                (12, false) => 0,
                (12, true) => 12,
                (n, true) => n + 12,
                (n, false) => n,
            }
        }
        None => {
            if !(0..24).contains(&h) {
                return None;
            }
            h
        }
    };
    Some(h24 * 60 + m)
}

/// Formats minutes since midnight (`0..1440`) as `"HH:MM"`.
pub fn fmt_hhmm(mins: i32) -> String {
    let m = mins.rem_euclid(24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// Formats `"HH:MM"` as `"h:mm AM/PM"`.
pub fn fmt_12h(s: &str) -> String {
    let Some(m) = parse_hhmm(s) else { return s.to_string() };
    let h24 = m / 60;
    let min = m % 60;
    let suffix = if h24 >= 12 { "PM" } else { "AM" };
    let h12 = match h24 % 12 {
        0 => 12,
        n => n,
    };
    format!("{h12}:{min:02} {suffix}")
}

/// Flips `"HH:MM"` between AM and PM (`+12h` mod `24h`).
pub fn flip_ampm(s: &str) -> Option<String> {
    parse_hhmm(s).map(|m| fmt_hhmm(m + 12 * 60))
}

/// Adds `delta` minutes to an `"HH:MM"` string.
pub fn add_minutes(s: &str, delta: i32) -> Option<String> {
    parse_hhmm(s).map(|m| fmt_hhmm(m + delta))
}

/// Cycles a time slot (`Off -> 07:00 -> 08:00 -> 09:00 -> 12:00 -> 14:00 -> 18:00 -> 20:00 -> 21:00 -> Off`).
pub fn next_time_slot(cur: Option<&str>) -> Option<String> {
    const SLOTS: [&str; 8] = ["07:00", "08:00", "09:00", "12:00", "14:00", "18:00", "20:00", "21:00"];
    match cur {
        None => Some(SLOTS[0].into()),
        Some(v) => {
            let idx = SLOTS.iter().position(|&s| s == v);
            match idx {
                Some(i) if i + 1 < SLOTS.len() => Some(SLOTS[i + 1].into()),
                Some(_) => None,
                None => Some(SLOTS[0].into()),
            }
        }
    }
}

/// Cycles duration from `start_time` (`15m -> 30m -> 45m -> 1h -> 1h 30m -> Off`).
pub fn next_end_time(start: Option<&str>, end: Option<&str>) -> (Option<String>, Option<String>) {
    let s = start.unwrap_or("09:00").to_string();
    let cur_dur = parse_hhmm(&s).zip(end.and_then(parse_hhmm)).map(|(a, b)| if b > a { b - a } else { b + 1440 - a });
    let next_dur = match cur_dur {
        None => Some(15),
        Some(d) if d < 30 => Some(30),
        Some(d) if d < 45 => Some(45),
        Some(d) if d < 60 => Some(60),
        Some(d) if d < 90 => Some(90),
        Some(_) => None,
    };
    (Some(s.clone()), next_dur.and_then(|d| add_minutes(&s, d)))
}

/// Human-readable `"9:00 AM–9:30 AM (30m)"` window when start/end are set.
pub fn duration_text(start: Option<&str>, end: Option<&str>) -> Option<String> {
    match (start, end) {
        (Some(s), Some(e)) => {
            let (a, b) = (parse_hhmm(s)?, parse_hhmm(e)?);
            let mins = if b > a { b - a } else { b + 1440 - a };
            let dur = if mins >= 60 && mins % 60 == 0 {
                format!("{}h", mins / 60)
            } else if mins >= 60 {
                format!("{}h {}m", mins / 60, mins % 60)
            } else {
                format!("{mins}m")
            };
            Some(format!("{}–{} ({dur})", fmt_12h(s), fmt_12h(e)))
        }
        (Some(s), None) => Some(fmt_12h(s)),
        (None, Some(e)) => Some(format!("–{}", fmt_12h(e))),
        (None, None) => None,
    }
}

/// Local `"HH:MM"` string for `now` (minutes since Unix epoch).
pub fn local_hhmm(now_min: i64) -> String {
    fmt_hhmm(now_min.rem_euclid(24 * 60) as i32)
}

/// Parses `"HH:MM-HH:MM"` or `"HH:MM–HH:MM"` into normalized `(start, end)`.
pub fn parse_time_range(s: &str) -> Option<(String, String)> {
    let s = s.trim();
    let (a, b) = s.split_once('-').or_else(|| s.split_once('–'))?;
    Some((fmt_hhmm(parse_hhmm(a)?), fmt_hhmm(parse_hhmm(b)?)))
}

/// Applies typed detail input: `"HH:MM-HH:MM"` sets start/end, `"HH:MM"` sets
/// alarm, and any other non-empty text adds a checklist step.
pub fn apply_detail_input(
    text: &str,
    start: &mut Option<String>,
    end: &mut Option<String>,
    reminder: &mut Option<String>,
    checklist: &mut Vec<ChecklistItem>,
) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some((s, e)) = parse_time_range(trimmed) {
        *start = Some(s);
        *end = Some(e);
    } else if let Some(m) = parse_hhmm(trimmed) {
        *reminder = Some(fmt_hhmm(m));
    } else {
        checklist.push(ChecklistItem { text: trimmed.to_string(), done: false });
    }
    true
}

/// Extracts inline `HH:MM-HH:MM` (start/end) and standalone `HH:MM` (alarm)
/// tokens from a quick-add line, returning the cleaned title.
pub fn extract_time_meta(raw: &str) -> (String, Option<String>, Option<String>, Option<String>) {
    let (mut start, mut end, mut reminder) = (None, None, None);
    let mut kept_words = Vec::new();
    for word in raw.split_whitespace() {
        if start.is_none()
            && let Some((s, e)) = parse_time_range(word)
        {
            start = Some(s);
            end = Some(e);
        } else if reminder.is_none()
            && let Some(m) = parse_hhmm(word)
        {
            reminder = Some(fmt_hhmm(m));
        } else {
            kept_words.push(word);
        }
    }
    let clean = kept_words.join(" ");
    if clean.is_empty() {
        (raw.trim().to_string(), None, None, None)
    } else {
        (clean, start, end, reminder)
    }
}

impl Habit {
    pub fn new(name: impl Into<String>, added_ms: u64) -> Self {
        let day_num = (added_ms >= 86_400_000).then(|| (added_ms / 86_400_000) as i64);
        let weekly_day = day_num.map(|d| (d + 3).rem_euclid(7) as u8);
        let monthly_day = day_num.map(|d| Day::from_number(d).day);
        Self {
            name: name.into(),
            description: String::new(),
            habit_type: HabitType::Build,
            frequency: Frequency::Daily,
            start_time: None,
            end_time: None,
            break_time: None,
            time_of_day: TimeOfDay::Anytime,
            custom_type: None,
            reminder: None,
            alarm_paused: false,
            alarm_sound: AlarmSound::Default,
            checklist: Vec::new(),
            category: "General".into(),
            icon: default_icon(),
            target: 1,
            counts: BTreeMap::new(),
            completions: Vec::new(),
            skipped: Vec::new(),
            paused: false,
            today_status: BTreeMap::new(),
            weekly_day,
            monthly_day,
            created_day: day_num,
            added_ms,
        }
    }

    pub fn effective_weekly_day(&self) -> u8 {
        self.weekly_day.map(|d| d.min(6)).unwrap_or(3)
    }

    pub fn effective_monthly_day(&self) -> u8 {
        self.monthly_day.map(|d| d.clamp(1, 31)).unwrap_or(1)
    }

    pub fn type_label(&self) -> &str {
        self.custom_type.as_deref().unwrap_or_else(|| self.habit_type.label())
    }

    pub fn status_on(&self, day: i64) -> crate::todo::TaskStatus {
        if self.done_on(day) {
            crate::todo::TaskStatus::Completed
        } else if self.skipped_on(day) {
            crate::todo::TaskStatus::Skipped
        } else {
            self.today_status.get(&day).copied().unwrap_or(crate::todo::TaskStatus::Planned)
        }
    }

    pub fn set_status_on(&mut self, day: i64, st: crate::todo::TaskStatus) {
        use crate::todo::TaskStatus;
        match st {
            TaskStatus::Planned | TaskStatus::InProgress => {
                self.completions.retain(|&d| d != day);
                self.skipped.retain(|&d| d != day);
                if st == TaskStatus::Planned {
                    self.today_status.remove(&day);
                } else {
                    self.today_status.insert(day, st);
                }
            }
            TaskStatus::Completed => {
                self.skipped.retain(|&d| d != day);
                self.today_status.remove(&day);
                if !self.done_on(day) {
                    self.completions.push(day);
                }
            }
            TaskStatus::Skipped => {
                self.completions.retain(|&d| d != day);
                self.today_status.remove(&day);
                if !self.skipped_on(day) {
                    self.skipped.push(day);
                }
            }
        }
    }

    pub fn count_on(&self, day: i64) -> u16 {
        if let Some(&c) = self.counts.get(&day) {
            c
        } else if self.done_on(day) {
            self.target.max(1)
        } else {
            0
        }
    }

    /// Increments a `Measure` habit up to `target`, or wraps back to 0 when already complete.
    pub fn log_measure(&mut self, day: i64) {
        let goal = self.target.max(1);
        let next = self.count_on(day) + 1;
        self.skipped.retain(|&d| d != day);
        if next > goal {
            self.counts.remove(&day);
            self.completions.retain(|&d| d != day);
        } else {
            self.counts.insert(day, next);
            if next >= goal && !self.completions.contains(&day) {
                self.completions.push(day);
                self.completions.sort_unstable();
            }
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

    /// Longest consecutive scheduled-day streak achieved up to `today`.
    pub fn best_streak(&self, today: i64) -> u32 {
        let Some(&first) = self.completions.first() else { return 0 };
        let mut best = 0u32;
        let mut cur = 0u32;
        for day in first..=today {
            if self.done_on(day) {
                cur += 1;
                best = best.max(cur);
            } else if self.skipped_on(day) || !self.due_on(day) {
                // Preserves current run
            } else {
                cur = 0;
            }
        }
        best
    }

    /// Scheduled days in `(today - lookback)..today` that have neither a
    /// completion nor a skip (since the habit existed or first log).
    pub fn missed_days(&self, today: i64, lookback: i64) -> Vec<i64> {
        let floor = self
            .created_day
            .into_iter()
            .chain(self.completions.first().copied())
            .chain(self.skipped.first().copied())
            .min()
            .unwrap_or(today);
        let start = (today - lookback).max(floor);
        (start..today).filter(|&d| self.due_on(d) && !self.done_on(d) && !self.skipped_on(d)).collect()
    }

    /// Whether the habit is scheduled on `day` (epoch day number).
    pub fn due_on(&self, day: i64) -> bool {
        match &self.frequency {
            Frequency::Daily | Frequency::TimeOfDay { .. } => true,
            Frequency::Weekly => ((day + 3).rem_euclid(7) as u8) == self.effective_weekly_day(),
            Frequency::Monthly => {
                let d = Day::from_number(day);
                let m = crate::calendar::dates::Month::of(d);
                let last = (m.moved(1).first().number() - m.first().number()).clamp(28, 31) as u8;
                d.day == self.effective_monthly_day().min(last)
            }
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

/// One-letter weekday initial (`M`, `T`, `W`, `T`, `F`, `S`, `S`) for an epoch day.
pub fn weekday_initial(day: i64) -> &'static str {
    const LETTERS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
    LETTERS[(day + 3).rem_euclid(7) as usize]
}

/// Which item an alarm belongs to, for Snooze / Done popup actions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlarmTarget {
    Todo { text: String },
    Habit { name: String },
}

/// User actions on an active alarm popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlarmPopupAction {
    Done,
    Snooze10,
    Tomorrow,
}

/// Persistent snooze / day-skip state in `data\snoozes.json` (never mutates streaks).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnoozeEntry {
    pub key: String,
    #[serde(default)]
    pub until_min: Option<i64>,
    #[serde(default)]
    pub skip_day: Option<i64>,
}

pub fn snooze_key(target: &AlarmTarget) -> String {
    match target {
        AlarmTarget::Todo { text } => format!("todo:{text}"),
        AlarmTarget::Habit { name } => format!("habit:{name}"),
    }
}

/// One alarm item due at a given minute.
#[derive(Clone, Debug, PartialEq)]
pub struct AlarmItem {
    pub title: String,
    pub detail: String,
    pub sound: AlarmSound,
    pub target: AlarmTarget,
}

/// Milliseconds to wait until `fire_at_min` from `(now_min, now_sec)`.
pub fn alarm_wait_ms(fire_at_min: i64, now_min: i64, now_sec: u32) -> u32 {
    let delta_secs = (fire_at_min - now_min).saturating_mul(60) - i64::from(now_sec.min(59));
    (delta_secs.max(1) as u64).saturating_mul(1000).min(u32::MAX as u64) as u32
}

/// Pure alarm scheduler: returns `(fire_at_min, items)` for the earliest minute >= `now_min`
/// where one or more tasks or habits have an active alarm.
pub fn next_alarms_pure(
    want_todo: bool,
    want_habit: bool,
    rollover_hour: u8,
    tasks: &[crate::todo::Todo],
    habits: &[Habit],
    now_min: i64,
) -> Option<(i64, Vec<AlarmItem>)> {
    next_alarms_with_snoozes(want_todo, want_habit, rollover_hour, tasks, habits, &[], now_min)
}

pub fn next_alarms_with_snoozes(
    want_todo: bool,
    want_habit: bool,
    rollover_hour: u8,
    tasks: &[crate::todo::Todo],
    habits: &[Habit],
    snoozes: &[SnoozeEntry],
    now_min: i64,
) -> Option<(i64, Vec<AlarmItem>)> {
    if !want_todo && !want_habit {
        return None;
    }
    let today = now_min.div_euclid(DAY_MIN);
    let now_tod = now_min.rem_euclid(DAY_MIN) as i32;
    let mut best_at: Option<i64> = None;
    let mut items: Vec<AlarmItem> = Vec::new();
    let mut consider = |at: i64, title: String, detail: String, sound: AlarmSound, target: AlarmTarget| {
        if at < now_min {
            return;
        }
        match best_at {
            Some(b) if at > b => {}
            Some(b) if at == b => items.push(AlarmItem { title, detail, sound, target }),
            _ => {
                best_at = Some(at);
                items.clear();
                items.push(AlarmItem { title, detail, sound, target });
            }
        }
    };
    if want_todo {
        for t in tasks {
            if t.status.is_done() || t.alarm_paused {
                continue;
            }
            let target = AlarmTarget::Todo { text: t.text.clone() };
            let key = snooze_key(&target);
            let sn = snoozes.iter().find(|s| s.key == key);
            if let Some(until) = sn.and_then(|s| s.until_min)
                && until >= now_min
            {
                consider(until, t.text.clone(), tr("Snoozed").into(), t.alarm_sound, target);
                continue;
            }
            let Some(rem) = &t.reminder else { continue };
            let Some(tod) = parse_hhmm(rem) else { continue };
            let eff_today = effective_day(now_min, rollover_hour);
            let mut day = match t.due {
                Some(due_min) => {
                    let due_day = due_min.div_euclid(DAY_MIN);
                    if due_day > today {
                        due_day
                    } else if tod >= now_tod {
                        today
                    } else {
                        today + 1
                    }
                }
                None => {
                    if tod >= now_tod {
                        today
                    } else {
                        today + 1
                    }
                }
            };
            if sn.and_then(|s| s.skip_day) == Some(eff_today) && day == today {
                day += 1;
            }
            let at = day * DAY_MIN + i64::from(tod);
            consider(at, t.text.clone(), fmt_12h(rem), t.alarm_sound, target);
        }
    }
    if want_habit {
        for h in habits {
            if h.paused || h.alarm_paused {
                continue;
            }
            let target = AlarmTarget::Habit { name: h.name.clone() };
            let key = snooze_key(&target);
            let sn = snoozes.iter().find(|s| s.key == key);
            if let Some(until) = sn.and_then(|s| s.until_min)
                && until >= now_min
            {
                consider(until, h.name.clone(), tr("Snoozed").into(), h.alarm_sound, target);
                continue;
            }
            let Some(rem) = &h.reminder else { continue };
            let Some(tod) = parse_hhmm(rem) else { continue };
            for d_off in 0..=35 {
                let cand_day = today + d_off;
                let cand_min = cand_day * DAY_MIN + i64::from(tod);
                if cand_min < now_min {
                    continue;
                }
                let eff_day = effective_day(cand_min, rollover_hour);
                if sn.and_then(|s| s.skip_day) == Some(eff_day) {
                    continue;
                }
                if h.due_on(eff_day) && !h.done_on(eff_day) && !h.skipped_on(eff_day) {
                    consider(cand_min, h.name.clone(), fmt_12h(rem), h.alarm_sound, target);
                    break;
                }
            }
        }
    }
    best_at.map(|at| (at, items))
}

/// Applies Done / Snooze 10m / Tomorrow to `data_dir` without breaking habit streaks.
pub fn apply_alarm_action(
    action: AlarmPopupAction,
    target: &AlarmTarget,
    now_min: i64,
    rollover_hour: u8,
    dir: &std::path::Path,
) {
    let key = snooze_key(target);
    let snooze_file = dir.join("snoozes.json");
    let mut snoozes = crate::kept::load::<Vec<SnoozeEntry>>(&snooze_file);
    snoozes.retain(|s| s.key != key);
    match action {
        AlarmPopupAction::Done => {
            let eff_day = effective_day(now_min, rollover_hour);
            match target {
                AlarmTarget::Todo { text } => {
                    let f = dir.join("todos.json");
                    let mut tasks = crate::kept::load::<Vec<crate::todo::Todo>>(&f);
                    if let Some(t) = tasks.iter_mut().find(|t| t.text == *text && !t.status.is_done()) {
                        t.status = crate::todo::TaskStatus::Completed;
                        let _ = crate::kept::save(&f, &tasks);
                    }
                }
                AlarmTarget::Habit { name } => {
                    let f = dir.join("habits.json");
                    let mut habits = crate::kept::load::<Vec<Habit>>(&f);
                    if let Some(h) = habits.iter_mut().find(|h| h.name == *name) {
                        h.set_status_on(eff_day, crate::todo::TaskStatus::Completed);
                        let _ = crate::kept::save(&f, &habits);
                    }
                }
            }
        }
        AlarmPopupAction::Snooze10 => {
            snoozes.push(SnoozeEntry { key, until_min: Some(now_min + 10), skip_day: None });
        }
        AlarmPopupAction::Tomorrow => {
            let eff_day = effective_day(now_min, rollover_hour);
            snoozes.push(SnoozeEntry { key, until_min: None, skip_day: Some(eff_day) });
        }
    }
    let _ = crate::kept::save(&snooze_file, &snoozes);
}

/// Earliest upcoming task or habit alarm(s) at or after `now_min`.
/// Returns `None` without touching disk if neither Task nor Habit tab is enabled.
pub fn next_alarm_event(cfg: &crate::config::Config, now_min: i64) -> Option<(i64, Vec<AlarmItem>)> {
    let want_todo = cfg.panels.iter().any(|p| p.eq_ignore_ascii_case("todo"));
    let want_habit = cfg.habit.enabled && cfg.panels.iter().any(|p| p.eq_ignore_ascii_case("habits"));
    if !want_todo && !want_habit {
        return None;
    }
    let dir = crate::config::data_dir();
    let tasks = if want_todo {
        crate::kept::load::<Vec<crate::todo::Todo>>(&dir.join("todos.json"))
    } else {
        Vec::new()
    };
    let habits = if want_habit {
        crate::kept::load::<Vec<Habit>>(&dir.join("habits.json"))
    } else {
        Vec::new()
    };
    let snoozes = crate::kept::load::<Vec<SnoozeEntry>>(&dir.join("snoozes.json"));
    next_alarms_with_snoozes(want_todo, want_habit, cfg.habit.rollover_hour, &tasks, &habits, &snoozes, now_min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missed_days_counts_from_creation_date_even_without_ticks() {
        let mut h = Habit::new("Stretch", 1);
        h.created_day = Some(10);
        assert_eq!(h.missed_days(12, 7), vec![10, 11]);
    }

    #[test]
    fn monthly_habit_picks_date_and_clamps_short_months() {
        let mut h = Habit::new("Bills", 1);
        h.frequency = Frequency::Monthly;
        h.monthly_day = Some(31);
        // Jan 31 -> due
        assert!(h.due_on(Day { year: 2026, month: 1, day: 31 }.number()));
        assert!(!h.due_on(Day { year: 2026, month: 1, day: 30 }.number()));
        // Feb 28 (non-leap) -> due
        assert!(h.due_on(Day { year: 2026, month: 2, day: 28 }.number()));
        // Feb 29 (leap 2024) -> due on 29, not 28
        assert!(!h.due_on(Day { year: 2024, month: 2, day: 28 }.number()));
        assert!(h.due_on(Day { year: 2024, month: 2, day: 29 }.number()));
        // Apr 30 -> due
        assert!(h.due_on(Day { year: 2026, month: 4, day: 30 }.number()));
    }

    #[test]
    fn weekly_habit_uses_selected_or_creation_weekday() {
        // 2026-01-05 is a Monday (weekday 0).
        let mon_day = Day { year: 2026, month: 1, day: 5 }.number();
        let mut h = Habit::new("Review", (mon_day as u64) * 86_400_000);
        h.frequency = Frequency::Weekly;
        assert_eq!(h.effective_weekly_day(), 0);
        assert!(h.due_on(mon_day));
        assert!(!h.due_on(mon_day + 1));

        // Changing to Friday (weekday 4) moves due day to Friday.
        h.weekly_day = Some(4);
        assert!(!h.due_on(mon_day));
        assert!(h.due_on(mon_day + 4));
    }

    #[test]
    fn disabled_habit_cfg_skips_habit_alarms_and_defaults_on() {
        let mut cfg = crate::config::Config::default();
        assert!(cfg.habit.enabled);
        cfg.panels = vec!["habits".into()];
        cfg.habit.enabled = false;
        assert_eq!(next_alarm_event(&cfg, 10 * DAY_MIN), None);
    }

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
    fn alarm_scheduler_respects_due_dates_schedules_done_skipped_rollover_and_ties() {
        use crate::todo::{TaskPriority, TaskStatus, Todo};
        let make_task = |text: &str, due: Option<i64>, rem: &str, status: TaskStatus| Todo {
            text: text.into(),
            due,
            status,
            priority: TaskPriority::Medium,
            category: "General".into(),
            start_time: None,
            end_time: None,
            break_time: None,
            time_of_day: TimeOfDay::Anytime,
            reminder: Some(rem.into()),
            alarm_paused: false,
            alarm_sound: AlarmSound::Default,
            overdue_alert: true,
            checklist: Vec::new(),
            completed_at: None,
            added_ms: 0,
        };

        // Day 4 is Monday ((4 + 3) % 7 == 0).
        let mon = 4 * DAY_MIN;
        // 1. Future date: task due on day 6 (Wednesday) at 09:00 must not ring on day 4.
        let future_task = make_task("Future", Some(6 * DAY_MIN), "09:00", TaskStatus::Planned);
        let got = next_alarms_pure(true, false, 0, &[future_task.clone()], &[], mon + 8 * 60).unwrap();
        assert_eq!(got.0, 6 * DAY_MIN + 9 * 60);

        // Task with no due date rings at its next alarm time today.
        let nodue_task = make_task("Anytime", None, "09:00", TaskStatus::Planned);
        let got = next_alarms_pure(true, false, 0, &[nodue_task.clone()], &[], mon + 8 * 60).unwrap();
        assert_eq!(got.0, mon + 9 * 60);

        // 2. Unscheduled day: habit on Mon/Wed/Fri (0, 2, 4) skipped on Tuesday (day 5).
        let mut h = Habit::new("Gym", 1);
        h.frequency = Frequency::Days { days: vec![0, 2, 4] };
        h.reminder = Some("08:00".into());
        let tue = 5 * DAY_MIN;
        let got = next_alarms_pure(false, true, 0, &[], &[h.clone()], tue + 7 * 60).unwrap();
        assert_eq!(got.0, 6 * DAY_MIN + 8 * 60); // Wednesday

        // 3. Done: habit done on Monday skips Monday and schedules Wednesday.
        let mut h_done = h.clone();
        h_done.toggle_day(4);
        let got = next_alarms_pure(false, true, 0, &[], &[h_done], mon + 7 * 60).unwrap();
        assert_eq!(got.0, 6 * DAY_MIN + 8 * 60);

        // 4. Skipped: habit skipped on Monday skips Monday and schedules Wednesday.
        let mut h_skip = h.clone();
        h_skip.toggle_skip(4);
        let got = next_alarms_pure(false, true, 0, &[], &[h_skip], mon + 7 * 60).unwrap();
        assert_eq!(got.0, 6 * DAY_MIN + 8 * 60);

        // 5. Two at once: task and habit due in the exact same minute both fire.
        let t_tie = make_task("Standup", None, "09:00", TaskStatus::Planned);
        let mut h_tie = Habit::new("Water", 2);
        h_tie.reminder = Some("09:00".into());
        let got = next_alarms_pure(true, true, 0, &[t_tie], &[h_tie.clone()], mon + 8 * 60 + 30).unwrap();
        assert_eq!(got.0, mon + 9 * 60);
        assert_eq!(got.1.len(), 2);

        // 6. Repeat firing: after firing at mon + 9:00, searching from +1 finds next day.
        let next = next_alarms_pure(false, true, 0, &[], &[h_tie], mon + 9 * 60 + 1).unwrap();
        assert_eq!(next.0, 5 * DAY_MIN + 9 * 60);

        // 7. Midnight + seconds wait: at 23:59:45, alarm at 00:00 waits 15_000 ms.
        assert_eq!(alarm_wait_ms(mon + DAY_MIN, mon + DAY_MIN - 1, 45), 15_000);

        // 8. Rollover: with rollover_hour = 4, at 02:00 on day 5 (eff_day == 4),
        // if day 4 is already done, 02:30 does not ring for day 4; rings on day 5's effective day (day 6).
        let mut h_roll = Habit::new("Late", 3);
        h_roll.reminder = Some("02:30".into());
        h_roll.toggle_day(4);
        let got = next_alarms_pure(false, true, 4, &[], &[h_roll], 5 * DAY_MIN + 2 * 60).unwrap();
        assert_eq!(got.0, 6 * DAY_MIN + 2 * 60 + 30);
    }

    #[test]
    fn snooze_and_tomorrow_persist_without_breaking_habit_streaks() {
        let dir = std::env::temp_dir().join(format!("np-snooze-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut h = Habit::new("Meditate", 1);
        h.reminder = Some("08:00".into());
        h.toggle_day(4); // Streak = 1 on day 4
        crate::kept::save(&dir.join("habits.json"), &[h.clone()]).unwrap();

        let day5 = 5 * DAY_MIN + 8 * 60;
        let target = AlarmTarget::Habit { name: "Meditate".into() };
        apply_alarm_action(AlarmPopupAction::Snooze10, &target, day5, 0, &dir);
        let snoozes = crate::kept::load::<Vec<SnoozeEntry>>(&dir.join("snoozes.json"));
        let habits_after = crate::kept::load::<Vec<Habit>>(&dir.join("habits.json"));
        let next = next_alarms_with_snoozes(false, true, 0, &[], &habits_after, &snoozes, day5 + 1).unwrap();
        assert_eq!(next.0, day5 + 10);

        // Tomorrow suppresses day 5 without marking it skipped/missed or breaking streak.
        apply_alarm_action(AlarmPopupAction::Tomorrow, &target, day5, 0, &dir);
        let snoozes2 = crate::kept::load::<Vec<SnoozeEntry>>(&dir.join("snoozes.json"));
        let habits_after2 = crate::kept::load::<Vec<Habit>>(&dir.join("habits.json"));
        assert_eq!(habits_after2[0].streak(4), 1);
        assert!(habits_after2[0].skipped.is_empty());
        let next2 = next_alarms_with_snoozes(false, true, 0, &[], &habits_after2, &snoozes2, day5).unwrap();
        assert_eq!(next2.0, 6 * DAY_MIN + 8 * 60);
        let _ = std::fs::remove_dir_all(&dir);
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
        // Clamped to 0..=6 everywhere (even if hand-edited in config.toml).
        assert_eq!(effective_day(10 * DAY_MIN + 7 * 60, 10), 10);
        assert_eq!(effective_day(10 * DAY_MIN + 5 * 60, 10), 9);
    }

    #[test]
    fn measure_target_increments_and_completes_at_goal() {
        let mut h = Habit::new("Water", 1);
        h.habit_type = HabitType::Measure;
        h.target = 3;
        h.log_measure(10);
        assert_eq!((h.count_on(10), h.done_on(10)), (1, false));
        h.log_measure(10);
        h.log_measure(10);
        assert_eq!((h.count_on(10), h.done_on(10)), (3, true));
        h.log_measure(10);
        assert_eq!((h.count_on(10), h.done_on(10)), (0, false));
    }

    #[test]
    fn best_streak_tracks_longest_run() {
        let mut h = Habit::new("Walk", 1);
        for d in [10, 11, 12, 15, 16] {
            h.toggle_day(d);
        }
        assert_eq!(h.best_streak(16), 3);
        assert_eq!(h.streak(16), 2);
    }

    #[test]
    fn alarm_media_filenames_match_windows_media() {
        assert_eq!(alarm_media_filename(AlarmSound::Default), Some("Alarm01.wav"));
        assert_eq!(alarm_media_filename(AlarmSound::Chime), Some("chimes.wav"));
        assert_eq!(alarm_media_filename(AlarmSound::Alert), Some("Alarm02.wav"));
        assert_eq!(alarm_media_filename(AlarmSound::Gentle), Some("Alarm05.wav"));
        assert_eq!(alarm_media_filename(AlarmSound::Silent), None);
    }
}
