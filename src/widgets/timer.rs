//! A countdown: runs, pauses, ends. Times are in ms on Windows' uptime
//! clock, which also runs while the PC sleeps.

use std::time::Duration;

use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::events::{AppEvent, EventSender};

const MINUTE_MS: u64 = 60_000;
/// The waiting thread looks at the clock at least this often, so a timer
/// that ran out while the PC slept is noticed soon after it wakes.
const LOOK_MS: u64 = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PomodoroDurations {
    pub focus: u32,
    pub short_break: u32,
    pub long_break: u32,
}

impl Default for PomodoroDurations {
    fn default() -> Self {
        Self { focus: 25, short_break: 5, long_break: 15 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PomodoroPhase {
    #[default]
    Focus,
    ShortBreak,
    LongBreak,
}

impl PomodoroPhase {
    pub fn minutes(self, d: PomodoroDurations) -> u32 {
        match self {
            PomodoroPhase::Focus => d.focus.max(1),
            PomodoroPhase::ShortBreak => d.short_break.max(1),
            PomodoroPhase::LongBreak => d.long_break.max(1),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PomodoroPhase::Focus => "Focus",
            PomodoroPhase::ShortBreak => "Break",
            PomodoroPhase::LongBreak => "Long break",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Pomodoro {
    pub active: bool,
    pub phase: PomodoroPhase,
    /// Completed focus sessions in the current set.
    pub completed: u32,
}

impl Pomodoro {
    pub fn start(now: u64, prev_run: u64, d: PomodoroDurations) -> (Self, Timer) {
        let p = Pomodoro { active: true, phase: PomodoroPhase::Focus, completed: 0 };
        let t = Timer { run: prev_run, ..Timer::default() }.start(p.phase.minutes(d), now);
        (p, t)
    }

    pub fn advance(self, now: u64, prev_run: u64, d: PomodoroDurations) -> (Self, Timer) {
        let (phase, completed) = match self.phase {
            PomodoroPhase::Focus => {
                let done = self.completed + 1;
                let next = if done % 4 == 0 { PomodoroPhase::LongBreak } else { PomodoroPhase::ShortBreak };
                (next, done)
            }
            PomodoroPhase::ShortBreak | PomodoroPhase::LongBreak => (PomodoroPhase::Focus, self.completed),
        };
        let p = Pomodoro { active: true, phase, completed };
        let t = Timer { run: prev_run, ..Timer::default() }.start(p.phase.minutes(d), now);
        (p, t)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Running { end: u64 },
    Paused { left: u64 },
    /// Ran out, not yet dismissed.
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Timer {
    pub state: State,
    pub minutes: u32,
    pub total_ms: u64,
    /// Counts starts, so an end set before a pause or a stop is ignored.
    pub run: u64,
}

impl Timer {
    pub fn start(self, minutes: u32, now: u64) -> Timer {
        self.start_ms(u64::from(minutes) * MINUTE_MS, now)
    }

    pub fn start_ms(self, ms: u64, now: u64) -> Timer {
        let clamped = ms.clamp(1_000, 24 * 60 * MINUTE_MS);
        let minutes = clamped.div_ceil(MINUTE_MS).max(1) as u32;
        Timer { state: State::Running { end: now + clamped }, minutes, total_ms: clamped, run: self.run + 1 }
    }

    pub fn pause_or_go_on(self, now: u64) -> Timer {
        match self.state {
            State::Running { end } => Timer { state: State::Paused { left: end.saturating_sub(now) }, ..self },
            State::Paused { left } => Timer { state: State::Running { end: now + left }, run: self.run + 1, ..self },
            _ => self,
        }
    }

    pub fn stop(self) -> Timer {
        Timer { state: State::Idle, ..self }
    }

    /// The wait begun as `run` is over: the timer's end, unless it was
    /// paused, stopped or started again since.
    pub fn ended(self, run: u64) -> Option<Timer> {
        (run == self.run && matches!(self.state, State::Running { .. })).then_some(Timer { state: State::Done, ..self })
    }

    /// What is left, while there is a countdown.
    pub fn left(self, now: u64) -> Option<u64> {
        match self.state {
            State::Running { end } => Some(end.saturating_sub(now)),
            State::Paused { left } => Some(left),
            State::Idle | State::Done => None,
        }
    }

    /// How much is left, 1 to 0.
    pub fn fraction(self, now: u64) -> f32 {
        let total = self.total_ms.max(u64::from(self.minutes.max(1)) * MINUTE_MS);
        self.left(now).map_or(0.0, |l| l as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// Parses `"15"`, `"15m"`, `"90s"`, `"1h"`, `"1h 30m"`, `"1:30"`, `"1:00:00"` into milliseconds.
pub fn parse_duration_ms(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        let secs = match parts.as_slice() {
            [m, sec] => m.trim().parse::<u64>().ok()? * 60 + sec.trim().parse::<u64>().ok()?,
            [h, m, sec] => h.trim().parse::<u64>().ok()? * 3600 + m.trim().parse::<u64>().ok()? * 60 + sec.trim().parse::<u64>().ok()?,
            _ => return None,
        };
        return (secs > 0).then(|| (secs * 1000).min(24 * 60 * MINUTE_MS));
    }
    if let Ok(mins) = s.parse::<u64>() {
        return (mins > 0).then(|| (mins * MINUTE_MS).min(24 * 60 * MINUTE_MS));
    }
    let mut total_ms = 0u64;
    let mut num = String::new();
    let mut any = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
        } else if !ch.is_whitespace() {
            let v = num.parse::<u64>().ok()?;
            num.clear();
            let mult = match ch {
                'h' => 3600 * 1000,
                'm' => MINUTE_MS,
                's' => 1000,
                _ => return None,
            };
            total_ms = total_ms.saturating_add(v.saturating_mul(mult));
            any = true;
        }
    }
    if !num.is_empty() {
        let v = num.parse::<u64>().ok()?;
        total_ms = total_ms.saturating_add(v.saturating_mul(MINUTE_MS));
        any = true;
    }
    (any && total_ms > 0).then(|| total_ms.min(24 * 60 * MINUTE_MS))
}

/// "24:59", "1:00:00"; a started second counts whole.
pub fn left_text(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Sends `TimerEnded` when the running `t` runs out.
pub fn wait(t: Timer, tx: EventSender) {
    let State::Running { end } = t.state else { return };
    crate::net::spawn("timer", move || {
        loop {
            let left = end.saturating_sub(now_ms());
            if left == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(left.min(LOOK_MS)));
        }
        tx.send(AppEvent::TimerEnded(t.run));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pausing_keeps_what_is_left() {
        let t = Timer::default().start(5, 1_000);
        assert_eq!(t.left(61_000), Some(240_000));
        let p = t.pause_or_go_on(61_000);
        assert_eq!(p.left(900_000), Some(240_000));
        let on = p.pause_or_go_on(900_000);
        assert_eq!((on.left(900_000), on.left(1_020_000)), (Some(240_000), Some(120_000)));
        assert!((on.fraction(900_000) - 0.8).abs() < 0.001);
    }

    #[test]
    fn only_the_current_runs_end_counts() {
        let t = Timer::default().start(5, 0);
        assert_eq!(t.ended(t.run).map(|t| t.state), Some(State::Done));
        assert_eq!(t.pause_or_go_on(10).ended(t.run), None);
        let resumed = t.pause_or_go_on(10).pause_or_go_on(20);
        assert_eq!(resumed.ended(t.run), None);
        assert_eq!(t.stop().ended(t.run), None);
        assert_eq!(t.start(15, 50).ended(t.run), None);
    }

    #[test]
    fn the_countdown_reads_like_a_clock() {
        assert_eq!(left_text(25 * 60_000), "25:00");
        assert_eq!(left_text(59_001), "1:00");
        assert_eq!(left_text(9_000), "0:09");
        assert_eq!(left_text(60 * 60_000), "1:00:00");
        assert_eq!(left_text(0), "0:00");
    }

    #[test]
    fn pomodoro_cycles_focus_and_breaks() {
        let d = PomodoroDurations::default();
        let (mut p, mut t) = Pomodoro::start(0, 0, d);
        assert_eq!((p.phase, t.minutes), (PomodoroPhase::Focus, 25));
        for i in 1..=3 {
            (p, t) = p.advance(100, t.run, d);
            assert_eq!((p.phase, p.completed, t.minutes), (PomodoroPhase::ShortBreak, i, 5));
            (p, t) = p.advance(200, t.run, d);
            assert_eq!((p.phase, t.minutes), (PomodoroPhase::Focus, 25));
        }
        (p, t) = p.advance(300, t.run, d);
        assert_eq!((p.phase, p.completed, t.minutes), (PomodoroPhase::LongBreak, 4, 15));
    }
}
