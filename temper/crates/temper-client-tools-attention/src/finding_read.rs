//! Finding rows and details (temper/docs/design/client/ctl/findings.md, 2 to 4).
use crate::finding_delivery as delivery;
use alloc::boxed::Box;
mod areas;
pub use areas::list;
use skein_json::writer::Encoder;
use temper_client_protocol_wire::v1 as w;
use temper_client_tools_jig::jig::{self, render::Text};

/// Write the holder of a finding or area.
pub fn holder(value: &w::Holder, out: &mut Text) {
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
/// Write a finding reference as project/number.
pub fn reference(project: u32, number: u32, out: &mut Text) {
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
        w::FindingState::Claimed => b"claimed",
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
fn proof(value: &w::FindingProof) -> &'static [u8] {
    match value {
        w::FindingProof::Runs => b"runs",
        w::FindingProof::Test => b"test",
        w::FindingProof::Person => b"person",
    }
}
fn severity(value: &w::Severity) -> &'static [u8] {
    match value {
        w::Severity::Low => b"low",
        w::Severity::Medium => b"medium",
        w::Severity::High => b"high",
    }
}
/// Write the common finding line, including delivery in lists.
pub fn row_text(project: u32, row: &w::FindingRow, list: bool, out: &mut Text) {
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
/// Name the tier of a finding whose tier is no longer run.
pub fn tier_no_longer_run(tier: &[u8], out: &mut Text) {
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
fn claim_text(claim: &w::FindingClaimRow, out: &mut Text) {
    out.put(b"\nclaim: #");
    out.number(u64::from(claim.number));
    out.put(b" by change ");
    out.number(claim.change);
    match claim.pull {
        Some(pull) => {
            out.put(b", pull request #");
            out.number(pull);
        }
        None => out.put(b", no pull request"),
    }
    if let Some(at) = claim.integrated {
        out.put(b", integrated at ");
        jig::render::document::clock::minute(skein_lib::Wall::from_nanos(at), out);
    }
    if let Some(test) = &claim.test {
        out.put(b"\ntest: ");
        out.put(test);
    }
}

fn claim_json(claim: Option<&w::FindingClaimRow>, out: &mut Encoder) {
    let Some(claim) = claim else {
        out.null();
        return;
    };
    out.object_start();
    out.key(b"number");
    out.unsigned(u64::from(claim.number));
    out.key(b"change");
    out.unsigned(claim.change);
    for (name, value) in [(b"pull".as_slice(), claim.pull), (b"integrated", claim.integrated)] {
        out.key(name);
        match value {
            Some(number) => out.unsigned(number),
            None => out.null(),
        }
    }
    out.key(b"test");
    optional(claim.test.as_deref(), out);
    out.object_end();
}

fn asked_text(ask: &w::FindingAskRow, out: &mut Text) {
    out.put(b"asked: ");
    match ask.asked {
        Some(party) => {
            out.put(b"party ");
            out.number(party);
        }
        None => out.put(b"the project's owners"),
    }
    out.put(b" since ");
    jig::render::document::clock::minute(skein_lib::Wall::from_nanos(ask.since), out);
    if ask.raised {
        out.put(b", raised to the project's owners");
    }
    if let Some(why) = &ask.why {
        out.put(b", because ");
        out.put(why);
    }
    out.put(b"\n");
}

fn ask_json(ask: Option<&w::FindingAskRow>, out: &mut Encoder) {
    let Some(ask) = ask else {
        out.null();
        return;
    };
    out.object_start();
    out.key(b"claim");
    out.unsigned(u64::from(ask.claim));
    out.key(b"asked");
    match ask.asked {
        Some(party) => out.unsigned(party),
        None => out.null(),
    }
    out.key(b"since");
    out.unsigned(ask.since);
    out.key(b"raised");
    out.boolean(ask.raised);
    out.key(b"why");
    optional(ask.why.as_deref(), out);
    out.object_end();
}

fn proved_text(proved: &w::FindingProvedRow, out: &mut Text) {
    match &proved.evidence {
        w::FindingEvidence::Run(run) => {
            out.put(b"proved: by ");
            out.put(&run.source);
            out.put(b" run ");
            out.number(run.run);
            out.put(b", test ");
            out.put(&run.test);
            out.put(b", at ");
        }
        w::FindingEvidence::Person(person) => {
            out.put(b"proved: by party ");
            out.number(person.party);
            out.put(b" at ");
        }
        w::FindingEvidence::Trials(_) => return,
    }
    jig::render::document::clock::minute(skein_lib::Wall::from_nanos(proved.at), out);
    out.put(b"\n");
}

fn proved_json(proved: Option<&w::FindingProvedRow>, out: &mut Encoder) {
    let Some(proved) = proved else {
        out.null();
        return;
    };
    let kind = match &proved.evidence {
        w::FindingEvidence::Run(_) => b"run".as_slice(),
        w::FindingEvidence::Person(_) => b"person",
        w::FindingEvidence::Trials(_) => {
            out.null();
            return;
        }
    };
    out.object_start();
    out.key(b"claim");
    out.unsigned(u64::from(proved.claim));
    out.key(b"at");
    out.unsigned(proved.at);
    out.key(b"evidence");
    out.object_start();
    out.key(kind);
    out.object_start();
    match &proved.evidence {
        w::FindingEvidence::Run(run) => {
            out.key(b"source");
            out.string(&run.source);
            out.key(b"run");
            out.unsigned(run.run);
            out.key(b"test");
            out.string(&run.test);
        }
        w::FindingEvidence::Person(person) => {
            out.key(b"party");
            out.unsigned(person.party);
        }
        w::FindingEvidence::Trials(_) => unreachable!("undisplayed evidence"),
    }
    out.object_end();
    out.object_end();
    out.object_end();
}

/// Write the full text readout of one finding.
pub fn show_text(project: u32, detail: &w::FindingDetail, out: &mut Text) {
    row_text(project, &detail.row, false, out);
    out.put(b"\nproof: ");
    out.put(proof(&detail.row.proof));
    if let Some(why) = &detail.row.proof_why {
        out.put(b", because ");
        out.put(why);
    }
    if let Some(claim) = &detail.row.claim {
        claim_text(claim, out);
    }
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
    if let Some(ask) = &detail.row.ask {
        asked_text(ask, out);
    }
    if let Some(proved) = &detail.row.proved {
        proved_text(proved, out);
    }
    if let Some(rate) = &detail.rate {
        out.put(b"rate: ");
        out.number(u64::from(rate.failed));
        out.put(b" failed of ");
        out.number(u64::from(rate.opportunities));
        out.put(b" runs");
        if rate.frozen {
            out.put(b", frozen");
        }
        out.put(b"\n");
    }
    if let Some(trials) = &detail.trials {
        trials_text(trials, out);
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
fn trials_text(trials: &w::FlakeTrialsRow, out: &mut Text) {
    const MILLIS: u64 = 1000;
    out.put(b"trials: ");
    out.number(u64::from(trials.passed));
    out.put(b" of ");
    out.number(u64::from(trials.count));
    out.put(b" passed");
    if let Some(pinned) = &trials.pinned {
        out.put(b" at ");
        short_commit(pinned, out);
    }
    out.put(b", CPU ");
    out.number(trials.cpu_ms.checked_div(MILLIS).expect("milliseconds per second"));
    let fraction = trials.cpu_ms.checked_rem(MILLIS).expect("milliseconds per second");
    if fraction != 0 {
        out.put(b".");
        if fraction < 100 {
            out.put(b"0");
        }
        if fraction < 10 {
            out.put(b"0");
        }
        out.number(fraction);
    }
    out.put(b" s\n");
    if let Some(log) = &trials.log {
        log_text(log, out);
    }
}

fn log_text(log: &[u8], out: &mut Text) {
    let mut from = 0;
    for (at, byte) in log.iter().enumerate() {
        if *byte == b'\n' {
            from = log_line(log, from, at.checked_add(1).expect("newline inside log"), out);
        }
    }
    if from < log.len() {
        log_line(log, from, log.len(), out);
        out.put(b"\n");
    }
}

fn log_line(log: &[u8], from: usize, to: usize, out: &mut Text) -> usize {
    out.put(b"  ");
    out.put(log.get(from..to).expect("line within log"));
    to
}

fn short_commit(commit: &[u8; 32], out: &mut Text) {
    for byte in commit.iter().take(6) {
        out.put(&[skein_lib::bytes::hex_digit(byte >> 4_u8), skein_lib::bytes::hex_digit(byte & 15)]);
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
        short_commit(&landing.commit, out);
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
/// Encode a finding or area holder.
pub fn held_json(value: &w::Holder, out: &mut Encoder) {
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
/// Encode finding row fields, omitting delivery for `goal show`.
pub fn row_fields(project: u32, row: &w::FindingRow, include_delivery: bool, out: &mut Encoder) {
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
    out.key(b"proof");
    out.string(proof(&row.proof));
    out.key(b"proof_why");
    optional(row.proof_why.as_deref(), out);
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
/// Encode the full readout of one finding.
pub fn show_json(project: u32, detail: &w::FindingDetail, out: &mut Encoder) {
    out.object_start();
    row_fields(project, &detail.row, true, out);
    out.key(b"claim");
    claim_json(detail.row.claim.as_ref(), out);
    out.key(b"ask");
    ask_json(detail.row.ask.as_ref(), out);
    out.key(b"proved");
    proved_json(detail.row.proved.as_ref(), out);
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

fn success(bytes: Box<[u8]>) -> jig::Printed {
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}
#[must_use]
pub fn show(project: u32, detail: &w::FindingDetail, json: bool, limits: &jig::Limits) -> jig::Printed {
    if json {
        let bounds =
            skein_json::writer::Limits { depth: 16, length: u32::try_from(limits.result_bytes).expect("output bound") };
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
