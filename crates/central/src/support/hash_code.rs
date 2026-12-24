/// The hash that the program's first language gives a value, which it can show, and by which its
/// hash tables order their keys.
pub trait HashCode {
    fn hash_code(&self) -> i32;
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
    i64: |x| (*x ^ (*x as u64 >> 32) as i64) as i32;
    char: |x| *x as i32;
    f32: |x| if x.is_nan() { 0x7fc0_0000 } else { x.to_bits() as i32 };
    f64: |x| (if x.is_nan() { 0x7ff8_0000_0000_0000 } else { x.to_bits() as i64 }).hash_code();
    str: |x| x.encode_utf16().fold(0, |h: i32, c| h.wrapping_mul(31).wrapping_add(c as i32));
    String: |x| x.as_str().hash_code();
}

impl<T: HashCode + ?Sized> HashCode for &T {
    fn hash_code(&self) -> i32 {
        (**self).hash_code()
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
