//! The engine's own output, kept small and free of anything the person said or saw.

use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

const MAX_LINE: usize = 400;
const MAX_FILE: u64 = 1 << 20;
const TAIL_LINES: usize = 12;
/// Signs that a line quotes a request or a reply. Neither engine prints these in normal use.
const PRIVATE: [&str; 8] = [
    "\"content\"",
    "\"messages\"",
    "\"text\"",
    "<|im_start|>",
    "<|im_end|>",
    "data:image",
    "base64",
    "prompt:",
];

/// One file plus one older one.
pub struct EngineLog {
    path: PathBuf,
    key: String,
    state: Mutex<State>,
}

struct State {
    file: File,
    size: u64,
    tail: VecDeque<String>,
}

impl EngineLog {
    pub fn open(path: &Path, key: &str) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = append(path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            path: path.into(),
            key: key.into(),
            state: Mutex::new(State {
                file,
                size,
                tail: VecDeque::new(),
            }),
        })
    }

    /// The latest lines, for an error message.
    pub fn tail(&self) -> String {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state
            .tail
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn write(&self, raw: &[u8]) {
        let line = clean(&String::from_utf8_lossy(raw), &self.key);
        if line.is_empty() {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.tail.len() == TAIL_LINES {
            state.tail.pop_front();
        }
        // The engine keeps running without a log, so a full disk is not an error here.
        let _ = self.append_line(&mut state, &line);
        state.tail.push_back(line);
    }

    fn append_line(&self, state: &mut State, line: &str) -> io::Result<()> {
        if state.size >= MAX_FILE {
            fs::rename(&self.path, self.path.with_extension("old.log"))?;
            state.file = append(&self.path)?;
            state.size = 0;
        }
        state.size += line.len() as u64 + 1;
        writeln!(state.file, "{line}")
    }

    /// Copy a stream line by line until it ends.
    pub async fn follow(&self, stream: impl AsyncRead + Unpin) {
        let (mut reader, mut line) = (BufReader::new(stream), Vec::new());
        loop {
            let chunk = match reader.fill_buf().await {
                Ok([]) | Err(_) => return self.write(&line),
                Ok(chunk) => chunk,
            };
            let end = chunk.iter().position(|b| *b == b'\n');
            // Room beyond MAX_LINE lets `clean` see a private marker near the cut. The rest is dropped.
            let room = (4 * MAX_LINE).saturating_sub(line.len());
            line.extend(chunk[..end.unwrap_or(chunk.len())].iter().take(room));
            let used = end.map_or(chunk.len(), |i| i + 1);
            reader.consume(used);
            if end.is_some() {
                self.write(&line);
                line.clear();
            }
        }
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)
}

fn clean(line: &str, key: &str) -> String {
    let lower = line.to_lowercase();
    if PRIVATE.iter().any(|p| lower.contains(p)) {
        return "[line left out: it may quote a request]".into();
    }
    let line = if key.is_empty() {
        line.to_owned()
    } else {
        line.replace(key, "[key]")
    };
    line.trim_end()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_LINE)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn prompts_and_keys_never_reach_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs/engine.log");
        let log = EngineLog::open(&path, "s3cret").unwrap();
        let huge = "z".repeat(100_000);
        let input = format!(
            "Ready\nkey is s3cret\nbad body {{\"Messages\":[{{\"content\":\"my diary\"}}]}}\n{huge}\nlast without newline"
        );
        log.follow(input.as_bytes()).await;
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("Ready\nkey is [key]\n[line left out"));
        assert!(!text.contains("diary") && !text.contains("s3cret"));
        assert!(text.len() < 1000 && text.ends_with("last without newline\n"));
        assert!(log.tail().ends_with("last without newline"));
    }

    #[test]
    fn the_log_stays_small() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engine.log");
        let log = EngineLog::open(&path, "").unwrap();
        for _ in 0..3 * MAX_FILE / 300 {
            log.write(&[b'x'; 300]);
        }
        let total: u64 = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().metadata().unwrap().len())
            .sum();
        assert!(total <= 2 * MAX_FILE + 1000, "{total}");
    }
}
