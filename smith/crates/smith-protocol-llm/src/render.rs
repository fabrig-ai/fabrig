//! Adapts the shared outcome renderer's failures to the LLM protocol boundary.
//! It holds no state. Contract: smith/docs/design/protocol/llm.md, section 5.

use alloc::boxed::Box;

use smith_domain::tools::{self, Namespace, Outcome, RenderError};

use crate::{Cause, Error, Refusal};

pub use tools::CUT_MARKER_BYTES;
pub(crate) use tools::{cut_text, size_refusal_bound};

/// Render workspace feedback, cutting its prefix with the exact omitted bytes.
/// The caller derives a bound large enough for the marker before admitting a
/// prompt. Cutting preserves the outcome's error flag and every UTF-8 boundary.
pub fn render_outcome(outcome: &Outcome, namespace: &Namespace, maximum: u32) -> Result<(Box<[u8]>, bool), Error> {
    match tools::render_outcome(outcome, namespace, maximum) {
        Ok(result) => Ok(result),
        Err(RenderError::Limit) => Err(Error::Limit),
        Err(RenderError::ReadLine) => Err(Error::Invalid { cause: Cause::Smith(Refusal::ReadLine) }),
    }
}
