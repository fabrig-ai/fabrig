//! The amount and cadence read by ctl and by a role file (temper/docs/design/protocol/role-file.md, 2 and 5).
use jig_domain_contract::ops::Cadence;
use skein_lib::{Duration, Wall, bytes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CadenceFault {
    Form,
    Time,
    Period,
}

/// Read the UTC anchor and fixed period. `allow_minutes` keeps ctl's `m` suffix.
/// # Errors
/// Refuses a missing separator, an invalid UTC minute or a period outside one hour to 366 days.
pub fn read_cadence(text: &[u8], allow_minutes: bool) -> Result<Cadence, CadenceFault> {
    let slash = bytes::find(text, b"/").ok_or(CadenceFault::Form)?;
    let (time, span) = text.split_at_checked(slash).expect("separator found");
    let anchor = read_deadline(time).ok_or(CadenceFault::Time)?;
    let period = read_period(span.strip_prefix(b"/").expect("split at the separator"), allow_minutes)
        .ok_or(CadenceFault::Period)?;
    let cadence = Cadence { anchor, period };
    if cadence.valid() { Ok(cadence) } else { Err(CadenceFault::Period) }
}

fn read_period(text: &[u8], allow_minutes: bool) -> Option<Duration> {
    let (unit, digits) = text.split_last()?;
    let seconds = match unit {
        b'm' if allow_minutes => 60,
        b'h' => 3_600,
        b'd' => 86_400,
        _ => return None,
    };
    Some(Duration::from_nanos(bytes::decimal(digits)?.checked_mul(seconds)?.checked_mul(1_000_000_000)?))
}

/// UTC Gregorian date to the minute, representable by Wall's nanoseconds.
#[must_use]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "four-digit years after 1970 and validated calendar fields bound every calendar intermediate"
)]
pub fn read_deadline(text: &[u8]) -> Option<Wall> {
    if text.len() != 17
        || text.get(4) != Some(&b'-')
        || text.get(7) != Some(&b'-')
        || text.get(10) != Some(&b'T')
        || text.get(13) != Some(&b':')
        || text.get(16) != Some(&b'Z')
    {
        return None;
    }
    let year = bytes::decimal(text.get(..4)?)?;
    let month = bytes::decimal(text.get(5..7)?)?;
    let day = bytes::decimal(text.get(8..10)?)?;
    let hour = bytes::decimal(text.get(11..13)?)?;
    let minute = bytes::decimal(text.get(14..16)?)?;
    if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let lengths = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if day == 0 || day > *lengths.get(usize::try_from(month.checked_sub(1)?).ok()?)? {
        return None;
    }
    let before = year.checked_sub(1)?;
    let mut days = (year - 1970).checked_mul(365)? + (before / 4 - 1969 / 4) - (before / 100 - 1969 / 100)
        + (before / 400 - 1969 / 400);
    for length in lengths.iter().take(usize::try_from(month.checked_sub(1)?).ok()?) {
        days = days.checked_add(*length)?;
    }
    let seconds = days
        .checked_add(day.checked_sub(1)?)?
        .checked_mul(86400)?
        .checked_add(hour.checked_mul(3600)?)?
        .checked_add(minute.checked_mul(60)?)?;
    Some(Wall::from_nanos(seconds.checked_mul(1_000_000_000)?))
}

/// An amount with at most two decimal places, in spend units.
#[must_use]
pub fn read_amount(text: &[u8]) -> Option<u64> {
    let Some(point) = bytes::find(text, b".") else { return bytes::decimal(text)?.checked_mul(100) };
    let whole = bytes::decimal(text.get(..point)?)?;
    let fraction = text.get(point.checked_add(1)?..)?;
    let digits = bytes::decimal(fraction)?;
    let hundredths = match fraction.len() {
        1 => digits.checked_mul(10)?,
        2 => digits,
        _ => return None,
    };
    whole.checked_mul(100)?.checked_add(hundredths)
}
