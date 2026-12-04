use crate::jig::{
    self, Limits,
    render::{self, Text},
};
use alloc::boxed::Box;
use skein_json::writer::{self, Encoder};
use skein_lib::{Decimal, Wall, bytes::concat};
use temper_client_protocol_wire::v1 as w;

pub(super) fn list(document: &w::Decisions, json: bool, limits: &Limits) -> jig::Printed {
    let bound = u32::try_from(limits.result_bytes).expect("result bound fits");
    let bytes = if json {
        let bounds = writer::Limits { depth: 8, length: bound };
        let mut measure = Encoder::measure(&bounds);
        list_json(document, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"decided list result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        list_json(document, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        list_text(document, &mut measure);
        if skein_lib::len_u64(measure.structural()) > limits.result_bytes {
            return render::failure(b"decided list result limit", json, 1);
        }
        let mut out = Text::writing_exact(measure);
        list_text(document, &mut out);
        out.finish()
    };
    success(bytes)
}

fn list_text(document: &w::Decisions, out: &mut Text) {
    for row in &document.rows {
        line(row.number, row.task, row.at, out);
        out.put(&row.question);
        out.put(b" \xc2\xb7 took: ");
        out.put(&row.took);
        if row.overturned {
            out.put(b" \xc2\xb7 overturned");
        }
        out.put(b"\n");
        if let Some(answered) = &row.answered {
            out.put(b"  from your chat: task ");
            out.number(answered.asker);
            out.put(b"'s question ");
            out.number(answered.question);
            if let Some(head) = &answered.head {
                out.put(b", at ");
                out.put(skein_lib::bytes::utf8_prefix(head, 12));
            }
            out.put(b"\n");
        }
    }
    for row in &document.asked {
        line(row.number, row.task, row.at, out);
        out.put(class_word(&row.reach.class));
        out.put(b": ");
        out.put(kind_word(&row.reach));
        out.put(b"\n");
        if let Some(suggestion) = &row.suggestion
            && let Some(took) = suggestion.options.get(u32::from(suggestion.took))
        {
            out.put(b"  chat ");
            out.number(row.task);
            out.put(b" suggests: ");
            out.put(took);
            out.put(b" (");
            out.put(&suggestion.why);
            out.put(b")\n");
        }
    }
    if document.rows.is_empty() && document.asked.is_empty() {
        out.put(b"no decisions or asks\n");
    }
    if document.cut {
        out.put(b"more rows not shown\n");
    }
}

fn line(number: u32, task: u64, at: u64, out: &mut Text) {
    out.put(b"row ");
    out.number(u64::from(number));
    out.put(b", task ");
    out.number(task);
    out.put(b", ");
    render::document::clock::minute(Wall::from_nanos(at), out);
    out.put(b": ");
}

fn list_json(document: &w::Decisions, out: &mut Encoder) {
    out.object_start();
    out.key(b"project");
    out.unsigned(u64::from(document.project));
    out.key(b"rows");
    out.array_start();
    for row in &document.rows {
        out.object_start();
        row_fields(row.number, row.task, row.at, &row.reach, row.answered.as_ref(), out);
        out.key(b"question");
        out.string(&row.question);
        out.key(b"took");
        out.string(&row.took);
        out.key(b"why");
        out.string(&row.why);
        out.key(b"overturned");
        out.boolean(row.overturned);
        out.key(b"facts");
        facts(row.facts.as_ref(), out);
        out.key(b"goal");
        if let Some(goal) = row.goal {
            out.unsigned(goal);
        } else {
            out.null();
        }
        out.object_end();
    }
    out.array_end();
    out.key(b"asked");
    out.array_start();
    for row in &document.asked {
        out.object_start();
        row_fields(row.number, row.task, row.at, &row.reach, row.answered.as_ref(), out);
        out.key(b"suggestion");
        if let Some(suggestion) = &row.suggestion {
            out.object_start();
            out.key(b"options");
            out.array_start();
            for option in &suggestion.options {
                out.string(option);
            }
            out.array_end();
            out.key(b"took");
            out.unsigned(u64::from(suggestion.took));
            out.key(b"why");
            out.string(&suggestion.why);
            out.object_end();
        } else {
            out.null();
        }
        out.object_end();
    }
    out.array_end();
    out.key(b"cut");
    out.boolean(document.cut);
    out.object_end();
}

fn facts(facts: Option<&w::DecidedTask>, out: &mut Encoder) {
    let Some(facts) = facts else {
        out.null();
        return;
    };
    out.object_start();
    out.key(b"title");
    out.string(&facts.title);
    out.key(b"milestone");
    if let Some(milestone) = &facts.milestone {
        out.object_start();
        out.key(b"task");
        out.unsigned(milestone.task);
        out.key(b"title");
        out.string(&milestone.title);
        out.object_end();
    } else {
        out.null();
    }
    out.key(b"ended");
    if let Some(ended) = &facts.ended {
        out.object_start();
        out.key(b"at");
        out.unsigned(ended.at);
        out.key(b"done");
        out.boolean(ended.done);
        out.object_end();
    } else {
        out.null();
    }
    out.object_end();
}

fn row_fields(number: u32, task: u64, at: u64, reach: &w::Reach, answered: Option<&w::Answered>, out: &mut Encoder) {
    out.key(b"number");
    out.unsigned(u64::from(number));
    out.key(b"task");
    out.unsigned(task);
    out.key(b"at");
    out.unsigned(at);
    out.key(b"reach");
    reach_json(reach, out);
    out.key(b"answered");
    if let Some(answered) = answered {
        out.object_start();
        out.key(b"asker");
        out.unsigned(answered.asker);
        out.key(b"question");
        out.unsigned(answered.question);
        out.key(b"head");
        if let Some(head) = &answered.head {
            out.string(head);
        } else {
            out.null();
        }
        out.object_end();
    } else {
        out.null();
    }
}

fn reach_json(reach: &w::Reach, out: &mut Encoder) {
    out.object_start();
    out.key(b"kind");
    out.string(kind_word(reach));
    out.key(b"class");
    out.string(class_word(&reach.class));
    out.key(b"reason");
    match &reach.reason {
        w::ReachReason::Kind => out.string(b"kind"),
        w::ReachReason::Always => out.string(b"always"),
        w::ReachReason::Set(set) => {
            out.object_start();
            out.key(b"set");
            out.unsigned(u64::from(set.number));
            out.object_end();
        }
    }
    out.key(b"under");
    out.unsigned(u64::from(reach.under));
    out.key(b"sets");
    out.unsigned(u64::from(reach.sets));
    out.key(b"matched");
    out.unsigned(u64::from(reach.matched));
    out.key(b"dial");
    out.string(match &reach.dial {
        w::ReachDial::HandsOn => b"hands-on",
        w::ReachDial::AsSet => b"as-set",
        w::ReachDial::HandsOff => b"hands-off",
    });
    out.object_end();
}

fn kind_word(reach: &w::Reach) -> &'static [u8] {
    match &reach.kind {
        w::ReachKind::Wording => b"wording",
        w::ReachKind::Retry => b"retry",
        w::ReachKind::Implementation => b"implementation",
        w::ReachKind::Tests => b"tests",
        w::ReachKind::Dependency => b"dependency",
        w::ReachKind::Departure => b"departure",
        w::ReachKind::Money => b"money",
        w::ReachKind::Irreversible => b"irreversible",
        w::ReachKind::Rules => b"rules",
        w::ReachKind::Other => b"other",
        w::ReachKind::Findings => b"findings",
    }
}

fn class_word(class: &w::ReachClass) -> &'static [u8] {
    match class {
        w::ReachClass::Decide => b"decide",
        w::ReachClass::Ask => b"ask",
        w::ReachClass::MustAsk => b"must-ask",
        w::ReachClass::Wait => b"wait",
    }
}

pub(super) fn overturned(
    number: u32,
    target: u64,
    refusal: Option<&[u8]>,
    json: bool,
    limits: &Limits,
) -> jig::Printed {
    let row = Decimal::of(u64::from(number));
    let task = Decimal::of(target);
    let lead = b"overturned: row ";
    if let Some(why) = refusal {
        let error = concat(&[lead, row.as_bytes(), b"; task ", task.as_bytes(), b" was not told: ", why]);
        return render::failure(&error, json, 2);
    }
    let bytes = if json {
        let bounds =
            writer::Limits { depth: 1, length: u32::try_from(limits.result_bytes).expect("result bound fits") };
        let mut measure = Encoder::measure(&bounds);
        overturned_json(number, target, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"overturn result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        overturned_json(number, target, &mut out);
        out.finish()
    } else {
        concat(&[lead, row.as_bytes(), b", told task ", task.as_bytes(), b"\n"])
    };
    success(bytes)
}

fn overturned_json(number: u32, target: u64, out: &mut Encoder) {
    out.object_start();
    out.key(b"number");
    out.unsigned(u64::from(number));
    out.key(b"task");
    out.unsigned(target);
    out.object_end();
}

fn success(bytes: Box<[u8]>) -> jig::Printed {
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}
