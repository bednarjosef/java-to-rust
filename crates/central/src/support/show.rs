/// Values that have a text as part of a list or a map: `[a, b]`, `{k=v}`.
pub trait Show {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result;
}

pub struct Shown<'a, T: ?Sized>(&'a T);

pub fn show<T: Show + ?Sized>(value: &T) -> Shown<'_, T> {
    Shown(value)
}

impl<T: Show + ?Sized> fmt::Display for Shown<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.write(f)
    }
}

/// Types whose text is that of their `Display`.
macro_rules! shown {
    ($($type:ty),*) => {$(
        impl $crate::support::Show for $type {
            fn write(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                std::fmt::Display::fmt(self, f)
            }
        }
    )*};
}
pub(crate) use shown;

shown!(bool, char, i8, i16, i32, i64, str, String);

impl Show for f64 {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&decimal(*self), f)
    }
}

impl<T: Show + ?Sized> Show for &T {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        (**self).write(f)
    }
}

impl<T: Show> Show for Option<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Some(value) => value.write(f),
            None => f.write_str("null"),
        }
    }
}

impl<K: Show, V: Show> Show for (K, V) {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.write(f)?;
        f.write_str("=")?;
        self.1.write(f)
    }
}

fn write_all<T: Show>(f: &mut fmt::Formatter, items: impl Iterator<Item = T>, [open, close]: [&str; 2]) -> fmt::Result {
    f.write_str(open)?;
    for (i, item) in items.enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        item.write(f)?;
    }
    f.write_str(close)
}

impl<T: Show> Show for [T] {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}

impl<T: Show> Show for Vec<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}

impl<T: Show> Show for VecDeque<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}

impl<T: Show> Show for BTreeSet<T> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}

impl<K: Show, V: Show> Show for BTreeMap<K, V> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["{", "}"])
    }
}

impl<T: Show, S> Show for HashSet<T, S> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["[", "]"])
    }
}

impl<K: Show, V: Show, S> Show for HashMap<K, V, S> {
    fn write(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write_all(f, self.iter(), ["{", "}"])
    }
}
