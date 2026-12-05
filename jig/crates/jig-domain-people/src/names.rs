//! Project names and Unicode simple case folding (domain/model.md, 6.1).
pub use jig_domain_contract::ops::party::{NAME_BYTES, NameRule, name_rule};

mod fold;

/// The project name bound of the people store layout (protocol/store/keys.md, 1.4).
pub const STORED_NAME_BYTES: u32 = 64;

/// Whether two names are the same under Unicode simple case folding.
#[must_use]
pub fn same_name(a: &str, b: &str) -> bool {
    if a.chars().count() != b.chars().count() {
        return false;
    }
    for (a, b) in a.chars().zip(b.chars()) {
        if folded(a) != folded(b) {
            return false;
        }
    }
    true
}

fn folded(char: char) -> char {
    let mut low = 0_usize;
    let mut high = fold::FOLD.len();
    for _ in 0..usize::BITS {
        if low == high {
            break;
        }
        let half = high.checked_sub(low).expect("ordered search interval").checked_div(2).expect("nonzero divisor");
        let mid = low.checked_add(half).expect("table index");
        let &(key, value) = fold::FOLD.get(mid).expect("search interval within table");
        match key.cmp(&char) {
            core::cmp::Ordering::Equal => return value,
            core::cmp::Ordering::Less => low = mid.checked_add(1).expect("table index"),
            core::cmp::Ordering::Greater => high = mid,
        }
    }
    char
}
