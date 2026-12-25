/// Values that have a text as the program would write them itself: `['a', 1.5, True, None]`.
pub trait Literal {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result;
}

pub struct Written<'a, T: ?Sized>(&'a T);

pub fn literal<T: Literal + ?Sized>(value: &T) -> Written<'_, T> {
    Written(value)
}

impl<T: Literal + ?Sized> fmt::Display for Written<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if f.width().is_some() || f.sign_plus() {
            let text = format!("{self}");
            let plus = f.sign_plus() && !text.starts_with('-');
            return f.pad(&if plus { format!("+{text}") } else { text });
        }
        self.0.spell(f)
    }
}

impl Literal for i64 {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self}")
    }
}

impl Literal for bool {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(if *self { "True" } else { "False" })
    }
}

impl Literal for f64 {
    /// The shortest number that reads as the same: `1.0`, `1e+16`, `1.5e-05`.
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let size = self.abs();
        if self.is_nan() {
            return f.write_str("nan");
        }
        if size == 0.0 || size.is_infinite() || (1e-4..1e16).contains(&size) {
            return write!(f, "{self:?}");
        }
        let text = format!("{self:e}");
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let (sign, exponent) = exponent.strip_prefix('-').map_or(('+', exponent), |e| ('-', e));
        write!(f, "{digits}e{sign}{exponent:0>2}")
    }
}

impl Literal for str {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let quote = if self.contains('\'') && !self.contains('"') { '"' } else { '\'' };
        write!(f, "{quote}")?;
        for c in self.chars() {
            match c {
                '\\' => f.write_str("\\\\")?,
                '\n' => f.write_str("\\n")?,
                '\r' => f.write_str("\\r")?,
                '\t' => f.write_str("\\t")?,
                c if c == quote => write!(f, "\\{c}")?,
                c if c < ' ' || c == '\u{7f}' => write!(f, "\\x{:02x}", c as u32)?,
                c => write!(f, "{c}")?,
            }
        }
        write!(f, "{quote}")
    }
}

impl Literal for String {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.as_str().spell(f)
    }
}

impl Literal for char {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.encode_utf8(&mut [0; 4]).spell(f)
    }
}

impl<T: Literal + ?Sized> Literal for &T {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        (**self).spell(f)
    }
}

impl<T: Literal> Literal for Option<T> {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Some(value) => value.spell(f),
            None => f.write_str("None"),
        }
    }
}

fn write_items<T: Literal>(f: &mut fmt::Formatter, items: impl Iterator<Item = T>) -> fmt::Result {
    for (i, item) in items.enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        item.spell(f)?;
    }
    Ok(())
}

impl<T: Literal> Literal for [T] {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[")?;
        write_items(f, self.iter())?;
        f.write_str("]")
    }
}

impl<T: Literal> Literal for Vec<T> {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.as_slice().spell(f)
    }
}

impl<T: Literal> Literal for VecDeque<T> {
    fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("deque([")?;
        write_items(f, self.iter())?;
        f.write_str("])")
    }
}

macro_rules! tuples {
    ($($($name:ident $at:tt)+;)*) => {$(
        impl<$($name: Literal),+> Literal for ($($name,)+) {
            fn spell(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("(")?;
                $(
                    if $at > 0 {
                        f.write_str(", ")?;
                    }
                    self.$at.spell(f)?;
                )+
                f.write_str(if [$($at),+].len() == 1 { ",)" } else { ")" })
            }
        }
    )*};
}

tuples!(A 0; A 0 B 1; A 0 B 1 C 2; A 0 B 1 C 2 D 3; A 0 B 1 C 2 D 3 E 4; A 0 B 1 C 2 D 3 E 4 F 5;);

/// `{'a': 1, 'b': 2}`.
pub fn write_pairs<'a, K: Literal + 'a, V: Literal + 'a>(
    f: &mut fmt::Formatter,
    pairs: impl Iterator<Item = (&'a K, &'a V)>,
) -> fmt::Result {
    f.write_str("{")?;
    for (i, (key, value)) in pairs.enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        key.spell(f)?;
        f.write_str(": ")?;
        value.spell(f)?;
    }
    f.write_str("}")
}
