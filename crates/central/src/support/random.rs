/// Random numbers from a seed: always the same ones, those of the 48-bit generator that the
/// program was written with.
#[derive(Clone)]
pub struct Random {
    state: i64,
    gaussian: Option<f64>,
}

#[allow(dead_code)]
impl Random {
    pub fn new(seed: i64) -> Random {
        Random { state: (seed ^ 0x5_DEEC_E66D) & ((1 << 48) - 1), gaussian: None }
    }

    #[inline]
    fn next(&mut self, bits: u32) -> i32 {
        self.state = self.state.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & ((1 << 48) - 1);
        (self.state >> (48 - bits)) as i32
    }

    pub fn next_i32(&mut self) -> i32 {
        self.next(32)
    }

    /// From 0 up to `end`.
    pub fn below(&mut self, end: i32) -> i32 {
        assert!(end > 0, "java.lang.IllegalArgumentException: bound must be positive");
        let mut bits = self.next(31);
        if end & (end - 1) == 0 {
            return ((end as i64 * bits as i64) >> 31) as i32;
        }
        loop {
            let value = bits % end;
            if bits.wrapping_sub(value).wrapping_add(end - 1) >= 0 {
                return value;
            }
            bits = self.next(31);
        }
    }

    pub fn between(&mut self, start: i32, end: i32) -> i32 {
        assert!(start < end, "java.lang.IllegalArgumentException: bound must be greater than origin");
        let mut value = self.next_i32();
        let n = end.wrapping_sub(start);
        if n > 0 && n & (n - 1) == 0 {
            return (value & (n - 1)) + start;
        }
        if n > 0 {
            let mut bits = (value as u32 >> 1) as i32;
            loop {
                let value = bits % n;
                if bits.wrapping_add(n - 1).wrapping_sub(value) >= 0 {
                    return value + start;
                }
                bits = (self.next_i32() as u32 >> 1) as i32;
            }
        }
        while value < start || value >= end {
            value = self.next_i32();
        }
        value
    }

    pub fn next_i64(&mut self) -> i64 {
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }

    pub fn next_f64(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1u64 << 53) as f64
    }

    pub fn next_f32(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }

    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }

    pub fn gaussian(&mut self) -> f64 {
        if let Some(value) = self.gaussian.take() {
            return value;
        }
        loop {
            let (a, b) = (2.0 * self.next_f64() - 1.0, 2.0 * self.next_f64() - 1.0);
            let s = a * a + b * b;
            if s < 1.0 && s != 0.0 {
                let scale = (-2.0 * s.ln() / s).sqrt();
                self.gaussian = Some(b * scale);
                return a * scale;
            }
        }
    }
}
