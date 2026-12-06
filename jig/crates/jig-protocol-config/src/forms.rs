//! Private-file byte forms (configuration.md, 9); startup owns reading them.
use crate::{Path, Problems, What, check};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks::Cadence;
use skein_io::digest::Digest;
use skein_json::{Document, document::Kind, writer::Encoder};
use skein_lib::{Duration, Secret, Wall, bytes};

pub(crate) fn read_cadence(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Option<Cadence> {
    if document.token(at)?.kind == Kind::Null {
        return None;
    }
    let mut object = check::object(document, at, path, problems, "cadence")?;
    let anchor = check::duration(&mut object, document, b"anchor_ms", path, problems);
    let period = check::duration(&mut object, document, b"period_ms", path, problems);
    object.finish(document, path, problems);
    Some(Cadence { anchor: Wall::from_nanos(anchor?.as_nanos()), period: period? })
}

/// Write the cadence member's value, in the configuration's millisecond precision.
pub fn write_cadence(value: Option<Cadence>, writer: &mut Encoder) {
    let Some(value) = value else {
        writer.null();
        return;
    };
    writer.object_start();
    writer.key(b"anchor_ms");
    writer.unsigned(Duration::from_nanos(value.anchor.as_nanos()).as_millis());
    writer.key(b"period_ms");
    writer.unsigned(value.period.as_millis());
    writer.object_end();
}

pub fn digest(input: &[u8]) -> Result<Digest, What> {
    let digits = input.strip_suffix(b"\n").unwrap_or(input);
    if digits.len() != 64 {
        return Err(What::Digest);
    }
    let mut words = [0_u64; 4];
    for (word, group) in words.iter_mut().zip(digits.as_chunks::<16>().0) {
        for digit in group {
            let value = match digit {
                b'0'..=b'9' => digit.checked_sub(b'0'),
                b'a'..=b'f' => {
                    Some(digit.checked_sub(b'a').expect("hex digit checked").checked_add(10).expect("hex value fits"))
                }
                _ => None,
            }
            .ok_or(What::Digest)?;
            *word = word.checked_mul(16).ok_or(What::Digest)?.checked_add(u64::from(value)).ok_or(What::Digest)?;
        }
    }
    Ok(Digest(words))
}
#[must_use]
pub fn secret(input: Box<[u8]>) -> Secret {
    match input.strip_suffix(b"\n") {
        Some(bytes) => Secret::new(bytes::copy_of(bytes)),
        None => Secret::new(input),
    }
}
