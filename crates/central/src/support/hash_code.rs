/// The hash that the program's first language gives a value, which it can show, and by which its
/// hash tables order their keys.
pub trait HashCode {
    fn hash_code(&self) -> i32;

    /// The order of two keys with the same hash in a long chain, if they have one.
    fn order(&self, _other: &Self) -> Ordering {
        Ordering::Equal
    }
}

impl HashCode for bool {
    #[inline]
    fn hash_code(&self) -> i32 {
        if *self { 1231 } else { 1237 }
    }
}

impl HashCode for i8 {
    #[inline]
    fn hash_code(&self) -> i32 {
        *self as i32
    }
}

impl HashCode for i16 {
    #[inline]
    fn hash_code(&self) -> i32 {
        *self as i32
    }
}

impl HashCode for i32 {
    #[inline]
    fn hash_code(&self) -> i32 {
        *self
    }
}

impl HashCode for usize {
    #[inline]
    fn hash_code(&self) -> i32 {
        *self as i32
    }
}

impl HashCode for i64 {
    #[inline]
    fn hash_code(&self) -> i32 {
        (*self ^ (*self as u64 >> 32) as i64) as i32
    }

    fn order(&self, other: &i64) -> Ordering {
        self.cmp(other)
    }
}

impl HashCode for char {
    #[inline]
    fn hash_code(&self) -> i32 {
        *self as i32
    }
}

impl HashCode for f32 {
    #[inline]
    fn hash_code(&self) -> i32 {
        if self.is_nan() { 0x7fc0_0000 } else { self.to_bits() as i32 }
    }
}

impl HashCode for f64 {
    #[inline]
    fn hash_code(&self) -> i32 {
        (if self.is_nan() { 0x7ff8_0000_0000_0000 } else { self.to_bits() as i64 }).hash_code()
    }
}

impl HashCode for str {
    #[inline]
    fn hash_code(&self) -> i32 {
        self.encode_utf16().fold(0, |h: i32, c| h.wrapping_mul(31).wrapping_add(c as i32))
    }

    fn order(&self, other: &str) -> Ordering {
        self.encode_utf16().cmp(other.encode_utf16())
    }
}

impl HashCode for String {
    #[inline]
    fn hash_code(&self) -> i32 {
        self.as_str().hash_code()
    }

    fn order(&self, other: &String) -> Ordering {
        self.as_str().order(other)
    }
}

impl<T: HashCode + ?Sized> HashCode for &T {
    fn hash_code(&self) -> i32 {
        (**self).hash_code()
    }

    fn order(&self, other: &Self) -> Ordering {
        (**self).order(other)
    }
}

impl<T: HashCode> HashCode for Option<T> {
    fn hash_code(&self) -> i32 {
        self.as_ref().map_or(0, T::hash_code)
    }
}

impl<T: HashCode> HashCode for [T] {
    fn hash_code(&self) -> i32 {
        self.iter().fold(1, |h: i32, x| h.wrapping_mul(31).wrapping_add(x.hash_code()))
    }
}

impl<T: HashCode> HashCode for Vec<T> {
    fn hash_code(&self) -> i32 {
        self.as_slice().hash_code()
    }
}

impl<K: HashCode, V: HashCode> HashCode for (K, V) {
    fn hash_code(&self) -> i32 {
        self.0.hash_code() ^ self.1.hash_code()
    }
}

/// The type of values that no run of the program has.
impl HashCode for std::convert::Infallible {
    fn hash_code(&self) -> i32 {
        match *self {}
    }
}
