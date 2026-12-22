//! Logging to the console, with the latest lines kept for the admin page.

use std::collections::VecDeque;
use std::sync::Mutex;

use log::{Log, Metadata, Record};
use serde::Serialize;

const KEEP: usize = 300;

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub time: i64,
    pub level: &'static str,
    pub text: String,
}

static LINES: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());

struct Tee(env_logger::Logger);

impl Log for Tee {
    fn enabled(&self, m: &Metadata) -> bool {
        self.0.enabled(m)
    }

    fn log(&self, r: &Record) {
        if !self.0.matches(r) {
            return;
        }
        self.0.log(r);
        let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() == KEEP {
            lines.pop_front();
        }
        lines.push_back(Line { time: crate::worker::now_ms(), level: r.level().as_str(), text: r.args().to_string() });
    }

    fn flush(&self) {
        self.0.flush();
    }
}

pub fn init() {
    let logger = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).build();
    let level = logger.filter();
    if log::set_boxed_logger(Box::new(Tee(logger))).is_ok() {
        log::set_max_level(level);
    }
}

/// The kept lines, oldest first.
pub fn recent() -> Vec<Line> {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}
