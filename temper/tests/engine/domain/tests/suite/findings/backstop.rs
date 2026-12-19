//! Unheard finding deliveries are checked on their own clock.
use super::*;
mod clock;
use skein_lib::Duration;

const PACE: Duration = Duration::from_secs(30 * 60);
const SIGNAL: &[u8] = b"You hold ";
