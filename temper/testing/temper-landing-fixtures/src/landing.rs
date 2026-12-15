//! Fixture text for a home's landing rules.
use skein_lib::{Decimal, Overflow, Writer};
use temper_engine_domain_forge_vocabulary::{GateLast, JudgeFreshness, settings::LandingRule};

use super::ci::quoted;

#[must_use]
pub fn rule_text(rules: &[LandingRule]) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write(&mut measure, rules).expect("landing fixture length");
    let mut out = Writer::new(measure.written());
    write(&mut out, rules).expect("measured landing fixture");
    out.finish()
}

fn write(out: &mut Writer, rules: &[LandingRule]) -> Result<(), Overflow> {
    for rule in rules {
        assert!(rule.sets.is_empty(), "path sets belong in ways.toml");
        let (last, value) = match &rule.pattern.last {
            GateLast::Exact(value) => (b"exact".as_slice(), value),
            GateLast::Open(value) => (b"open".as_slice(), value),
        };
        out.put(b"[[rules]]\npattern = { segments = [")?;
        for (index, segment) in rule.pattern.segments.iter().enumerate() {
            if index != 0 {
                out.put(b", ")?;
            }
            quoted(out, segment)?;
        }
        out.put(b"], last = ")?;
        quoted(out, last)?;
        out.put(b", value = ")?;
        quoted(out, value)?;
        out.put(b" }\n")?;
        for (key, value) in [(b"enforce".as_slice(), rule.enforce), (b"ci", rule.ci), (b"up_to_date", rule.up_to_date)]
        {
            out.put(key)?;
            out.put(if value { b" = true\n" } else { b" = false\n" })?;
        }
        if !rule.pull_request {
            out.put(b"pull_request = false\n")?;
        }
        if !rule.gates.is_empty() {
            out.put(b"gates = [")?;
            for (index, gate) in rule.gates.iter().enumerate() {
                if index != 0 {
                    out.put(b", ")?;
                }
                out.put(b"{ number = ")?;
                out.put(Decimal::of(u64::from(gate.number)).as_bytes())?;
                out.put(if gate.blocking { b", blocking = true, " } else { b", blocking = false, " })?;
                freshness(out, gate.freshness)?;
            }
            out.put(b"]\n")?;
        }
        if !rule.approvals.is_empty() {
            out.put(b"approvals = [")?;
            for (index, approval) in rule.approvals.iter().enumerate() {
                if index != 0 {
                    out.put(b", ")?;
                }
                out.put(b"{ role = ")?;
                out.put(Decimal::of(u64::from(approval.role)).as_bytes())?;
                out.put(b", people = ")?;
                out.put(Decimal::of(u64::from(approval.people)).as_bytes())?;
                out.put(b", ")?;
                freshness(out, approval.freshness)?;
            }
            out.put(b"]\n")?;
        }
    }
    Ok(())
}

fn freshness(out: &mut Writer, freshness: JudgeFreshness) -> Result<(), Overflow> {
    out.put(match freshness {
        JudgeFreshness::Clean => b"freshness = 'clean' }",
        JudgeFreshness::Exact => b"freshness = 'exact' }",
    })
}
