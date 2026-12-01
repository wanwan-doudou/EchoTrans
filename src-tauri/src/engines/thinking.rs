#[derive(Clone, Copy)]
enum Code {
    Inline(usize),
    Fence(u8, usize),
}
#[derive(Default)]
pub(super) struct Thinking {
    pending: String,
    reasoning: bool,
    code: Option<Code>,
    mark: Option<(u8, usize, bool)>,
    possible_close: bool,
    indent: u8,
    line_started: bool,
}
impl Thinking {
    fn end_mark(&mut self) {
        let Some((b, n, at_start)) = self.mark.take() else {
            return;
        };
        match self.code {
            Some(Code::Fence(mark, min)) if at_start && mark == b && n >= min => {
                self.possible_close = true
            }
            Some(Code::Inline(len)) if b == b'`' && n == len => self.code = None,
            None if at_start && n >= 3 => self.code = Some(Code::Fence(b, n)),
            None if b == b'`' && self.indent < 4 => self.code = Some(Code::Inline(n)),
            _ => {}
        }
    }
    pub fn push(&mut self, chunk: &str, eof: bool) -> (String, String) {
        self.pending.push_str(chunk);
        let input = std::mem::take(&mut self.pending);
        let (mut text, mut reasoning) = (String::new(), String::new());
        let mut i = 0;
        while i < input.len() {
            let rest = &input[i..];
            let b = rest.as_bytes()[0];
            if self.mark.is_some_and(|(mark, _, _)| mark != b) {
                self.end_mark();
            }
            if self.possible_close && !matches!(b, b' ' | b'\t') {
                if matches!(b, b'\r' | b'\n') {
                    self.code = None;
                }
                self.possible_close = false;
            }
            let out = if self.reasoning {
                &mut reasoning
            } else {
                &mut text
            };
            if matches!(b, b'`' | b'~') {
                let n = rest.bytes().take_while(|&x| x == b).count();
                let mark = self
                    .mark
                    .get_or_insert((b, 0, !self.line_started && self.indent <= 3));
                mark.1 += n;
                out.push_str(&rest[..n]);
                self.line_started = true;
                i += n;
                continue;
            }
            if b == b'<' && self.code.is_none() && self.indent < 4 {
                let tag = if self.reasoning {
                    "</think>"
                } else {
                    "<think>"
                };
                if rest.starts_with(tag) {
                    self.reasoning = !self.reasoning;
                    i += tag.len();
                    continue;
                }
                if !eof && tag.starts_with(rest) {
                    self.pending.push_str(rest);
                    break;
                }
            }
            let c = rest.chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
            match c {
                '\r' | '\n' => {
                    self.indent = 0;
                    self.line_started = false;
                }
                ' ' if !self.line_started => self.indent = self.indent.saturating_add(1),
                '\t' if !self.line_started => self.indent = 4,
                _ => self.line_started = true,
            }
        }
        if eof {
            self.end_mark();
        }
        (text, reasoning)
    }
}

#[derive(Default)]
pub(super) struct SecretFilter {
    pending: String,
}
impl SecretFilter {
    // 上游网关可能回显鉴权头。将可能跨增量的密钥前缀留在后端。
    pub fn push(&mut self, chunk: String, key: Option<&str>, done: bool) -> String {
        let Some(key) = key.filter(|s| !s.is_empty()) else {
            return chunk;
        };
        let mut buf = std::mem::take(&mut self.pending);
        buf.push_str(&chunk);
        let mut out = String::new();
        let mut pos = 0;
        for (i, _) in buf.match_indices(key) {
            out.push_str(&buf[pos..i]);
            out.push_str("•••");
            pos = i + key.len();
        }
        let remaining = &buf[pos..];
        let start = remaining.len().saturating_sub(key.len() - 1);
        let keep = if done {
            None
        } else {
            remaining
                .char_indices()
                .skip_while(|(i, _)| *i < start)
                .find(|(i, _)| key.starts_with(&remaining[*i..]))
                .map(|(i, _)| i)
        };
        let split = keep.unwrap_or(remaining.len());
        out.push_str(&remaining[..split]);
        self.pending.push_str(&remaining[split..]);
        out
    }
}
