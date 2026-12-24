/// What the program is given on standard input, read by lines, words and numbers.
#[derive(Default)]
pub struct Input {
    line: String,
    at: usize,
}

#[allow(dead_code)]
impl Input {
    pub fn new() -> Input {
        Input::default()
    }

    /// Reads another line once this one is used up; false at the end.
    fn more(&mut self) -> bool {
        if self.at < self.line.len() {
            return true;
        }
        self.line.clear();
        self.at = 0;
        flush(); // buffered
        std::io::stdin().read_line(&mut self.line).is_ok_and(|n| n > 0)
    }

    /// Finds the next word, and gives where it ends.
    fn word(&mut self) -> Option<usize> {
        loop {
            if !self.more() {
                return None;
            }
            let rest = &self.line[self.at..];
            match rest.find(|c: char| !c.is_whitespace()) {
                Some(start) => {
                    let end = rest[start..].find(char::is_whitespace).map_or(rest.len(), |n| start + n);
                    self.at += start;
                    return Some(self.at + end - start);
                }
                // The end of the line stays, for `next_line`, unless another line follows.
                None => self.at = self.line.len(),
            }
        }
    }

    fn peek(&mut self) -> Option<&str> {
        let at = self.at;
        let line = self.line.clone();
        let end = self.word();
        if end.is_none() {
            (self.at, self.line) = (at, line);
        }
        end.map(|end| &self.line[self.at..end])
    }

    fn take<T: std::str::FromStr>(&mut self) -> Option<T> {
        let end = self.word()?;
        let value = self.line[self.at..end].parse().ok()?;
        self.at = end;
        Some(value)
    }

    pub fn has_line(&mut self) -> bool {
        self.more()
    }

    pub fn next_line(&mut self) -> Option<String> {
        if !self.more() {
            return None;
        }
        let rest = &self.line[self.at..];
        let line = rest.strip_suffix('\n').unwrap_or(rest);
        let line = line.strip_suffix('\r').unwrap_or(line).to_string();
        self.at = self.line.len();
        Some(line)
    }

    pub fn has_word(&mut self) -> bool {
        self.peek().is_some()
    }

    pub fn has_i32(&mut self) -> bool {
        self.peek().is_some_and(|w| w.parse::<i32>().is_ok())
    }

    pub fn has_f64(&mut self) -> bool {
        self.peek().is_some_and(|w| w.parse::<f64>().is_ok())
    }

    pub fn next_word(&mut self) -> Option<String> {
        self.take()
    }

    pub fn next_i32(&mut self) -> Option<i32> {
        self.take()
    }

    pub fn next_i64(&mut self) -> Option<i64> {
        self.take()
    }

    pub fn next_f64(&mut self) -> Option<f64> {
        self.take()
    }
}
