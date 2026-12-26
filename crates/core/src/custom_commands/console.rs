//! What a running command prints, on its way to the window that shows it.

/// Bytes into text, whole lines first, so no character is ever cut in two.
#[derive(Default)]
pub struct Decoder {
    pending: Vec<u8>,
}
/// A line this long is shown before it ends.
const UNENDED: usize = 4 * 1024;

impl Decoder {
    pub fn append(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
    }
    /// The start of a character alone is no text yet, so it is nothing to wake up for.
    pub fn can_flush(&self) -> bool {
        self.whole() > 0
    }
    /// `force` gives up a line that hasn't ended: at the exit, or a question waiting for an answer.
    pub fn take(&mut self, force: bool) -> Option<String> {
        let ended = self.pending.iter().rposition(|b| *b == b'\n').map(|i| i + 1);
        let end = match ended {
            Some(end) => end,
            None if force || self.pending.len() >= UNENDED => self.whole(),
            None => return None,
        };
        self.cut(end)
    }
    /// Nothing can complete a character once the command is gone, so its bytes are shown as they are.
    pub fn rest(&mut self) -> Option<String> {
        self.cut(self.pending.len())
    }
    fn cut(&mut self, end: usize) -> Option<String> {
        let bytes: Vec<u8> = self.pending.drain(..end).collect();
        // Any byte is a character in Latin-1, so other encodings still reach the reader.
        (end > 0).then(|| String::from_utf8(bytes).unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect()))
    }
    /// How far whole characters go.
    fn whole(&self) -> usize {
        let p = &self.pending;
        let tail = p.iter().rev().take(3).take_while(|b| **b & 0xC0 == 0x80).count();
        let Some(lead) = p.len().checked_sub(tail + 1) else { return p.len() };
        let width = match p[lead] {
            // Nothing from F5 up ever begins a character.
            0xF5.. => 1,
            0xF0.. => 4,
            0xE0.. => 3,
            0xC0.. => 2,
            _ => 1,
        };
        if tail + 1 >= width { p.len() } else { lead }
    }
}

/// Windows' console paints a screen: it moves its cursor where a program printed spaces or empty lines.
/// This turns that back into text with colours, where a carriage return starts its line over.
pub struct Screen {
    width: usize,
    height: usize,
    /// The line being written: each character with the colours it was printed in.
    line: Vec<(char, String)>,
    /// Where the next character goes, on the screen.
    row: usize,
    col: usize,
    /// Where the screen's row starts in `line`, which may be wider than the screen.
    start: usize,
    colours: String,
    /// The line on show no longer matches.
    stale: bool,
    /// The line filled its row to the end, and may yet turn out to go on in the next one.
    held: bool,
    /// A sequence that has not all arrived yet.
    partial: String,
}

impl Screen {
    pub fn new(width: usize, height: usize) -> Self {
        let line = vec![];
        Self { width, height, line, row: 0, col: 0, start: 0, colours: String::new(), stale: false, held: false, partial: String::new() }
    }

    pub fn feed(&mut self, text: &str) -> String {
        let text = std::mem::take(&mut self.partial) + text;
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some(c) = rest.chars().next() {
            if c == '\x1b' {
                match sequence(rest) {
                    None => {
                        self.partial = rest.into();
                        break;
                    }
                    Some((control, after)) => {
                        rest = after;
                        self.control(control, &mut out);
                    }
                }
                continue;
            }
            rest = &rest[c.len_utf8()..];
            match c {
                '\r' => self.col = 0,
                '\n' => self.end_line(&mut out),
                '\x08' => self.col = self.col.saturating_sub(1),
                '\t' => self.col = (self.col / 8 + 1) * 8,
                c if c.is_control() => {}
                c => self.print(c, &mut out),
            }
        }
        self.settle(&mut out);
        out
    }

    fn release(&mut self, out: &mut String) {
        if std::mem::take(&mut self.held) {
            out.push('\n');
            self.line.clear();
            self.start = 0;
        }
    }
    fn print(&mut self, c: char, out: &mut String) {
        self.release(out);
        let wide = columns(c);
        if self.col + wide > self.width {
            // The same line goes on in the next row.
            self.start += self.width;
            self.row = (self.row + 1).min(self.height - 1);
            self.col = 0;
        }
        let at = self.start + self.col;
        while self.line.len() < at {
            self.line.push((' ', String::new()));
            if !self.stale {
                out.push(' ');
            }
        }
        let cell = (c, self.colours.clone());
        if at == self.line.len() {
            self.line.push(cell);
            if !self.stale {
                out.push(c);
            }
        } else if self.line[at] != cell {
            self.line[at] = cell;
            self.stale = true;
        }
        for i in 1..wide {
            // The second half of a wide character takes a place but no text.
            match self.line.get_mut(at + i) {
                Some(cell) => *cell = ('\0', self.colours.clone()),
                None => self.line.push(('\0', self.colours.clone())),
            }
        }
        self.col += wide;
    }
    fn end_line(&mut self, out: &mut String) {
        self.release(out);
        self.settle(out);
        self.held = self.line.len() == self.start + self.width;
        if !self.held {
            out.push('\n');
            self.line.clear();
            self.start = 0;
        }
        self.row = (self.row + 1).min(self.height - 1);
    }
    /// Writes the line over where it was changed behind its end.
    fn settle(&mut self, out: &mut String) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        out.push('\r');
        let mut colours = None;
        for (c, own) in self.line.iter().filter(|c| c.0 != '\0') {
            if colours != Some(own) {
                out.push_str("\x1b[0m");
                out.push_str(own);
                colours = Some(own);
            }
            out.push(*c);
        }
        out.push_str("\x1b[0m");
        out.push_str(&self.colours);
    }
    fn go_to(&mut self, row: usize, col: usize, out: &mut String) {
        if self.held && row + 1 == self.row && col + 1 == self.width {
            // Back to the end of the full row: the line goes on.
            (self.held, self.row, self.col) = (false, row, col);
            return;
        }
        self.release(out);
        if row > self.row {
            for _ in self.row..row {
                self.end_line(out);
            }
        } else if row < self.row && !self.line.is_empty() {
            // Lines above are written already, so what is painted over them follows instead.
            self.end_line(out);
        }
        self.row = row;
        self.col = col;
    }

    fn control(&mut self, body: &str, out: &mut String) {
        let Some(kind) = body.strip_prefix('[').and_then(|b| b.chars().last()) else { return };
        let numbers = &body[1..body.len() - 1];
        let n = |i: usize| numbers.split(';').nth(i).and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0);
        let one = n(0).unwrap_or(1);
        if matches!(kind, 'K' | 'X') {
            self.release(out);
        }
        let at = self.start + self.col;
        match kind {
            'm' => {
                let resets = numbers.split(';').next().is_none_or(|n| n.is_empty() || n == "0");
                if resets {
                    self.colours.clear();
                }
                if !(resets && numbers.len() < 2) {
                    self.colours += &format!("\x1b{body}");
                }
                if !self.stale {
                    out.push_str(&format!("\x1b{body}"));
                }
            }
            'H' | 'f' => self.go_to(one - 1, n(1).unwrap_or(1) - 1, out),
            'G' => self.col = one - 1,
            'C' => self.col += one,
            'D' => self.col = self.col.saturating_sub(one),
            'A' => self.go_to(self.row.saturating_sub(one), self.col, out),
            'B' => self.go_to(self.row + one, self.col, out),
            'K' if n(0).is_none() && at < self.line.len() => {
                self.line.truncate(at);
                self.stale = true;
            }
            'X' if at < self.line.len() => {
                if at + one >= self.line.len() {
                    self.line.truncate(at);
                } else {
                    self.line[at..at + one].fill((' ', String::new()));
                }
                self.stale = true;
            }
            _ => {}
        }
    }
}

/// Splits the control sequence `text` starts with from what follows. None while it hasn't all arrived.
fn sequence(text: &str) -> Option<(&str, &str)> {
    let body = &text[1..];
    let end = match body.chars().next()? {
        '[' => body[1..].find(|c: char| ('@'..='~').contains(&c)).map(|i| i + 2)?,
        // A title or a link, up to its bell or `ESC \`.
        ']' | 'P' | '_' | '^' => {
            let bell = body.find('\x07').map(|i| i + 1);
            let close = body.find("\x1b\\").map(|i| i + 2);
            return bell.into_iter().chain(close).min().map(|end| ("]", &body[end..]));
        }
        '(' | ')' | '#' | '%' => 1 + body[1..].chars().next()?.len_utf8(),
        c => c.len_utf8(),
    };
    Some((&body[..end], &body[end..]))
}
/// How many places a character takes on the screen.
fn columns(c: char) -> usize {
    let wide = matches!(c as u32,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F | 0x1F900..=0x1F9FF | 0x20000..=0x3FFFD);
    1 + wide as usize
}
