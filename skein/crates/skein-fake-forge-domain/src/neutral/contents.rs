//! Neutral branch, history and content calls.

use skein_forge::api::{Answer, Error, Op};

use super::Bounds;
use crate::api as raw;
use crate::{Config, Domain};

#[derive(Debug)]
pub(super) enum View {}

pub(super) fn prepare(_op: Op, _bounds: Bounds, _config: &Config) -> Result<(raw::Op, View), Error> {
    Err(Error::Refused)
}

pub(super) fn answer(
    view: View,
    _answer: raw::Answer,
    _bounds: Bounds,
    _actor: u64,
    _repository: &[u8],
    _domain: &Domain,
    _config: &Config,
) -> Result<Answer, Error> {
    match view {}
}
