//! A page of a run's models beyond the named (domain/hosts/charters.md, 3).
//!
//! The line writer is shared by the engine's page boundary and the application's
//! rendering, so a change to the words cannot split a line at the answer bound.
use crate::Model;
use alloc::boxed::Box;
use skein_lib::{Decimal, Overflow, Writer, len_u64};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Row {
    pub number: u32,
    pub model: Model,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Page {
    pub rows: Box<[Row]>,
    pub next: Option<u32>,
}

impl Page {
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        let mut bytes = len_u64(self.rows.len()).checked_mul(u64::try_from(size_of::<Row>()).ok()?)?;
        for row in &self.rows {
            bytes = bytes.checked_add(crate::limits::model_owned_bytes(&row.model)?)?;
        }
        Some(bytes)
    }
}

pub fn line(out: &mut Writer, model: &Model) -> Result<(), Overflow> {
    out.put(b"`")?;
    out.put(&model.name)?;
    out.put(b"`:")?;
    if let Some(effort) = model.default_effort() {
        out.put(b" efforts ")?;
        for (index, name) in model.efforts.iter().enumerate() {
            if index != 0 {
                out.put(b", ")?;
            }
            out.put(name)?;
        }
        out.put(b", at ")?;
        out.put(effort)?;
        out.put(b";")?;
    }
    if !model.speeds.is_empty() {
        out.put(b" speeds ")?;
        for (index, speed) in model.speeds.iter().enumerate() {
            if index != 0 {
                out.put(b", ")?;
            }
            out.put(&speed.name)?;
        }
        out.put(b", at ")?;
        out.put(model.speed.as_deref().unwrap_or(b"standard"))?;
        out.put(b";")?;
    }
    out.put(b" per ")?;
    grouped(out, u64::from(model.price_unit))?;
    out.put(b" tokens: ")?;
    prices(out, model.input_price, model.cached_price, model.output_price, model.cache_write_price)?;
    for speed in &model.speeds {
        out.put(b"; ")?;
        out.put(&speed.name)?;
        out.put(b": ")?;
        prices(out, speed.input_price, speed.cached_price, speed.output_price, speed.cache_write_price)?;
    }
    out.put(b"\n")
}

pub fn continuation(out: &mut Writer, next: u32) -> Result<(), Overflow> {
    out.put(b"next: ")?;
    out.put(Decimal::of(u64::from(next)).as_bytes())
}

fn prices(out: &mut Writer, input: u64, cached: u64, output: u64, cache_write: Option<u64>) -> Result<(), Overflow> {
    out.put(b"input ")?;
    grouped(out, input)?;
    out.put(b", cached ")?;
    grouped(out, cached)?;
    out.put(b", output ")?;
    grouped(out, output)?;
    if let Some(write) = cache_write {
        out.put(b", cache writes ")?;
        grouped(out, write)?;
    }
    Ok(())
}

fn grouped(out: &mut Writer, number: u64) -> Result<(), Overflow> {
    let digits = Decimal::of(number);
    let digits = digits.as_bytes();
    let first = digits.len().saturating_sub(1).checked_rem(3).expect("nonzero group size").saturating_add(1);
    let (leading, rest) = digits.split_at_checked(first).expect("first group fits the digits");
    out.put(leading)?;
    for group in rest.as_chunks::<3>().0 {
        out.put(b",")?;
        out.put(group)?;
    }
    Ok(())
}
