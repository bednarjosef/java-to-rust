/// What the program is given on standard input, read by lines, words and numbers.
#[derive(Default)]
pub struct Input {
    /// The lines that were read and are not used up.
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
        flush(); // buffered
        std::io::stdin().read_line(&mut self.text).is_ok_and(|n| n > 0)
    }

    /// Where the next word is. The spaces and the ends of lines before it stay, for `next_line`.
    fn word(&mut self) -> Option<std::ops::Range<usize>> {
        let mut spaces = 0;
        loop {
            let rest = &self.text[self.at + spaces..];
            if let Some(n) = rest.find(|c| !is_space(c)) {
                let start = self.at + spaces + n;
                let end = rest[n..].find(is_space).map_or(self.text.len(), |len| start + len);
                return Some(start..end);
            }
            spaces = self.text.len() - self.at;
            if !self.read() {
                return None;
            }
        }
    }

    fn number<T: std::str::FromStr>(&mut self) -> Option<(T, usize)> {
        let word = self.word()?;
        Some((read_number(&self.text[word.clone()])?, word.end))
    }

    /// Reads a number. Where there is another word, that word stays, but the spaces before it are
    /// used up.
    fn take<T: std::str::FromStr>(&mut self) -> Option<T> {
        let number = self.number();
        self.at = match (&number, self.word()) {
            (Some((_, end)), _) => *end,
            (None, word) => word.map_or(self.text.len(), |w| w.start),
        };
        number.map(|(value, _)| value)
    }

    pub fn has_line(&mut self) -> bool {
        self.at < self.text.len() || self.read()
    }

    pub fn next_line(&mut self) -> Option<String> {
        self.until(&['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
    }

    /// The next line for a program that reads only lines: fewer characters end one.
    pub fn line(&mut self) -> Option<String> {
        self.until(&['\n', '\r'])
    }

    fn until(&mut self, ends: &[char]) -> Option<String> {
        if !self.has_line() {
            return None;
        }
        let rest = &self.text[self.at..];
        let end = rest.find(ends).unwrap_or(rest.len());
        let (line, after) = rest.split_at(end);
        let line = line.to_string();
        let mark = if after.starts_with("\r\n") { 2 } else { after.chars().next().map_or(0, char::len_utf8) };
        self.at += end + mark;
        Some(line)
    }

    pub fn has_word(&mut self) -> bool {
        self.word().is_some()
    }

    pub fn has_i32(&mut self) -> bool {
        self.number::<i32>().is_some()
    }

    pub fn has_f64(&mut self) -> bool {
        self.number::<f64>().is_some()
    }

    pub fn next_word(&mut self) -> Option<String> {
        let word = self.word().unwrap_or(self.text.len()..self.text.len());
        self.at = word.end;
        (!word.is_empty()).then(|| self.text[word].to_string())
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

/// A number, whose thousands can have commas between them.
fn read_number<T: std::str::FromStr>(word: &str) -> Option<T> {
    let size = word.strip_prefix(['+', '-']).unwrap_or(word);
    if size.starts_with(|c: char| c.is_ascii_alphabetic()) && !matches!(size, "NaN" | "Infinity") {
        return None;
    }
    let (whole, rest) = size.split_at(size.find(['.', 'e', 'E']).unwrap_or(size.len()));
    if let Some((first, groups)) = whole.split_once(',') {
        let lengths = (1..4).contains(&first.len()) && groups.split(',').all(|g| g.len() == 3);
        if !lengths || first.starts_with('0') {
            return None;
        }
    }
    if rest.contains(',') { None } else { word.replace(',', "").parse().ok() }
}
