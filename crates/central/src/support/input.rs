/// What the program is given on standard input, read by lines, words and numbers.
#[derive(Default)]
pub struct Input {
    /// What was read and is not used up yet: whole lines, from `at` on.
    text: String,
    at: usize,
}

impl Input {
    pub fn new() -> Input {
        Input::default()
    }

    /// Reads another line; false at the end.
    fn read(&mut self) -> bool {
        if self.at == self.text.len() {
            self.text.clear();
            self.at = 0;
        }
        std::io::stdin().read_line(&mut self.text).is_ok_and(|n| n > 0)
    }

    /// Finds where the next word starts and ends, and leaves what is before it.
    fn word(&mut self) -> Option<(usize, usize)> {
        let mut from = self.at;
        loop {
            let rest = &self.text[from..];
            if let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
                let end = rest[start..].find(char::is_whitespace).map_or(rest.len(), |n| start + n);
                return Some((from + start, from + end));
            }
            from = self.text.len() - self.at;
            if !self.read() {
                return None;
            }
            from += self.at;
        }
    }

    fn is<T: std::str::FromStr>(&mut self) -> bool {
        self.word().is_some_and(|(start, end)| self.text[start..end].parse::<T>().is_ok())
    }

    fn take<T: std::str::FromStr>(&mut self) -> Option<T> {
        let (start, end) = self.word()?;
        let value = self.text[start..end].parse().ok()?;
        self.at = end;
        Some(value)
    }

    pub fn has_line(&mut self) -> bool {
        self.at < self.text.len() || self.read()
    }

    pub fn line(&mut self) -> Option<String> {
        if !self.has_line() {
            return None;
        }
        let rest = &self.text[self.at..];
        let end = rest.find('\n').map_or(rest.len(), |n| n + 1);
        let line = rest[..end].strip_suffix('\n').unwrap_or(&rest[..end]);
        let line = line.strip_suffix('\r').unwrap_or(line).to_string();
        self.at += end;
        Some(line)
    }

    pub fn next_line(&mut self) -> Option<String> {
        self.line()
    }

    pub fn has_word(&mut self) -> bool {
        self.word().is_some()
    }

    pub fn has_i32(&mut self) -> bool {
        self.is::<i32>()
    }

    pub fn has_f64(&mut self) -> bool {
        self.is::<f64>()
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
