//! Format-1 CI text constructed by test worlds and the reader's generated cases.
use skein_lib::{Decimal, Overflow, Writer, bytes};
use temper_protocol_temper_dir::{CiBranch, CiFile, CiFormat, CiReport};

/// Write a format-1 file, omitting defaults. A file within the format's bounds
/// reads back to the same values, with new table line numbers.
#[must_use]
pub fn ci_text(file: &CiFile) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write(&mut measure, file).expect("the CI file's text fits in memory");
    let mut out = Writer::new(measure.written());
    write(&mut out, file).expect("measured CI file text");
    out.finish()
}

fn write(out: &mut Writer, file: &CiFile) -> Result<(), Overflow> {
    for gate in &file.gates {
        header(out, b"[[gates]]\n")?;
        field(out, b"name", &gate.name)?;
        field(out, b"workflow", &gate.workflow)?;
        out.put(if gate.blocking { b"blocking = true\n" } else { b"blocking = false\n" })?;
        ignored(out, &gate.ignored)?;
        if gate.base {
            out.put(b"base = true\n")?;
        }
        if let Some(report) = &gate.report {
            write_report(out, report)?;
        }
        if let Some(retries) = gate.gate_retries {
            whole(out, b"gate_retries", u64::from(retries))?;
        }
        if let Some(timeout) = gate.gate_timeout_ms {
            whole(out, b"gate_timeout_ms", timeout)?;
        }
    }
    for tier in &file.tiers {
        header(out, b"[[tiers]]\n")?;
        field(out, b"name", &tier.name)?;
        field(out, b"workflow", &tier.workflow)?;
        field(out, b"artifact", &tier.artifact)?;
        field(out, b"format", format(&tier.format))?;
        if let Some(results) = &tier.results {
            field(out, b"results", results)?;
        }
        ignored(out, &tier.ignored)?;
        match &tier.branch {
            CiBranch::Landing => {}
            CiBranch::Goals => field(out, b"branch", b"goal")?,
            CiBranch::Named(name) => field(out, b"branch", name)?,
        }
        if tier.span_ms != 0 {
            whole(out, b"span_ms", tier.span_ms)?;
        }
        if let Some(description) = &tier.description {
            field(out, b"description", description)?;
        }
        if let Some(retries) = tier.tier_retries {
            whole(out, b"tier_retries", u64::from(retries))?;
        }
    }
    Ok(())
}

fn header(out: &mut Writer, header: &[u8]) -> Result<(), Overflow> {
    if out.written() != 0 {
        out.put(b"\n")?;
    }
    out.put(header)
}

fn write_report(out: &mut Writer, report: &CiReport) -> Result<(), Overflow> {
    out.put(b"report = { artifact = ")?;
    quoted(out, &report.artifact)?;
    out.put(b", format = ")?;
    quoted(out, format(&report.format))?;
    for (key, value) in [(b"fuzzy".as_slice(), &report.fuzzy), (b"matched", &report.matched), (b"rest", &report.rest)] {
        if let Some(value) = value {
            out.put(b", ")?;
            assignment(out, key)?;
            quoted(out, value)?;
        }
    }
    out.put(b" }\n")
}

const fn format(format: &CiFormat) -> &'static [u8] {
    match format {
        CiFormat::Junit => b"junit",
        CiFormat::Lines => b"lines",
    }
}

fn ignored(out: &mut Writer, paths: &[Box<[u8]>]) -> Result<(), Overflow> {
    if paths.is_empty() {
        return Ok(());
    }
    out.put(b"ignored = [")?;
    for (index, path) in paths.iter().enumerate() {
        if index != 0 {
            out.put(b", ")?;
        }
        quoted(out, path)?;
    }
    out.put(b"]\n")
}

fn whole(out: &mut Writer, key: &[u8], number: u64) -> Result<(), Overflow> {
    assignment(out, key)?;
    out.put(Decimal::of(number).as_bytes())?;
    out.put(b"\n")
}

fn assignment(out: &mut Writer, key: &[u8]) -> Result<(), Overflow> {
    out.put(key)?;
    out.put(b" = ")
}

pub(super) fn field(out: &mut Writer, key: &[u8], text: &[u8]) -> Result<(), Overflow> {
    assignment(out, key)?;
    quoted(out, text)?;
    out.put(b"\n")
}

pub(super) fn quoted(out: &mut Writer, text: &[u8]) -> Result<(), Overflow> {
    out.put(b"\"")?;
    for &byte in text {
        match byte {
            b'"' => out.put(b"\\\"")?,
            b'\\' => out.put(b"\\\\")?,
            b'\n' => out.put(b"\\n")?,
            b'\r' => out.put(b"\\r")?,
            b'\t' => out.put(b"\\t")?,
            0..=31 | 127 => {
                out.put(&[b'\\', b'u', b'0', b'0', bytes::hex_digit(byte >> 4), bytes::hex_digit(byte & 15)])?;
            }
            _ => out.put(&[byte])?,
        }
    }
    out.put(b"\"")
}
