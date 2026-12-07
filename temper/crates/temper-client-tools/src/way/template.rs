//! The copyless chat door (temper/docs/design/client/ctl/ways.md, 1 and 2).
use super::args;
use crate::jig::{
    call::{Call, Value},
    render::{ShellCall, Text},
};
use crate::root::{
    Parts,
    call_style::{SHELL_PREFIX, Suggestion},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::Decimal;
use temper_client_protocol_wire::v1 as w;

const ASK_TEMPER_NUMBER: u32 = 5;
const ASK_TEMPER_NAME: &[u8] = b"ask-temper";

/// Refuse an offered template here; jig handles an unoffered selector.
pub(super) fn refused<'a>(call: &Call, me: &'a c::Me, project: u32) -> Option<&'a c::MeProject> {
    let (membership, template) = crate::jig::names::template(me, project, args::template_selector(call)?)?;
    // MeCharter carries names but not tool families.
    let asking = template.number == ASK_TEMPER_NUMBER || template.name.as_deref() == Some(ASK_TEMPER_NAME);
    if template.flags.conversation && asking { None } else { Some(membership) }
}

pub(super) fn refusal(
    call: &Call,
    project_name: &[u8],
    project: u32,
    ways: Option<&w::Ways>,
    parts: &Parts,
) -> Box<[u8]> {
    let selector = args::template_selector(call).expect("template selector");
    let digits;
    let name = if let Value::Text(name) = selector {
        name.as_ref()
    } else if let Value::Number(number) = selector {
        digits = Decimal::of(*number);
        digits.as_bytes()
    } else {
        unreachable!("parsed template selector")
    };
    let mut measure = Text::measure();
    words(name, project_name, project, ways, &mut measure, parts);
    let mut out = Text::writing_exact(measure);
    words(name, project_name, project, ways, &mut out, parts);
    out.finish()
}

fn words(name: &[u8], project_name: &[u8], project: u32, ways: Option<&w::Ways>, out: &mut Text, parts: &Parts) {
    out.put(b"chat start: --template starts Ask temper alone, and ");
    out.put(name);
    out.put(b" is no Ask temper template; start a chat with no --template, or work with ");
    let mut work = Suggestion::new(crate::table::TOOLS, args::START.name);
    work.placeholder(b"way", b"NAME");
    if parts.is_mcp() {
        work.project(project);
        work.placeholder(b"text", b"TEXT");
        work.placeholder(b"budget", b"AMOUNT");
    }
    out.put(&work.print(parts, b"", ShellCall::Text));
    out.put(b": ");
    if let Some(ways) = ways
        && ways.state != w::WaysState::Unread
    {
        out.put(project_name);
        out.put(b" offers ");
        if ways.offered.is_empty() {
            out.put(b"no ways");
        }
        for (index, way) in ways.offered.iter().enumerate() {
            if index != 0 {
                out.put(b", ");
            }
            out.put(&way.name);
        }
    } else {
        let mut next = Suggestion::new(crate::table::TOOLS, args::LIST.name);
        next.project(project);
        out.put(&next.print(parts, SHELL_PREFIX, ShellCall::Text));
    }
}
