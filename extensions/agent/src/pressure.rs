use crate::mozaic_agent::MemoryPressure;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Normal,
    Warning,
    Critical,
}

pub fn level(text: &str) -> Option<Level> {
    match text.trim() {
        "1" => Some(Level::Normal),
        "2" => Some(Level::Warning),
        "4" => Some(Level::Critical),
        _ => None,
    }
}

pub fn reached(setting: MemoryPressure, level: Level) -> bool {
    match setting {
        MemoryPressure::Off => false,
        MemoryPressure::Warning => level >= Level::Warning,
        MemoryPressure::Critical => level == Level::Critical,
    }
}

pub fn armed(setting: MemoryPressure, live: usize) -> bool {
    setting != MemoryPressure::Off && live > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysctl_says_normal_warning_or_critical_and_anything_else_is_no_reading() {
        assert_eq!(level("1\n"), Some(Level::Normal));
        assert_eq!(level("2"), Some(Level::Warning));
        assert_eq!(level(" 4 \n"), Some(Level::Critical));
        assert_eq!(level("0"), None);
        assert_eq!(level(""), None);
        assert_eq!(level("sysctl: unknown oid"), None);
    }

    #[test]
    fn sessions_stop_at_the_chosen_level_or_worse_and_never_when_off() {
        assert!(!reached(MemoryPressure::Off, Level::Critical));
        assert!(!reached(MemoryPressure::Warning, Level::Normal));
        assert!(reached(MemoryPressure::Warning, Level::Warning));
        assert!(reached(MemoryPressure::Warning, Level::Critical));
        assert!(!reached(MemoryPressure::Critical, Level::Warning));
        assert!(reached(MemoryPressure::Critical, Level::Critical));
    }

    #[test]
    fn the_pressure_timer_runs_only_while_a_session_is_live_and_the_setting_is_on() {
        assert!(!armed(MemoryPressure::Off, 3));
        assert!(!armed(MemoryPressure::Warning, 0));
        assert!(!armed(MemoryPressure::Critical, 0));
        assert!(armed(MemoryPressure::Warning, 1));
        assert!(armed(MemoryPressure::Critical, 4));
    }
}
