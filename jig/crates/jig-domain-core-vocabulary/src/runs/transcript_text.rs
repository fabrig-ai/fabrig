//! Loaded transcript rows.

use crate::TurnRecord;
use alloc::boxed::Box;

/// A loaded stored turn and its protocol-rendered UTF-8 text; never stored together.
pub type TranscriptRow = (TurnRecord, Option<Box<[u8]>>);
