use super::Module;
use chrono::Local;
use std::fmt::Write;

pub struct TimeModule {
    enabled: bool,
    format: String,
}

impl TimeModule {
    pub fn new() -> Self {
        Self {
            enabled: false,
            format: "%H:%M".to_string(),
        }
    }

    pub fn set_format(&mut self, format: String) {
        self.format = format;
    }
}

impl Module for TimeModule {
    fn name(&self) -> &str {
        "Time"
    }

    fn enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    fn tick(&mut self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        // Не to_string(): на невідомому коді (а «%» буває просто посеред
        // введення) chrono повертає помилку, to_string() на ній панікує, і
        // закривалась уся програма.
        let mut out = String::new();
        match write!(out, "{}", Local::now().format(&self.format)) {
            Ok(()) => Some(out),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_format_does_not_panic() {
        let mut m = TimeModule::new();
        m.set_enabled(true);
        for bad in ["%", "%H:%", "%Q"] {
            m.set_format(bad.to_string());
            assert!(m.tick().is_none(), "{bad}");
        }
        m.set_format("%H:%M".to_string());
        assert_eq!(m.tick().unwrap().len(), 5);
    }
}
