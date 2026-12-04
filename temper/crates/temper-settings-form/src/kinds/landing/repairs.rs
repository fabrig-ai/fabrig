//! The repair limits in kind 4 (domain/red-repairs.md, 7).
use super::{number, uint};
use crate::file::{Decoder, Error, Fields, error, optional};
use skein_json::writer::Encoder;
use temper_client_protocol_wire::v1 as w;
use temper_client_protocol_wire::v1::Record;

pub(super) fn read(d: &Decoder<'_>, f: &Fields) -> Result<Option<w::RepairSettings>, Error> {
    let Some(at) = optional(f, b"repairs") else { return Ok(None) };
    match repairs(d, at) {
        Ok(v) => Ok(Some(v)),
        Err(why) => Err(why.at(b"repairs")),
    }
}
fn repairs(d: &Decoder<'_>, at: u32) -> Result<w::RepairSettings, Error> {
    let f = d.object(at, &[b"repair_goals", b"repair_attempts", b"repair_deadline_ms"])?;
    {
        let value = w::RepairSettings {
            goals: u8::try_from(number(d, &f, b"repair_goals", 2)?).or(Err(error(b"repair_goals", b"u8 bound")))?,
            attempts: u8::try_from(number(d, &f, b"repair_attempts", 2)?)
                .or(Err(error(b"repair_attempts", b"u8 bound")))?,
            deadline_ms: number(d, &f, b"repair_deadline_ms", 86_400_000)?,
        };
        match value.encode(&d.kinds) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    }
    .or(Err(error(b"", b"wire value bound")))
}
pub(super) fn render(v: &w::RepairSettings, out: &mut Encoder) {
    out.object_start();
    for (name, value, default) in [
        (b"repair_goals".as_slice(), u64::from(v.goals), 2),
        (b"repair_attempts".as_slice(), u64::from(v.attempts), 2),
        (b"repair_deadline_ms".as_slice(), v.deadline_ms, 86_400_000),
    ] {
        if value != default {
            uint(out, name, value);
        }
    }
    out.object_end();
}
