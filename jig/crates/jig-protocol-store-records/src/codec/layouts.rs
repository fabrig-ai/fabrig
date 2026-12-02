//! Bounded scratch space for converting stored values (jig/docs/design/protocol/store/layouts.md, 7).
use skein_codec::layout::{Misconverted, Plan, Workspace};
use skein_lib::Buffer;

/// Workspace fitted at open beside the plans; the buffer grows only on
/// converted reads, up to the value bound (protocol/store/layouts.md, 7).
#[derive(Debug)]
pub struct ReadWork {
    workspace: Workspace,
    buffer: Buffer,
    bound: u32,
}
impl ReadWork {
    #[must_use]
    pub fn fit(workspace: Workspace, bound: u32) -> Self {
        Self { workspace, buffer: Buffer::with_capacity(0), bound }
    }
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.buffer.as_slice()
    }
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.buffer.capacity()
    }
    pub fn discard_buffer(&mut self) {
        self.buffer = Buffer::with_capacity(0);
    }
    pub fn convert(&mut self, plan: &Plan, value: &[u8]) -> Result<(), Misconverted> {
        if !self.workspace.fits(plan) {
            return Err(Misconverted::Room);
        }
        let length = u32::try_from(value.len()).unwrap_or(self.bound);
        let twice = length.checked_mul(2).unwrap_or(self.bound);
        let room = twice.checked_next_power_of_two().unwrap_or(self.bound).max(4096).min(self.bound);
        if self.buffer.capacity() < room {
            self.buffer = Buffer::with_capacity(room);
        }
        // Even a Room unrelated to output space stops at the bound: at most 32 doublings of a u32 capacity.
        for _ in 0..=u32::BITS {
            match plan.convert(value, &mut self.buffer, &mut self.workspace) {
                Err(Misconverted::Room) if self.buffer.capacity() < self.bound => {
                    let room = self.buffer.capacity().checked_mul(2).unwrap_or(self.bound).min(self.bound);
                    self.buffer = Buffer::with_capacity(room);
                }
                Ok(()) => return Ok(()),
                Err(
                    error @ (Misconverted::Short
                    | Misconverted::Tag
                    | Misconverted::Bool
                    | Misconverted::Bound
                    | Misconverted::Trailing
                    | Misconverted::Room
                    | Misconverted::Refused(_)),
                ) => return Err(error),
            }
        }
        Err(Misconverted::Room)
    }
}
