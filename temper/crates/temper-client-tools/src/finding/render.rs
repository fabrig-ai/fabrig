//! Finding lines, whole records and refusals (temper/docs/design/domain/areas.md, 7).
use super::{Act, Limits, Pending, jig, w};
use alloc::boxed::Box;
use jig::render::Text;
use skein_json::writer::Encoder;
use temper_client_tools_attention::finding_read::{held_json, holder, reference};

fn success(bytes: Box<[u8]>) -> jig::Printed {
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}

fn act_word(act: &Act) -> &'static [u8] {
    match act {
        Act::File => b"filed",
        Act::Hand => b"handed",
        Act::Route => b"routed",
        Act::Backlog => b"backlog",
        Act::Drop => b"dropped",
        Act::Repair(_) => b"repaired",
        Act::Escalate(_) => b"escalated",
        Act::Blame(_) => b"blamed",
        Act::Proof => b"proof changed",
        Act::Accept => b"accepted",
        Act::Reject => b"rejected",
        Act::List | Act::Show => unreachable!("act result"),
    }
}
fn acted_text(pending: &Pending, held: Option<&w::Holder>, task: Option<u64>, out: &mut Text) {
    if let Act::Repair(more) | Act::Escalate(more) = &pending.act {
        if let Act::Escalate(_) = &pending.act {
            out.put(b"escalation ");
            out.number(task.expect("checked triage answer has its task"));
            out.put(b" made for ");
        } else {
            out.put(b"repair started for ");
        }
        reference(pending.project, pending.number, out);
        for number in more {
            out.put(b", ");
            reference(pending.project, *number, out);
        }
        if let Act::Repair(_) = &pending.act {
            out.put(b": task ");
            out.number(task.expect("checked triage answer has its task"));
        }
        out.put(b"\n");
        return;
    }
    out.put(act_word(&pending.act));
    out.put(b": ");
    reference(pending.project, pending.number, out);
    if let Act::Blame(landing) = &pending.act {
        match landing {
            Some(landing) => {
                out.put(b" on landing ");
                for byte in landing.iter().take(6) {
                    out.put(&hex_byte(*byte));
                }
            }
            None => out.put(b" on no landing"),
        }
    }
    if let Some(held) = held {
        out.put(if let Act::Reject = &pending.act { b", back to " } else { b", held by " });
        holder(held, out);
    }
    out.put(b"\n");
}
pub(super) fn acted(pending: &Pending, held: Option<&w::Holder>, task: Option<u64>, limits: &Limits) -> jig::Printed {
    if task.is_none() {
        if let Act::Repair(_) = &pending.act {
            return jig::render::failure(b"repair answer has no goal", pending.json, 1);
        }
        if let Act::Escalate(_) = &pending.act {
            return jig::render::failure(b"escalation answer has no task", pending.json, 1);
        }
    }
    if pending.json {
        let bounds = skein_json::writer::Limits {
            depth: 4,
            length: u32::try_from(limits.tools.result_bytes).expect("output bound"),
        };
        let mut measure = Encoder::measure(&bounds);
        acted_json(pending, held, task, &mut measure);
        let Ok(size) = measure.measured() else { return jig::render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        acted_json(pending, held, task, &mut out);
        success(out.finish())
    } else {
        let mut measure = Text::measure();
        acted_text(pending, held, task, &mut measure);
        let mut out = Text::writing_exact(measure);
        acted_text(pending, held, task, &mut out);
        success(out.finish())
    }
}
pub(super) fn refused(pending: &Pending, why: &w::FindingRefusal) -> jig::Printed {
    let mut measure = Text::measure();
    refusal_text(pending, why, &mut measure);
    let mut out = Text::writing_exact(measure);
    refusal_text(pending, why, &mut out);
    jig::render::failure(&out.finish(), pending.json, 2)
}
fn refusal_text(pending: &Pending, why: &w::FindingRefusal, out: &mut Text) {
    match why {
        w::FindingRefusal::NoArea(areas) => {
            out.put(b"no area ");
            out.put(pending.area.as_deref().unwrap_or(b"-"));
            out.put(b" in project ");
            out.number(u64::from(pending.project));
            out.put(b"; its areas: ");
            for (index, area) in areas.areas.iter().enumerate() {
                if index != 0 {
                    out.put(b", ");
                }
                out.put(area);
            }
        }
        w::FindingRefusal::NotYours(value) => {
            out.put(b"finding ");
            reference(pending.project, pending.number, out);
            out.put(b" is not yours: its owner is ");
            holder(&value.holder, out);
        }
        w::FindingRefusal::Full(value) => {
            out.put(b"the project's findings are full: ");
            out.number(u64::from(value.count));
            out.put(b" new");
        }
        w::FindingRefusal::NoFinding => out.put(b"no finding"),
        w::FindingRefusal::NoGoal => out.put(b"no live goal of this project"),
        w::FindingRefusal::Ended => out.put(b"finding already routed or dropped"),
        w::FindingRefusal::Words(value) => {
            if [b"title".as_slice(), b"body", b"area", b"why", b"reason", b"signature", b"words", b"more", b"landing"]
                .contains(&value.field.as_ref())
            {
                out.put(b"finding words past their bounds: ");
            }
            out.put(&value.field);
        }
    }
}
fn hex_byte(byte: u8) -> [u8; 2] {
    let digits = b"0123456789abcdef";
    [
        *digits.get(usize::from(byte >> 4_u32)).expect("hex nibble"),
        *digits.get(usize::from(byte & 15)).expect("hex nibble"),
    ]
}
fn acted_json(pending: &Pending, held: Option<&w::Holder>, task: Option<u64>, out: &mut Encoder) {
    out.object_start();
    out.key(b"act");
    out.string(act_word(&pending.act));
    out.key(b"project");
    out.unsigned(u64::from(pending.project));
    out.key(b"number");
    out.unsigned(u64::from(pending.number));
    match &pending.act {
        Act::Repair(more) | Act::Escalate(more) => {
            if let Act::Escalate(_) = &pending.act {
                out.key(b"escalation");
            } else {
                out.key(b"goal");
            }
            out.unsigned(task.expect("checked triage answer has its task"));
            out.key(b"more");
            out.array_start();
            for number in more {
                out.unsigned(u64::from(*number));
            }
            out.array_end();
        }
        Act::Blame(landing) => {
            out.key(b"landing");
            match landing {
                Some(landing) => {
                    let mut hex = skein_lib::List::with_capacity(64);
                    for byte in landing {
                        for digit in hex_byte(*byte) {
                            hex.push(digit).expect("commit fits");
                        }
                    }
                    out.string(hex.as_slice());
                }
                None => out.null(),
            }
        }
        Act::List
        | Act::Show
        | Act::File
        | Act::Hand
        | Act::Route
        | Act::Backlog
        | Act::Drop
        | Act::Proof
        | Act::Accept
        | Act::Reject => {}
    }
    if let Some(held) = held {
        out.key(b"holder");
        held_json(held, out);
    }
    out.object_end();
}
