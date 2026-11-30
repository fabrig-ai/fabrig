//! Spend units printed as an amount.
use skein_lib::Decimal;

/// A hundred spend units to a whole amount, always with two decimals.
#[derive(Clone, Copy, Debug)]
pub struct SpendAmount {
    whole: Decimal,
    fraction: [u8; 3],
}

impl SpendAmount {
    #[must_use]
    pub fn of(units: u64) -> Self {
        let whole = Decimal::of(units.checked_div(100).expect("nonzero divisor"));
        let tail = units.checked_rem(100).expect("nonzero divisor");
        let tens = tail.checked_div(10).expect("nonzero divisor");
        let ones = tail.checked_rem(10).expect("nonzero divisor");
        Self { whole, fraction: [b'.', digit(tens), digit(ones)] }
    }

    #[must_use]
    pub fn parts(&self) -> [&[u8]; 2] {
        [self.whole.as_bytes(), &self.fraction]
    }
}

fn digit(value: u64) -> u8 {
    b'0'.checked_add(u8::try_from(value).expect("one digit")).expect("ASCII digit")
}
