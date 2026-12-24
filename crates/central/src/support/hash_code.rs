/// The hash that the program's first language gives a value, which it can show, and by which its
/// hash tables order their keys.
pub trait HashCode {
    fn hash_code(&self) -> i32;

    /// The order of two keys with the same hash in a long chain, if they have one.
    fn order(&self, _other: &Self) -> Ordering {
        Ordering::Equal
    }
}

macro_rules! hash_codes {
    ($($type:ty: |$x:ident| $code:expr;)*) => {$(
        impl HashCode for $type {
            #[inline]
            fn hash_code(&self) -> i32 {
                let $x = self;
                $code
            }
        }
    )*};
}

hash_codes! {
    bool: |x| if *x { 1231 } else { 1237 };
    i8: |x| *x as i32;
    i16: |x| *x as i32;
    i32: |x| *x;
    char: |x| *x as i32;
    f32: |x| if x.is_nan() { 0x7fc0_0000 } else { x.to_bits() as i32 };
    f64: |x| (if x.is_nan() { 0x7ff8_0000_0000_0000 } else { x.to_bits() as i64 }).hash_code();
}

impl HashCode for i64 {
    #[inline]
    fn hash_code(&self) -> i32 {
        (self ^ (*self as u64 >> 32) as i64) as i32
    }

    fn order(&self, other: &i64) -> Ordering {
        self.cmp(other)
    }
}

impl HashCode for str {
    fn hash_code(&self) -> i32 {
        self.encode_utf16().fold(0, |h: i32, c| h.wrapping_mul(31).wrapping_add(c as i32))
    }

    fn order(&self, other: &str) -> Ordering {
        self.encode_utf16().cmp(other.encode_utf16())
    }
}

impl HashCode for String {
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
