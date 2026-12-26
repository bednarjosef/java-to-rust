/// Random numbers from a seed: always the same ones, those of the 48-bit generator that the
/// program was written with.
#[derive(Clone)]
pub struct Random {
    state: i64,
    /// The second of a pair, until it is asked for.
    #[allow(dead_code)]
    gaussian: Option<f64>,
}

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
    pub fn below<N: TryInto<i32> + TryFrom<i32>>(&mut self, end: N) -> N {
        let end = end.try_into().ok().filter(|&end| end > 0).expect("bound must be positive");
        let bits = self.next(31);
        let value = if end & (end - 1) == 0 { ((end as i64 * bits as i64) >> 31) as i32 } else { self.rest(bits, end) };
        N::try_from(value).ok().expect("less than the bound")
    }

    /// What is left of `bits` by `end`, or of other bits where some of the rests would be rarer.
    fn rest(&mut self, mut bits: i32, end: i32) -> i32 {
        while bits.wrapping_sub(bits % end).wrapping_add(end - 1) < 0 {
            bits = self.next(31);
        }
        bits % end
    }

    pub fn between(&mut self, start: i32, end: i32) -> i32 {
        assert!(start < end, "bound must be greater than origin");
        let mut value = self.next_i32();
        let n = end.wrapping_sub(start);
        if n & n.wrapping_sub(1) == 0 {
            return (value & n.wrapping_sub(1)) + start;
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
}
