//! The copyless chat door (temper/docs/design/client/ctl/ways.md, 1 and 2).
use super::args;
use crate::jig::{
    call::{Call, Value},
    render::Text,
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

pub(super) fn refusal(call: &Call, project_name: &[u8], project: u32, ways: Option<&w::Ways>) -> Box<[u8]> {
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
    words(name, project_name, project, ways, &mut measure);
    let mut out = Text::writing_exact(measure);
    words(name, project_name, project, ways, &mut out);
    out.finish()
}

fn words(name: &[u8], project_name: &[u8], project: u32, ways: Option<&w::Ways>, out: &mut Text) {
    out.put(b"chat start: --template starts Ask temper alone, and ");
    out.put(name);
    out.put(b" is no Ask temper template; start a chat with no --template, or work with work start --way NAME: ");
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
        out.put(b"temper ctl way list --project ");
        out.number(u64::from(project));
    }
}
