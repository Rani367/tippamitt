//! What happened, for the person to read. Kept in memory only, with personal details removed.

use policy::{redact, shorten};
use serde::Serialize;
use std::{collections::VecDeque, time::Instant};

const MAX_ENTRIES: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Task,
    Words,
    Step,
    Approval,
    /// Something final was announced.
    Notice,
    HandOff,
    Refused,
    Interrupted,
    Model,
    Finished,
    Problem,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    /// Milliseconds since the session started.
    pub at_ms: u64,
    pub event: Event,
    pub text: String,
}

#[derive(Debug)]
pub struct Journal {
    started: Instant,
    entries: VecDeque<Entry>,
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            entries: VecDeque::new(),
        }
    }
}

impl Journal {
    pub fn add(&mut self, event: Event, text: &str) {
        let at_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.entries.len() == MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            at_ms,
            event,
            text: shorten(&redact(text), 300),
        });
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.iter().cloned().collect()
    }

    /// One JSON object per line. Written to disk only if the person exports it.
    pub fn export(&self) -> String {
        self.entries
            .iter()
            .filter_map(|e| serde_json::to_string(e).ok())
            .map(|l| l + "\n")
            .collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_are_removed_and_the_export_is_valid() {
        let mut j = Journal::default();
        j.add(Event::Task, "mail sam@corp.test the PIN 482913");
        let line = j.export();
        assert!(
            !line.contains("sam@corp.test") && !line.contains("482913"),
            "{line}"
        );
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["event"], "task");
        j.clear();
        assert!(j.export().is_empty());
    }

    #[test]
    fn it_cannot_grow_without_limit() {
        let mut j = Journal::default();
        for i in 0..MAX_ENTRIES + 5 {
            j.add(Event::Step, &format!("step {}", i % 10));
        }
        assert_eq!(j.entries().len(), MAX_ENTRIES);
    }
}
