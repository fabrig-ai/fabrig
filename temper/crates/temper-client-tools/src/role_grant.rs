//! Read and write a role's grant and topics (temper/docs/design/protocol/way-file.md, 7.2;
//! temper/docs/design/domain/forge/topics.md, 1.4).
use crate::jig::{call::Value, runner::acts::Failed};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Decimal, List, Overflow, Writer, bytes};
use temper_protocol_ways::{
    Fault, HEARS_LIMIT, read_grant_with_warnings, read_heard_topic, read_hears, write_grant, write_hears,
};

const GRANT_ONCE: &[u8] = b"give the grant once: use flags or grant lines in TEXT, not both";

pub(crate) fn words(
    text: c::Text,
    ways: &[Value],
    may_set: &[Value],
    may_tighten: &[Value],
    hears: &[Value],
    words_limit: u32,
) -> Result<(c::Text, Box<[u8]>), Failed> {
    let (text, has_grant, warnings) = grant_words(text, ways, may_set, may_tighten, words_limit)?;
    Ok((hears_words(text, has_grant, hears, words_limit)?, warnings))
}

fn hears_words(text: c::Text, has_grant: bool, hears: &[Value], words_limit: u32) -> Result<c::Text, Failed> {
    let inline = read_hears(text.bytes());
    if let Some(fault) = inline.fault {
        return Err(line_fault(fault.line, fault.why, b"", b"", b""));
    }
    if hears.is_empty() {
        return Ok(text);
    }
    if !inline.topics.is_empty() {
        return Err(Failed::Fixed(b"give topics once: use --hears or Hears: lines in TEXT, not both"));
    }
    let base = without_final_feeds(text.bytes());
    let gap: &[u8] = if has_grant { b"\n" } else { b"\n\n" };
    let preceding = bytes::count(base, b"\n", u32::MAX).saturating_add(u32::try_from(gap.len()).expect("line feeds"));
    let mut topics = List::with_capacity(HEARS_LIMIT);
    for value in hears {
        let topic = match read_heard_topic(flag_entry(value)) {
            Ok(topic) => topic,
            Err(why) => {
                return Err(line_fault(preceding.saturating_add(topics.len()).saturating_add(1), why, b"", b"", b""));
            }
        };
        if topics.push(topic).is_err() {
            return Err(Failed::Fixed(b"at most four --hears flags"));
        }
    }
    c::Text::new(bytes::concat(&[base, gap, &write_hears(topics.as_slice())]), words_limit)
        .or(Err(Failed::Fixed(b"text limit")))
}

fn grant_words(
    text: c::Text,
    ways: &[Value],
    may_set: &[Value],
    may_tighten: &[Value],
    words_limit: u32,
) -> Result<(c::Text, bool, Box<[u8]>), Failed> {
    let lines =
        [(b"Ways:".as_slice(), ways), (b"May set:".as_slice(), may_set), (b"May tighten:".as_slice(), may_tighten)];
    let mut has_flags = false;
    for (_, entries) in lines {
        has_flags |= !entries.is_empty();
    }
    let inline = match read_grant_with_warnings(text.bytes()) {
        Ok(read) => read,
        Err(faults) => return Err(fault(&faults, 0, has_flags)),
    };
    if inline.grant.is_some() {
        if has_flags {
            return Err(Failed::Fixed(GRANT_ONCE));
        }
        return Ok((text, true, warning_lines(&inline.warnings, 0)));
    }
    if !has_flags {
        return Ok((text, false, Box::default()));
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
    let read = match read_grant_with_warnings(&staged.finish()) {
        Ok(read) => read,
        Err(faults) => return Err(fault(&faults, offset, false)),
    };
    let grant = read.grant.expect("at least one grant line was written");
    let text = c::Text::new(bytes::concat(&[base, b"\n\n", &write_grant(&grant)]), words_limit)
        .or(Err(Failed::Fixed(b"text limit")))?;
    Ok((text, true, warning_lines(&read.warnings, offset)))
}

fn warning_lines(warnings: &[Fault], offset: u32) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write_warnings(&mut measure, warnings, offset).expect("bounded grant warnings");
    let mut out = Writer::new(measure.written());
    write_warnings(&mut out, warnings, offset).expect("measured grant warnings");
    out.finish()
}

fn write_warnings(out: &mut Writer, warnings: &[Fault], offset: u32) -> Result<(), Overflow> {
    for warning in warnings {
        let line = Decimal::of(u64::from(warning.line.saturating_add(offset)));
        out.put(b"warning: line ")?;
        out.put(line.as_bytes())?;
        out.put(b": ")?;
        out.put(&warning.why)?;
        out.put(b"\n")?;
    }
    Ok(())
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
    // An unknown entry can echo the input. Keep even its JSON escaping under the error bound.
    let why = bytes::utf8_prefix(&first.why, 640);
    let tail = if why.len() < first.why.len() { b"...".as_slice() } else { b"" };
    let advice = if conflict { GRANT_ONCE } else { b"" };
    let split = if conflict { b"; ".as_slice() } else { b"" };
    line_fault(first.line.saturating_add(offset), why, tail, split, advice)
}

fn line_fault(line: u32, why: &[u8], tail: &[u8], split: &[u8], advice: &[u8]) -> Failed {
    let line = Decimal::of(u64::from(line));
    Failed::Detail(bytes::concat(&[b"line ", line.as_bytes(), b": ", why, tail, split, advice]))
}
