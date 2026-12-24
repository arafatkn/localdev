//! What a project has printed: raw bytes for the terminal view, plus the latest
//! readable line and the local URL for the collapsed row.

use vte::{Params, Parser, Perform};

/// How much output is kept per project for when its terminal is opened.
const SCROLLBACK: usize = 512 * 1024;

/// Receives raw terminal bytes; returns false once nobody is listening.
pub type Sink = Box<dyn Fn(Vec<u8>) -> bool + Send>;

#[derive(Default)]
pub struct Output {
    scrollback: Vec<u8>,
    /// Bytes not sent to the open terminal yet.
    pending: Vec<u8>,
    sink: Option<(u32, Sink)>,
    parser: Parser,
    line: LineTracker,
}

impl Output {
    /// Output of the program.
    pub fn push(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.line, bytes);
        self.push_raw(bytes);
    }

    /// Our own notes, which shouldn't show up as the project's latest line.
    pub fn note(&mut self, text: &str) {
        self.push_raw(format!("\x1b[0m\x1b[2m{text}\x1b[0m\r\n").as_bytes());
    }

    fn push_raw(&mut self, bytes: &[u8]) {
        self.scrollback.extend_from_slice(bytes);
        // Trimming only at double the size keeps this cheap on noisy programs.
        if self.scrollback.len() > SCROLLBACK * 2 {
            let cut = self.scrollback.len() - SCROLLBACK;
            let line_start = self.scrollback[cut..].iter().position(|b| *b == b'\n').map_or(cut, |i| cut + i + 1);
            self.scrollback.drain(..line_start);
        }
        if self.sink.is_some() {
            self.pending.extend_from_slice(bytes);
        }
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    pub fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.pending);
        if let Some((_, sink)) = &self.sink
            && !sink(bytes)
        {
            self.sink = None;
        }
    }

    /// Sends everything kept so far, then new output as it arrives.
    pub fn attach(&mut self, id: u32, sink: Sink) {
        self.pending.clear();
        if self.scrollback.is_empty() || sink(self.scrollback.clone()) {
            self.sink = Some((id, sink));
        }
    }

    /// Ignored when another terminal has attached in the meantime.
    pub fn detach(&mut self, id: u32) {
        if self.sink.as_ref().is_some_and(|(current, _)| *current == id) {
            self.sink = None;
            self.pending.clear();
        }
    }

    pub fn clear(&mut self) {
        self.scrollback.clear();
        self.pending.clear();
        self.line.last.clear();
        self.line.current.clear();
    }

    /// A new run starts: its line and URL are not known yet.
    pub fn begin_run(&mut self) {
        self.parser = Parser::new();
        self.line = LineTracker::default();
    }

    pub fn last_line(&self) -> &str {
        let current = self.line.current.trim();
        if current.is_empty() { &self.line.last } else { current }
    }

    pub fn url(&self) -> Option<&str> {
        self.line.url.as_deref()
    }
}

/// Follows the terminal stream just closely enough to know its latest line.
#[derive(Default)]
struct LineTracker {
    current: String,
    last: String,
    url: Option<String>,
    /// The cursor went back to the line start, so the next text replaces it.
    returned: bool,
}

impl LineTracker {
    fn commit(&mut self) {
        let line = self.current.trim();
        if !line.is_empty() {
            if self.url.is_none() {
                self.url = local_url(line);
            }
            self.last = line.to_string();
        }
        self.current.clear();
        self.returned = false;
    }
}

impl Perform for LineTracker {
    fn print(&mut self, c: char) {
        if self.returned {
            self.current.clear();
            self.returned = false;
        }
        if self.current.len() < 400 {
            self.current.push(c);
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' => self.commit(),
            b'\r' => self.returned = true,
            b'\t' => self.print(' '),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, _: &Params, _: &[u8], _: bool, action: char) {
        // The cursor moves to another line, or the screen is cleared.
        if matches!(action, 'A' | 'B' | 'E' | 'F' | 'H' | 'J' | 'f') {
            self.commit();
        }
    }
}

/// Finds the address of a local server, such as `http://localhost:5173/`.
fn local_url(line: &str) -> Option<String> {
    for scheme in ["http://", "https://"] {
        for (start, _) in line.match_indices(scheme) {
            let rest = &line[start + scheme.len()..];
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '|' | ','))
                .unwrap_or(rest.len());
            let address = rest[..end].trim_end_matches(['.', ';', ':', '!']);
            // An IPv6 host keeps its brackets; a bracket around the URL goes.
            let address = if address.starts_with('[') { address } else { address.trim_end_matches(']') };
            for host in ["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]"] {
                if let Some(tail) = address.strip_prefix(host)
                    && (tail.is_empty() || tail.starts_with([':', '/']))
                {
                    // "Any address" is where it listens, not where to open it.
                    let host = if matches!(host, "0.0.0.0" | "[::]") { "localhost" } else { host };
                    return Some(format!("{scheme}{host}{tail}"));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn tracked(chunks: &[&str]) -> Output {
        let mut out = Output::default();
        for chunk in chunks {
            out.push(chunk.as_bytes());
        }
        out
    }

    #[test]
    fn last_line_is_readable_text() {
        assert_eq!(tracked(&["one\r\ntwo\r\n\r\n"]).last_line(), "two");
        assert_eq!(tracked(&["\x1b[3", "2mready\x1b[0m in 20ms\r\n"]).last_line(), "ready in 20ms");
        assert_eq!(tracked(&["10%\r50%\r100%"]).last_line(), "100%");
        assert_eq!(tracked(&["done\r\nprompt> "]).last_line(), "prompt>");
        assert_eq!(tracked(&["caf\u{e9}\r\n"]).last_line(), "caf\u{e9}");
    }

    #[test]
    fn finds_the_server_url() {
        let url = |s: &str| tracked(&[s, "\r\n"]).url().map(str::to_string);
        assert_eq!(url("  Local:   \x1b[36mhttp://localhost:\x1b[1m5173\x1b[22m/\x1b[39m").unwrap(), "http://localhost:5173/");
        assert_eq!(url("Server running on [http://127.0.0.1:8000].").unwrap(), "http://127.0.0.1:8000");
        assert_eq!(url("Development Server (http://localhost:8000) started").unwrap(), "http://localhost:8000");
        assert_eq!(url("listening on http://0.0.0.0:3000").unwrap(), "http://localhost:3000");
        assert_eq!(url("listening on http://[::1]:3000/").unwrap(), "http://[::1]:3000/");
        assert_eq!(url("see https://vite.dev"), None);
        assert_eq!(url("http://localhost.example.com"), None);
    }

    #[test]
    fn attach_replays_then_streams_without_gaps_or_repeats() {
        let seen = Arc::new(Mutex::new(vec![]));
        let sink = |seen: &Arc<Mutex<Vec<u8>>>| -> Sink {
            let seen = seen.clone();
            Box::new(move |b| {
                seen.lock().unwrap().extend(b);
                true
            })
        };
        let mut out = tracked(&["a"]);
        out.attach(1, sink(&seen));
        out.push(b"b");
        out.attach(2, sink(&Arc::default())); // "b" was pending for terminal 1
        out.detach(1); // stale: 2 is attached now
        out.push(b"c");
        assert_eq!(out.pending(), 1);
        out.detach(2);
        out.attach(3, sink(&seen));
        out.push(b"d");
        out.flush();
        assert_eq!(*seen.lock().unwrap(), b"aabcd");
    }

    #[test]
    fn scrollback_is_bounded() {
        let mut out = Output::default();
        for _ in 0..40_000 {
            out.push(&[b'x'; 99]);
            out.push(b"\n");
        }
        assert!(out.scrollback.len() <= SCROLLBACK * 2);
        assert!(out.scrollback.len() > SCROLLBACK / 2);
    }
}
