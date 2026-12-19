//! Step-test fixtures.
//! Replay requests, recorded JSON edits and synthetic event records for benchmark tests.
//! Fixtures retain explicit inputs and expose no running agent state.

pub mod events;

pub mod json;

pub(crate) use crate::testing::request_fixture as request;
