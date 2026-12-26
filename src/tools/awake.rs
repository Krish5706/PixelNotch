//! Keep-awake control via `SetThreadExecutionState` and a one-shot timer.

use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AwakeMode {
    #[default]
    Off,
    Min30,
    Hour1,
    UntilOff,
}

impl AwakeMode {
    pub fn next(self) -> Self {
        match self {
            AwakeMode::Off => AwakeMode::Min30,
            AwakeMode::Min30 => AwakeMode::Hour1,
            AwakeMode::Hour1 => AwakeMode::UntilOff,
            AwakeMode::UntilOff => AwakeMode::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AwakeMode::Off => "Off",
            AwakeMode::Min30 => "30 min",
            AwakeMode::Hour1 => "1 hour",
            AwakeMode::UntilOff => "Until off",
        }
    }

    pub fn duration_ms(self) -> Option<u32> {
        match self {
            AwakeMode::Off | AwakeMode::UntilOff => None,
            AwakeMode::Min30 => Some(30 * 60_000),
            AwakeMode::Hour1 => Some(60 * 60_000),
        }
    }

    pub fn is_on(self) -> bool {
        self != AwakeMode::Off
    }
}

/// Applies or releases Windows' display/system keep-awake state on the calling thread.
pub fn apply(active: bool) {
    unsafe {
        if active {
            let _ = SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        } else {
            let _ = SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awake_mode_cycles_and_has_expected_timers() {
        assert_eq!(AwakeMode::Off.next(), AwakeMode::Min30);
        assert_eq!(AwakeMode::Min30.duration_ms(), Some(1_800_000));
        assert_eq!(AwakeMode::Hour1.duration_ms(), Some(3_600_000));
        assert_eq!(AwakeMode::UntilOff.duration_ms(), None);
        assert!(AwakeMode::UntilOff.is_on());
        assert!(!AwakeMode::Off.is_on());
    }
}
