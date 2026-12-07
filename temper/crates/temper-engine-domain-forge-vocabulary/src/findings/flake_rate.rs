//! A flake's Wilson trial count (temper/docs/design/domain/finding-proofs.md, 10).

const FRACTION_BITS: u32 = 96;
const HALF_BITS: u32 = FRACTION_BITS / 2;
const ONE: u128 = 1 << FRACTION_BITS;
const HALF_MASK: u128 = (1 << HALF_BITS) - 1;

/// The fewest clean trials with (1 - p)^k < 0.05, where p is Wilson's
/// lower 95% bound (z = 1.96). No opportunities means no count. A count
/// too large to represent (including at zero failures) caps at `u32::MAX`.
#[must_use]
pub fn flake_trials(failed: u32, opportunities: u32) -> Option<u32> {
    if opportunities == 0 {
        return None;
    }
    let chance = ONE.checked_sub(wilson_lower(failed.min(opportunities), opportunities)).expect("probability");
    if chance == ONE {
        return Some(u32::MAX);
    }
    let mut lo = 1_u32;
    let mut hi = u32::MAX;
    for _ in 0..u32::BITS {
        if lo == hi {
            break;
        }
        let k = lo.midpoint(hi);
        if power(chance, k).checked_mul(20).expect("fixed point times twenty") < ONE {
            hi = k;
        } else {
            lo = k.checked_add(1).expect("midpoint below upper bound");
        }
    }
    Some(lo)
}

fn wilson_lower(failed: u32, opportunities: u32) -> u128 {
    // Rationalize the lower bound to avoid subtracting nearly equal terms:
    // 2*C*f² / (n * (2*C*f + Z + sqrt(Z² + 4*Z*C*f*(n-f)/n))).
    // Z/C = 1.96². The root has 37 fractional bits; its radicand fits
    // in u128 since f*(n-f)/n <= n/4 and n <= u32::MAX.
    const C: u128 = 625;
    const Z: u128 = 2401;
    const ROOT_SCALE: u128 = 1 << 37;
    const SQUARED_SCALE: u128 = ROOT_SCALE * ROOT_SCALE;
    let f = u128::from(failed);
    let n = u128::from(opportunities);
    let scaled = (2 * C * ROOT_SCALE).checked_mul(f).expect("scaled failures");
    let spread = (4 * Z * C).checked_mul(f).expect("scaled spread");
    let spread = spread.checked_mul(n.saturating_sub(f)).expect("Wilson spread fits for u32 counts");
    let whole = spread.checked_div(n).expect("positive opportunities");
    let rest = spread.checked_rem(n).expect("positive opportunities");
    let whole = whole.checked_add(Z * Z).expect("radicand's whole part");
    let whole = whole.checked_mul(SQUARED_SCALE).expect("scaled whole part");
    let rest = rest.checked_mul(SQUARED_SCALE).expect("scaled remainder");
    let rest = rest.checked_div(n).expect("positive opportunities");
    let root = whole.checked_add(rest).expect("scaled Wilson radicand").isqrt();
    let numerator = scaled.checked_mul(f).expect("Wilson numerator");
    let center = scaled.checked_add(Z * ROOT_SCALE).expect("scaled center");
    let sum = center.checked_add(root).expect("scaled center plus root");
    let denominator = sum.checked_mul(n).expect("Wilson denominator");
    fraction(numerator, denominator)
}

fn fraction(mut numerator: u128, denominator: u128) -> u128 {
    let mut bits = 0;
    for _ in 0..FRACTION_BITS {
        bits <<= 1_u32;
        numerator <<= 1_u32; // Remainder below the denominator, which has fewer than 114 bits.
        if let Some(rest) = numerator.checked_sub(denominator) {
            numerator = rest;
            bits |= 1;
        }
    }
    bits
}

fn power(mut base: u128, mut exponent: u32) -> u128 {
    let mut product = ONE;
    for _ in 0..u32::BITS {
        if exponent == 0 {
            break;
        }
        if exponent & 1 != 0 {
            product = if product == ONE { base } else { multiply(product, base) };
        }
        base = multiply(base, base);
        exponent >>= 1_u32;
    }
    product
}

// Multiply two Q96 fractions by splitting at bit 48, retaining the high 96 bits.
fn multiply(a: u128, b: u128) -> u128 {
    let (a_hi, a_lo) = (a >> HALF_BITS, a & HALF_MASK);
    let (b_hi, b_lo) = (b >> HALF_BITS, b & HALF_MASK);
    let low = a_lo.checked_mul(b_lo).expect("48-bit factors");
    let cross_a = a_hi.checked_mul(b_lo).expect("48-bit factors");
    let cross_b = a_lo.checked_mul(b_hi).expect("48-bit factors");
    let cross = cross_a.checked_add(cross_b).expect("cross terms fit u128");
    let cross = cross.checked_add(low >> HALF_BITS).expect("cross terms with carry");
    let high = a_hi.checked_mul(b_hi).expect("48-bit factors");
    high.checked_add(cross >> HALF_BITS).expect("Q96 product")
}

#[cfg(test)]
#[path = "flake_rate_tests.rs"]
mod tests;
