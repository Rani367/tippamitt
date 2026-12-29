//! Server-sent events, decoded from chunks cut at any byte.

/// Far above any real event. Stops a broken engine from filling memory.
const MAX_EVENT: usize = 4 << 20;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SseError {
    #[error("an event is not valid UTF-8")]
    Utf8,
    #[error("an event is too long")]
    TooLong,
}

#[derive(Default)]
pub struct SseDecoder {
    line: Vec<u8>,
    data: String,
    has_data: bool,
    /// The last byte was CR, so an LF right after it belongs to the same line end.
    after_cr: bool,
}

impl SseDecoder {
    /// Feed bytes and append the data of every event they complete.
    pub fn push(&mut self, bytes: &[u8], events: &mut Vec<String>) -> Result<(), SseError> {
        for &b in bytes {
            let after_cr = std::mem::replace(&mut self.after_cr, b == b'\r');
            match b {
                b'\n' if after_cr => {}
                b'\n' | b'\r' => self.end_line(events)?,
                _ if self.line.len() + self.data.len() >= MAX_EVENT => {
                    return Err(SseError::TooLong);
                }
                _ => self.line.push(b),
            }
        }
        Ok(())
    }

    fn end_line(&mut self, events: &mut Vec<String>) -> Result<(), SseError> {
        if self.line.is_empty() {
            if std::mem::take(&mut self.has_data) {
                events.push(std::mem::take(&mut self.data));
            }
            return Ok(());
        }
        // Comments (keep-alives) and other fields carry nothing we need.
        if let Some(value) = self.line.strip_prefix(b"data:") {
            let value = std::str::from_utf8(value.strip_prefix(b" ").unwrap_or(value))
                .map_err(|_| SseError::Utf8)?;
            if std::mem::replace(&mut self.has_data, true) {
                self.data.push('\n');
            }
            self.data.push_str(value);
        }
        self.line.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(chunks: &[&[u8]]) -> Vec<String> {
        let (mut decoder, mut events) = (SseDecoder::default(), vec![]);
        for chunk in chunks {
            decoder.push(chunk, &mut events).unwrap();
        }
        events
    }

    #[test]
    fn every_pair_of_cuts_gives_the_same_events() {
        let text = ": ping\r\n\r\ndata: {\"a\":\"h\u{e9}\u{1f600}\"}\r\n\r\nevent: x\ndata:one\ndata: two\n\ndata: [DONE]\r\r".as_bytes();
        let whole = decode(&[text]);
        assert_eq!(
            whole,
            ["{\"a\":\"h\u{e9}\u{1f600}\"}", "one\ntwo", "[DONE]"]
        );
        for i in 0..=text.len() {
            for j in i..=text.len() {
                assert_eq!(
                    decode(&[&text[..i], &text[i..j], &text[j..]]),
                    whole,
                    "cut at {i} and {j}"
                );
            }
        }
    }

    #[test]
    fn an_unfinished_event_is_not_delivered() {
        assert!(decode(&[b"data: {\"half\":"]).is_empty());
        assert!(decode(&[b"data: x\n"]).is_empty());
    }

    #[test]
    fn broken_bytes_and_endless_lines_are_errors() {
        let mut events = vec![];
        assert_eq!(
            SseDecoder::default().push(b"data: \xff\n\n", &mut events),
            Err(SseError::Utf8)
        );
        assert_eq!(
            SseDecoder::default().push(&vec![b'x'; MAX_EVENT + 1], &mut events),
            Err(SseError::TooLong)
        );
    }
}
