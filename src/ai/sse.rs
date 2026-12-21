//! SSE（Server-Sent Events）解析：按字节流处理跨 chunk 的 UTF-8 与半行。
/// 服务端发送事件（SSE）解析器：按字节接收，正确处理跨 chunk 的 UTF-8 与半行。
#[derive(Debug, Default)]
pub(crate) struct SseParser {
    line: Vec<u8>,
    data: String,
    event_type: String,
    has_data: bool,
    skip_line: bool,
    discard_event: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SseEvent {
    pub(crate) event_type: String,
    pub(crate) data: String,
}

const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_EVENT_BYTES: usize = 8 * 1024 * 1024;
const MAX_EVENT_TYPE_CHARS: usize = 64;

impl SseParser {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn feed(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        let mut events = Vec::new();
        for &byte in chunk {
            if byte == b'\n' {
                let mut line = std::mem::take(&mut self.line);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if self.skip_line {
                    self.skip_line = false;
                    continue;
                }
                if let Some(event) = self.process_line(&line) {
                    events.push(event);
                }
                continue;
            }
            if self.skip_line {
                continue;
            }
            if self.line.len() >= MAX_LINE_BYTES {
                self.line.clear();
                self.skip_line = true;
                self.discard_event = true;
                continue;
            }
            self.line.push(byte);
        }
        events
    }

    /// 流结束时调用：处理没有换行结尾的残留行，并派发尚未结束的事件。
    pub(crate) fn finish(&mut self) -> Option<SseEvent> {
        if self.skip_line || self.discard_event {
            self.reset_event();
            self.skip_line = false;
            self.line.clear();
            return None;
        }
        let line = std::mem::take(&mut self.line);
        let mut event = None;
        if !line.is_empty() {
            event = self.process_line(&line);
        }
        if event.is_some() {
            return event;
        }
        self.dispatch()
    }

    fn process_line(&mut self, line: &[u8]) -> Option<SseEvent> {
        if self.discard_event {
            if line.is_empty() {
                self.reset_event();
                self.discard_event = false;
            }
            return None;
        }
        if line.is_empty() {
            return self.dispatch();
        }
        if line[0] == b':' {
            return None;
        }
        let (field, value) = match line.iter().position(|&b| b == b':') {
            Some(index) => {
                let mut value = &line[index + 1..];
                if value.first() == Some(&b' ') {
                    value = &value[1..];
                }
                (&line[..index], value)
            }
            None => (line, &[][..]),
        };
        let field = String::from_utf8_lossy(field);
        let value = String::from_utf8_lossy(value);
        match field.as_ref() {
            "data" => {
                let next_len = self.data.len() + value.len() + usize::from(self.has_data);
                if next_len > MAX_EVENT_BYTES {
                    self.discard_event = true;
                    self.reset_event();
                    return None;
                }
                if self.has_data {
                    self.data.push('\n');
                }
                self.data.push_str(&value);
                self.has_data = true;
            }
            "event" if value.chars().count() <= MAX_EVENT_TYPE_CHARS => {
                self.event_type = value.into_owned();
            }
            _ => {}
        }
        None
    }

    fn dispatch(&mut self) -> Option<SseEvent> {
        if self.discard_event {
            self.reset_event();
            self.discard_event = false;
            return None;
        }
        if !self.has_data {
            self.event_type.clear();
            return None;
        }
        let event = SseEvent {
            event_type: if self.event_type.is_empty() {
                "message".to_string()
            } else {
                self.event_type.clone()
            },
            data: std::mem::take(&mut self.data),
        };
        self.has_data = false;
        self.event_type.clear();
        if event.data.is_empty() && event.event_type == "message" {
            return Some(event);
        }
        Some(event)
    }

    fn reset_event(&mut self) {
        self.data.clear();
        self.event_type.clear();
        self.has_data = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(parser: &mut SseParser, chunks: &[&[u8]]) -> Vec<SseEvent> {
        let mut events = Vec::new();
        for chunk in chunks {
            events.extend(parser.feed(chunk));
        }
        if let Some(event) = parser.finish() {
            events.push(event);
        }
        events
    }

    #[test]
    fn parses_events_split_across_chunks_and_utf8() {
        let mut parser = SseParser::new();
        let payload = "data: 你好\n\ndata: world\n\n".as_bytes();
        let chunks = [&payload[..8], &payload[8..11], &payload[11..]];
        let events = collect(&mut parser, &chunks);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, "你好");
        assert_eq!(events[1].data, "world");
        assert_eq!(events[0].event_type, "message");
    }

    #[test]
    fn joins_multi_line_data_and_ignores_comments() {
        let mut parser = SseParser::new();
        let data = b": keep-alive\nevent: custom\ndata: a\ndata:b\n\n";
        let events = collect(&mut parser, &[data]);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "custom");
        assert_eq!(events[0].data, "a\nb");
    }

    #[test]
    fn handles_crlf_and_unterminated_final_event() {
        let mut parser = SseParser::new();
        let events = collect(&mut parser, &[b"data: one\r\n\r\ndata: two"]);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, "one");
        assert_eq!(events[1].data, "two");
    }

    #[test]
    fn handles_done_and_empty_data() {
        let mut parser = SseParser::new();
        let events = collect(&mut parser, &[b"data: [DONE]\n\ndata:\n\n"]);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, "[DONE]");
        assert_eq!(events[1].data, "");
    }

    #[test]
    fn empty_events_without_data_are_skipped() {
        let mut parser = SseParser::new();
        let events = collect(&mut parser, &[b"event: x\n\n: ping\n\n"]);
        assert!(events.is_empty());
    }
}
