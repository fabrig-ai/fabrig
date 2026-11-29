//! Read and write a standing role's grant (temper/docs/design/protocol/way-file.md, 7.2).
use crate::jig::{call::Value, runner::acts::Failed};
use jig_client::contract as c;
use skein_lib::{Decimal, Overflow, Writer, bytes};
use temper_protocol_ways::{Fault, read_grant, write_grant};

const GRANT_ONCE: &[u8] = b"give the grant once: use flags or grant lines in TEXT, not both";

pub(crate) fn words(
    text: c::Text,
    ways: &[Value],
    may_set: &[Value],
    may_tighten: &[Value],
    words_limit: u32,
) -> Result<c::Text, Failed> {
    let lines =
        [(b"Ways:".as_slice(), ways), (b"May set:".as_slice(), may_set), (b"May tighten:".as_slice(), may_tighten)];
    let mut has_flags = false;
    for (_, entries) in lines {
        has_flags |= !entries.is_empty();
    }
    match read_grant(text.bytes()) {
        Err(faults) => return Err(fault(&faults, 0, has_flags)),
        Ok(Some(_)) => return if has_flags { Err(Failed::Fixed(GRANT_ONCE)) } else { Ok(text) },
        Ok(None) if !has_flags => return Ok(text),
        Ok(None) => {}
    }

    // Read the flags as grant lines so the same rules and diagnostics apply.
    for (_, values) in lines {
        for value in values {
            let entry = flag_entry(value);
            if entry.contains(&b',') || entry.contains(&b'\n') || !bytes::is_utf8(entry) {
                return Err(Failed::Fixed(b"give one name or value per grant flag, without commas or line feeds"));
            }
        }
    }
    let mut measure = Writer::measure(usize::MAX);
    flag_lines(&mut measure, &lines).expect("bounded grant arguments");
    let mut staged = Writer::new(measure.written());
    flag_lines(&mut staged, &lines).expect("measured grant arguments");
    let base = without_final_feeds(text.bytes());
    let offset = bytes::count(base, b"\n", u32::MAX).saturating_add(2);
    let grant = match read_grant(&staged.finish()) {
        Ok(Some(grant)) => grant,
        Ok(None) => unreachable!("at least one grant line was written"),
        Err(faults) => return Err(fault(&faults, offset, false)),
    };
    c::Text::new(bytes::concat(&[base, b"\n\n", &write_grant(&grant)]), words_limit)
        .or(Err(Failed::Fixed(b"text limit")))
}

fn flag_entry(value: &Value) -> &[u8] {
    let Value::Text(entry) = value else { unreachable!("literal grant flag") };
    entry
}

fn flag_lines(out: &mut Writer, lines: &[(&[u8], &[Value])]) -> Result<(), Overflow> {
    for (label, values) in lines {
        if values.is_empty() {
            continue;
        }
        out.put(label)?;
        for (index, value) in values.iter().enumerate() {
            out.put(if index == 0 { b" " } else { b", " })?;
            out.put(flag_entry(value))?;
        }
        out.put(b"\n")?;
    }
    Ok(())
}

fn without_final_feeds(text: &[u8]) -> &[u8] {
    let mut rest = text;
    for _ in 0..text.len() {
        let Some(before) = rest.strip_suffix(b"\n") else { break };
        rest = before;
    }
    rest
}

fn fault(faults: &[Fault], offset: u32, conflict: bool) -> Failed {
    let first = faults.first().expect("an unread grant has a fault");
    let line = Decimal::of(u64::from(first.line.saturating_add(offset)));
    // An unknown entry can echo the input. Keep even its JSON escaping under the error bound.
    let why = bytes::utf8_prefix(&first.why, 640);
    let tail = if why.len() < first.why.len() { b"...".as_slice() } else { b"" };
    let advice = if conflict { GRANT_ONCE } else { b"" };
    let split = if conflict { b"; ".as_slice() } else { b"" };
    Failed::Detail(bytes::concat(&[b"line ", line.as_bytes(), b": ", why, tail, split, advice]))
}
