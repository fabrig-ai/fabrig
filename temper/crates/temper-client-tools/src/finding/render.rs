//! Finding lines, whole records and refusals (temper/docs/design/domain/areas.md, 7).
use super::{Act, Limits, Pending, jig, w};
use alloc::boxed::Box;
use jig::render::Text;
use skein_json::writer::Encoder;
use temper_client_tools_attention::finding_delivery as delivery;

fn holder(value: &w::Holder, out: &mut Text) {
    match value {
        w::Holder::Task(task) => {
            out.put(b"task ");
            out.number(task.number);
        }
        w::Holder::Party(party) => {
            out.put(b"party ");
            out.number(party.number);
        }
        w::Holder::Role(role) => {
            out.put(b"role ");
            out.number(u64::from(role.number));
        }
    }
}
fn owner(value: &w::AreaOwner, out: &mut Text) {
    match value {
        w::AreaOwner::Task(task) => {
            out.put(b"task ");
            out.number(task.number);
        }
        w::AreaOwner::Party(party) => {
            out.put(b"party ");
            out.number(party.number);
        }
        w::AreaOwner::Role(role) => {
            out.put(b"role ");
            out.number(u64::from(role.number));
        }
        w::AreaOwner::Charter(charter) => {
            out.put(b"charter ");
            out.number(u64::from(charter.number));
        }
        w::AreaOwner::CharterNamed(charter) => {
            out.put(b"charter ");
            out.put(&charter.name);
        }
    }
}
fn reference(project: u32, number: u32, out: &mut Text) {
    out.number(u64::from(project));
    out.put(b"/");
    out.number(u64::from(number));
}
fn state(value: &w::FindingState) -> &'static [u8] {
    match value {
        w::FindingState::New => b"new",
        w::FindingState::Routed => b"routed",
        w::FindingState::Backlog => b"backlog",
        w::FindingState::Dropped => b"dropped",
    }
}
fn kind(value: &w::FindingKind) -> &'static [u8] {
    match value {
        w::FindingKind::Qa => b"qa",
        w::FindingKind::Flake => b"flake",
        w::FindingKind::Red => b"red",
        w::FindingKind::Review => b"review",
        w::FindingKind::Feedback => b"feedback",
    }
}
fn severity(value: &w::Severity) -> &'static [u8] {
    match value {
        w::Severity::Low => b"low",
        w::Severity::Medium => b"medium",
        w::Severity::High => b"high",
    }
}
fn row_text(project: u32, row: &w::FindingRow, list: bool, out: &mut Text) {
    reference(project, row.number, out);
    for word in [state(&row.state), kind(&row.kind), severity(&row.severity), row.area.as_deref().unwrap_or(b"-")] {
        out.put(b" \xc2\xb7 ");
        out.put(word);
    }
    out.put(b" \xc2\xb7 ");
    holder(&row.holder, out);
    if list {
        out.put(b" \xc2\xb7 ");
        delivery::short(row.delivery.as_ref(), out);
    }
    out.put(b" \xc2\xb7 ");
    out.put(&row.title);
    if let Some(cleared) = &row.cleared {
        out.put(b" \xc2\xb7 cleared by ");
        clearing_text(cleared, out);
    }
}
fn tier_no_longer_run(tier: &[u8], out: &mut Text) {
    out.put(b"tier ");
    out.put(tier);
    out.put(b", no longer run");
}
fn clearing_text(cleared: &w::FindingClearing, out: &mut Text) {
    out.put(&cleared.tier);
    out.put(b" run ");
    out.number(cleared.run);
}
fn clearing_json(cleared: Option<&w::FindingClearing>, out: &mut Encoder) {
    match cleared {
        Some(cleared) => {
            out.object_start();
            out.key(b"tier");
            out.string(&cleared.tier);
            out.key(b"run");
            out.unsigned(cleared.run);
            out.key(b"at");
            out.unsigned(cleared.at);
            out.object_end();
        }
        None => out.null(),
    }
}
fn list_text(findings: &w::Findings, out: &mut Text) {
    if let Some(revision) = &findings.areas_from {
        out.put(b"areas from .temper/areas.toml at ");
        out.put(crate::settings::short_commit(&revision.commit));
        out.put(b"\n");
    }
    for area in &findings.areas {
        out.put(&area.name);
        if let Some(value) = &area.owner {
            out.put(b" owner ");
            owner(value, out);
            out.put(b", held by ");
            match &area.holder {
                Some(value) => holder(value, out),
                None => out.put(b"-"),
            }
            out.put(b": ");
        } else {
            out.put(b" no owner: ");
        }
        out.put(&area.words);
        out.put(b"\n");
    }
    out.put(b"triager owner ");
    match &findings.triager {
        Some(value) => owner(value, out),
        None => out.put(b"role 0"),
    }
    out.put(b", held by ");
    holder(&findings.holder, out);
    out.put(b"\n");
    for row in &findings.rows {
        row_text(findings.project, row, true, out);
        if row.cleared.is_none()
            && let Some(tier) = &row.no_longer_run
        {
            out.put(b" \xc2\xb7 ");
            tier_no_longer_run(tier, out);
        }
        out.put(b"\n");
    }
    if findings.cut {
        out.put(b"[cut]\n");
    }
}
fn show_text(project: u32, detail: &w::FindingDetail, out: &mut Text) {
    row_text(project, &detail.row, false, out);
    out.put(b"\nfiler: ");
    match &detail.filer {
        w::Filer::Task(task) => {
            out.put(b"task ");
            out.number(task.number);
        }
        w::Filer::Party(party) => {
            out.put(b"party ");
            out.number(party.number);
        }
    }
    out.put(b"\nfiled: ");
    out.number(detail.row.at);
    out.put(b"\n");
    if let Some(delivery) = &detail.row.delivery {
        delivery::holding(delivery, out);
    }
    if let Some(why) = &detail.row.why {
        out.put(b"handed on: ");
        out.put(why);
        out.put(b"\n");
    }
    if let Some(goal) = &detail.row.goal {
        out.put(b"goal: task ");
        out.number(*goal);
        out.put(b"\n");
    }
    if let Some(reason) = &detail.row.reason {
        out.put(b"dropped: ");
        out.put(reason);
        out.put(b"\n");
    }
    if let Some(blame) = &detail.blame {
        blame_text(blame, out);
    }
    if let Some(cleared) = &detail.row.cleared {
        out.put(b"cleared: ");
        clearing_text(cleared, out);
        out.put(b" at ");
        jig::render::document::clock::minute(skein_lib::Wall::from_nanos(cleared.at), out);
        out.put(b"\n");
    } else if let Some(tier) = &detail.row.no_longer_run {
        tier_no_longer_run(tier, out);
        out.put(b"\n");
    }
    out.put(b"\n");
    out.put(&detail.body);
    if !detail.body.ends_with(b"\n") {
        out.put(b"\n");
    }
    if !detail.outlook.is_empty() {
        out.put(b"\n");
        out.put(&detail.outlook);
        if !detail.outlook.ends_with(b"\n") {
            out.put(b"\n");
        }
    }
}
fn strength(value: &w::BlameStrength) -> &'static [u8] {
    match value {
        w::BlameStrength::Owned => b"owned",
        w::BlameStrength::Suspected => b"suspected",
        w::BlameStrength::Unblamed => b"none",
        w::BlameStrength::Moved => b"moved",
    }
}
fn blame_text(blame: &w::FindingBlame, out: &mut Text) {
    out.put(b"blame: ");
    out.put(strength(&blame.strength));
    out.put(b"\n");
    for landing in &blame.landings {
        out.put(b"  landing ");
        for byte in landing.commit.iter().take(6) {
            out.put(&[skein_lib::bytes::hex_digit(byte >> 4_u8), skein_lib::bytes::hex_digit(byte & 15)]);
        }
        out.put(b": ");
        if landing.goals.is_empty() {
            out.put(b"no goal");
        }
        for (index, goal) in landing.goals.iter().enumerate() {
            if index != 0 {
                out.put(b"; ");
            }
            out.put(b"goal ");
            out.number(goal.goal);
            if let Some(milestone) = &goal.milestone {
                out.put(b" in milestone ");
                out.number(*milestone);
            }
            if let Some(person) = &goal.person {
                out.put(b", person ");
                out.number(*person);
            }
        }
        out.put(b"\n");
    }
}
fn blame_json(blame: Option<&w::FindingBlame>, out: &mut Encoder) {
    let Some(blame) = blame else {
        out.null();
        return;
    };
    out.object_start();
    out.key(b"strength");
    out.string(strength(&blame.strength));
    out.key(b"landings");
    out.array_start();
    for landing in &blame.landings {
        out.object_start();
        out.key(b"commit");
        jig::render::document::hex(&landing.commit, out);
        out.key(b"goals");
        out.array_start();
        for goal in &landing.goals {
            out.object_start();
            out.key(b"goal");
            out.unsigned(goal.goal);
            for (key, value) in [(b"milestone".as_slice(), goal.milestone.as_ref()), (b"person", goal.person.as_ref())]
            {
                out.key(key);
                match value {
                    Some(value) => out.unsigned(*value),
                    None => out.null(),
                }
            }
            out.object_end();
        }
        out.array_end();
        out.object_end();
    }
    out.array_end();
    out.object_end();
}
fn success(bytes: Box<[u8]>) -> jig::Printed {
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}
pub(super) fn list(findings: &w::Findings, json: bool, limits: &Limits) -> jig::Printed {
    if json {
        let bounds = skein_json::writer::Limits {
            depth: 16,
            length: u32::try_from(limits.tools.result_bytes).expect("output bound"),
        };
        let mut measure = Encoder::measure(&bounds);
        list_json(findings, &mut measure);
        let Ok(size) = measure.measured() else { return jig::render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        list_json(findings, &mut out);
        success(out.finish())
    } else {
        let mut measure = Text::measure();
        list_text(findings, &mut measure);
        let mut out = Text::writing_exact(measure);
        list_text(findings, &mut out);
        success(out.finish())
    }
}
pub(super) fn show(project: u32, detail: &w::FindingDetail, json: bool, limits: &Limits) -> jig::Printed {
    if json {
        let bounds = skein_json::writer::Limits {
            depth: 16,
            length: u32::try_from(limits.tools.result_bytes).expect("output bound"),
        };
        let mut measure = Encoder::measure(&bounds);
        show_json(project, detail, &mut measure);
        let Ok(size) = measure.measured() else { return jig::render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        show_json(project, detail, &mut out);
        success(out.finish())
    } else {
        let mut measure = Text::measure();
        show_text(project, detail, &mut measure);
        let mut out = Text::writing_exact(measure);
        show_text(project, detail, &mut out);
        success(out.finish())
    }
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
        Act::List | Act::Show => unreachable!("act result"),
    }
}
fn acted_text(pending: &Pending, held: Option<&w::Holder>, task: Option<u64>, out: &mut Text) {
    if let Act::Repair(more) | Act::Escalate(more) = &pending.act {
        if let Act::Escalate(_) = &pending.act {
            out.put(b"escalation ");
        } else {
            out.put(b"repair goal ");
        }
        out.number(task.expect("checked triage answer has its task"));
        out.put(b" made for ");
        reference(pending.project, pending.number, out);
        for number in more {
            out.put(b", ");
            reference(pending.project, *number, out);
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
        out.put(b", held by ");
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
fn held_json(value: &w::Holder, out: &mut Encoder) {
    out.object_start();
    match value {
        w::Holder::Task(value) => {
            out.key(b"task");
            out.unsigned(value.number);
        }
        w::Holder::Party(value) => {
            out.key(b"party");
            out.unsigned(value.number);
        }
        w::Holder::Role(value) => {
            out.key(b"role");
            out.unsigned(u64::from(value.number));
        }
    }
    out.object_end();
}
fn owner_json(value: &w::AreaOwner, out: &mut Encoder) {
    out.object_start();
    match value {
        w::AreaOwner::Task(value) => {
            out.key(b"task");
            out.unsigned(value.number);
        }
        w::AreaOwner::Party(value) => {
            out.key(b"party");
            out.unsigned(value.number);
        }
        w::AreaOwner::Role(value) => {
            out.key(b"role");
            out.unsigned(u64::from(value.number));
        }
        w::AreaOwner::Charter(value) => {
            out.key(b"charter");
            out.unsigned(u64::from(value.number));
        }
        w::AreaOwner::CharterNamed(value) => {
            out.key(b"charter");
            out.string(&value.name);
        }
    }
    out.object_end();
}
pub(crate) fn row_fields(project: u32, row: &w::FindingRow, include_delivery: bool, out: &mut Encoder) {
    out.key(b"project");
    out.unsigned(u64::from(project));
    out.key(b"number");
    out.unsigned(u64::from(row.number));
    for (key, value) in [
        (b"state".as_slice(), state(&row.state)),
        (b"kind", kind(&row.kind)),
        (b"severity", severity(&row.severity)),
        (b"title", &row.title),
    ] {
        out.key(key);
        out.string(value);
    }
    out.key(b"area");
    optional(row.area.as_deref(), out);
    out.key(b"holder");
    held_json(&row.holder, out);
    if include_delivery {
        out.key(b"delivery");
        delivery::json(row.delivery.as_ref(), out);
    }
    out.key(b"at");
    out.unsigned(row.at);
    out.key(b"why");
    optional(row.why.as_deref(), out);
    out.key(b"goal");
    match &row.goal {
        Some(goal) => out.unsigned(*goal),
        None => out.null(),
    }
    out.key(b"reason");
    optional(row.reason.as_deref(), out);
    out.key(b"cleared");
    clearing_json(row.cleared.as_ref(), out);
    out.key(b"no_longer_run");
    optional(row.no_longer_run.as_deref(), out);
}
fn optional(value: Option<&[u8]>, out: &mut Encoder) {
    match value {
        Some(value) => out.string(value),
        None => out.null(),
    }
}
fn list_json(findings: &w::Findings, out: &mut Encoder) {
    out.object_start();
    out.key(b"project");
    out.unsigned(u64::from(findings.project));
    out.key(b"areas");
    out.array_start();
    for area in &findings.areas {
        out.object_start();
        out.key(b"name");
        out.string(&area.name);
        out.key(b"words");
        out.string(&area.words);
        out.key(b"owner");
        match &area.owner {
            Some(value) => owner_json(value, out),
            None => out.null(),
        }
        out.key(b"holder");
        match &area.holder {
            Some(value) => held_json(value, out),
            None => out.null(),
        }
        out.object_end();
    }
    out.array_end();
    out.key(b"triager");
    match &findings.triager {
        Some(value) => owner_json(value, out),
        None => out.null(),
    }
    out.key(b"holder");
    held_json(&findings.holder, out);
    out.key(b"rows");
    out.array_start();
    for row in &findings.rows {
        out.object_start();
        row_fields(findings.project, row, true, out);
        out.object_end();
    }
    out.array_end();
    out.key(b"cut");
    out.boolean(findings.cut);
    out.key(b"areas_from");
    match &findings.areas_from {
        Some(value) => {
            out.object_start();
            crate::settings::revision_json(value, out);
            out.object_end();
        }
        None => out.null(),
    }
    out.object_end();
}
fn show_json(project: u32, detail: &w::FindingDetail, out: &mut Encoder) {
    out.object_start();
    row_fields(project, &detail.row, true, out);
    out.key(b"blame");
    blame_json(detail.blame.as_ref(), out);
    out.key(b"body");
    out.string(&detail.body);
    out.key(b"outlook");
    if detail.outlook.is_empty() {
        out.null();
    } else {
        out.string(&detail.outlook);
    }
    out.key(b"filer");
    out.object_start();
    match &detail.filer {
        w::Filer::Task(task) => {
            out.key(b"task");
            out.unsigned(task.number);
        }
        w::Filer::Party(party) => {
            out.key(b"party");
            out.unsigned(party.number);
        }
    }
    out.object_end();
    out.object_end();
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
        Act::List | Act::Show | Act::File | Act::Hand | Act::Route | Act::Backlog | Act::Drop => {}
    }
    if let Some(held) = held {
        out.key(b"holder");
        held_json(held, out);
    }
    out.object_end();
}
