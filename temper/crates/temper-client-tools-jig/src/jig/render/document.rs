//! Step-local document rendering; no borrowed document survives a step.
//! Creating bounds follow jig/docs/design/client/domain/contract/documents.md, 3.
//! A task's way fields follow temper/docs/design/client/ctl/ways.md, 4.
use super::amount;
mod account_lines;
mod account_programs;
mod account_text;
mod census;
mod projects;
mod projects_json;
mod proposal;
mod unread;
pub(super) mod waits;
mod workers;
pub(super) use proposal::projects_text;
pub use waits::{deferral_text, encode_deferral, wait_json, wait_text};
pub(super) mod question;
pub(crate) mod settings;
use super::{Text, acts};
use crate::jig::{Limits, runner::Printed};
use alloc::boxed::Box;
use jig_client::{
    contract::{Budgets, HeldRole, Me, Recipient, Requester, Task, WaitsOn, Whom},
    words::{self, WaitingWord, Word},
};
use skein_json::writer::Encoder;
use skein_ui::phrases::{PhraseLimits, Phrasebook};
#[derive(Debug)]
pub enum Document<'a> {
    Me(&'a Me),
    Budgets(Budgets),
    Accounts(accounts::Accounts<'a>),
    Task(&'a Task, Option<&'a Me>),
    EndedTask(&'a Task, &'a jig_client::contract::Result, Option<&'a Me>),
    ReadSet(&'a crate::jig::runner::reads::Reading, Option<&'a Me>, skein_lib::Wall),
    /// The task alone, retaining supplemental source words for a host's joined record.
    TaskRead(&'a crate::jig::runner::reads::Reading, Option<&'a Me>),
    Wait(waiting::Waiting<'a>),
    SizedTurn {
        task: u64,
        name: jig_client::contract::TurnName,
        bytes: u64,
    },
}
pub(super) fn result_json_bounds(limits: &Limits) -> skein_json::writer::Limits {
    skein_json::writer::Limits { depth: 32, length: u32::try_from(limits.result_bytes).expect("output bound fits") }
}

#[must_use]
pub fn print(
    document: Document<'_>,
    json: bool,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
) -> Printed {
    let accounts = match document {
        Document::Accounts(_) => true,
        Document::Me(_)
        | Document::Budgets(_)
        | Document::Task(..)
        | Document::EndedTask(..)
        | Document::ReadSet(..)
        | Document::TaskRead(..)
        | Document::Wait(_)
        | Document::SizedTurn { .. } => false,
    };
    let settings = match &document {
        Document::ReadSet(reading, ..) => {
            reading.called.call.tool >= crate::jig::rows::SETTINGS_AT
                && reading.called.call.tool <= crate::jig::rows::REVISIONS_AT
                || reading.called.call.tool == crate::jig::rows::PROPOSAL_AT
                || reading.called.call.tool == crate::jig::rows::PROJECT_SHOW_AT
                || reading.called.call.tool == crate::jig::rows::PROJECT_FUND_AT
                || reading.called.call.tool == crate::jig::rows::DEPLOYMENT_CENSUS_AT
        }
        Document::Me(_)
        | Document::Budgets(_)
        | Document::Accounts(_)
        | Document::Task(..)
        | Document::EndedTask(..)
        | Document::TaskRead(..)
        | Document::Wait(_)
        | Document::SizedTurn { .. } => false,
    };
    if settings {
        let bounds = result_json_bounds(limits);
        let mut measured = Encoder::measure(&bounds);
        encode(&document, limits, vocabulary, subject_digest(&document, limits), usize::MAX, &mut measured);
        if measured.measured().is_err() {
            return super::failure(b"result limit", json, 1);
        }
    }
    let stdout = if json {
        let digest = subject_digest(&document, limits);
        let bounds = if accounts {
            skein_json::writer::Limits { depth: 32, length: limits.text }
        } else {
            result_json_bounds(limits)
        };
        let Some(bytes) = json_bytes(&document, limits, vocabulary, digest, bounds) else {
            return super::failure(b"result limit", true, 1);
        };
        bytes
    } else {
        let book = vocabulary.phrasebook(limits.text);
        let mut measure = Text::measure();
        text(&document, &book, limits, vocabulary, &mut measure);
        let structural = measure.structural();
        let chat = if let Document::ReadSet(reading, ..) = &document {
            reading.called.call.tool == crate::jig::rows::CHAT_AT
        } else {
            false
        };
        if (settings || chat) && skein_lib::len_u64(structural) > limits.result_bytes {
            return super::failure(b"result limit", false, 1);
        }
        if accounts && structural > usize::try_from(limits.text).expect("text fits") {
            return super::failure(b"result limit", false, 1);
        }
        let text_bound = if settings {
            limits.words
        } else if chat {
            u32::try_from(u64::from(limits.text).min(limits.result_bytes)).expect("text bound fits")
        } else {
            limits.text
        };
        let mut measure = Text::bounded(text_bound, structural);
        text(&document, &book, limits, vocabulary, &mut measure);
        let mut out = measure.writing(text_bound, structural);
        text(&document, &book, limits, vocabulary, &mut out);
        let bytes = out.finish();
        if chat && skein_lib::len_u64(bytes.len()) > limits.result_bytes {
            return super::failure(b"result limit", false, 1);
        }
        bytes
    };
    Printed { file: crate::jig::FileEnd::Keep, status: 0, stdout, stderr: Box::default() }
}
fn json_bytes(
    document: &Document<'_>,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
    digest: Option<crate::jig::digest::Digest>,
    bounds: skein_json::writer::Limits,
) -> Option<Box<[u8]>> {
    match document {
        Document::ReadSet(reading, ..)
            if reading.activity_thinking && reading.called.call.tool == crate::jig::rows::ACTIVITY_AT =>
        {
            if let Some(jig_client::Readout::Jig(jig_client::contract::ReadResult::Value(
                jig_client::contract::ReadValue::Activity(page),
            ))) = reading.pages.get(&1)
            {
                return read_activity::json_page(page, &reading.called.call, limits, vocabulary, bounds);
            }
        }
        Document::Me(_)
        | Document::Budgets(_)
        | Document::Accounts(_)
        | Document::Task(..)
        | Document::EndedTask(..)
        | Document::ReadSet(..)
        | Document::TaskRead(..)
        | Document::Wait(_)
        | Document::SizedTurn { .. } => {}
    }
    let mut room = usize::MAX;
    let mut measure = Encoder::measure(&bounds);
    encode(document, limits, vocabulary, digest, room, &mut measure);
    let size = match measure.measured() {
        Ok(size) => size,
        Err(_) => {
            let Document::ReadSet(reading, ..) = document else { return None };
            reading.chat_asked()?;
            // Keep the activity and run intact. Their encoded size plus the
            // empty prefix with its continuation gives the request's remaining room.
            let mut measure = Encoder::measure(&bounds);
            encode(document, limits, vocabulary, digest, 0, &mut measure);
            let base = measure.measured().ok()?;
            // A prefix can cost six JSON bytes per byte, and its offset can gain digits.
            let spare = bounds.length.saturating_sub(base).saturating_sub(20);
            room = usize::try_from(spare.checked_div(6).expect("nonzero divisor")).expect("result bound fits");
            let mut measure = Encoder::measure(&bounds);
            encode(document, limits, vocabulary, digest, room, &mut measure);
            measure.measured().ok()?
        }
    };
    let mut write = Encoder::write(size, &bounds);
    encode(document, limits, vocabulary, digest, room, &mut write);
    Some(write.finish())
}

fn text(
    document: &Document<'_>,
    book: &Phrasebook,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
    out: &mut Text,
) {
    match document {
        Document::Wait(wait) => waiting::text(wait, book, limits, vocabulary, out),
        Document::Accounts(value) => accounts::text(*value, limits, vocabulary, out),
        Document::Me(me) => me_text(me, book, limits, out),
        Document::Budgets(budgets) => {
            super::budgets_text(*budgets, out);
            out.put(b"\n");
        }
        Document::Task(task, me) => {
            task_text(task, *me, book, vocabulary, limits, out);
            vocabulary.task_next(task, out);
        }
        Document::EndedTask(task, result, me) => {
            task_text(task, *me, book, vocabulary, limits, out);
            result_text(result, vocabulary, out);
            vocabulary.task_next(task, out);
        }
        Document::TaskRead(reading, me) => {
            if let Some(person) = &reading.person {
                person_text(person, reading.person_answerer, *me, book, vocabulary, out);
            }
            let (task, result) = task_read(reading);
            task_with_specification(task, *me, book, vocabulary, reading.specification.as_ref(), limits, out);
            if let Some(result) = result {
                result_text(result, vocabulary, out);
            }
            vocabulary.task_next(task, out);
        }
        Document::ReadSet(reading, me, wall) => read_sets::text(reading, *me, book, limits, vocabulary, *wall, out),
        Document::SizedTurn { task, name, bytes } => super::turn::sized(*task, *name, *bytes, true, vocabulary, out),
    }
    match document {
        Document::Me(me) => subjects::text_digest(b"me", &super::Part::Me(me), limits, out),
        Document::Task(task, _) | Document::EndedTask(task, _, _) => {
            subjects::text_digest(b"task", &super::Part::Task(task), limits, out);
        }
        Document::TaskRead(reading, _) => {
            subjects::text_digest(b"task", &super::Part::Task(task_read(reading).0), limits, out);
        }
        Document::Budgets(_)
        | Document::Accounts(_)
        | Document::ReadSet(..)
        | Document::SizedTurn { .. }
        | Document::Wait(_) => {}
    }
}
#[must_use]
pub fn phrasebook(text: u32) -> Phrasebook {
    let shapes = words::phrase_shapes(text);
    let limits = PhraseLimits {
        languages: 1,
        phrases: words::PHRASES,
        holes: 3,
        segments: words::PHRASES.checked_mul(8).expect("phrase segments"),
        text_bytes: 16_384,
        hole_bytes: text,
    };
    Phrasebook::load(shapes, Box::new([words::english()]), &limits).expect("checked jig phrases")
}
fn me_text(me: &Me, book: &Phrasebook, limits: &Limits, out: &mut Text) {
    out.put(b"party ");
    out.number(me.party.number);
    out.put(b" \xc2\xb7 ");
    out.words(me.party.login.bytes());
    out.put(b" \xc2\xb7 ");
    out.words(me.party.name.bytes());
    out.put(b"\nsign-in expires: ");
    out.put(&me.sign_in_expires.utc_second());
    out.put(b"\nbudgets: ");
    out.put(super::budgets_word(me.budgets));
    out.put(b"\nprojects:\n");
    for project in &me.projects {
        out.put(b"  ");
        out.number(u64::from(project.project));
        out.put(b" \xc2\xb7 ");
        out.words(project.name.bytes());
        out.put(b" \xc2\xb7 ");
        role(project.role, out);
        if let Some(pool) = &project.pool {
            out.put(b" \xc2\xb7 pool left ");
            amount(pool.left, out);
        }
        out.put(b"\n");
        if let Some(creating) = &project.creating {
            creating_text(creating, me, book, out);
        }
        if !project.templates.is_empty() {
            out.put(b"    templates:\n");
            for template in &project.templates {
                out.put(b"      ");
                out.number(u64::from(template.number));
                if let Some(name) = &template.name {
                    out.put(b" ");
                    out.put(name);
                }
                out.put(b"\n");
            }
        }
    }
    if !me.charters.is_empty() {
        out.put(b"charters:\n");
        for charter in &me.charters {
            out.put(b"  ");
            out.number(u64::from(charter.number));
            out.put(b" ");
            out.put(&charter.name);
            out.put(b"\n");
        }
    }
    out.put(b"needs: ");
    out.number(u64::from(me.needs_total));
    out.put(b" \xc2\xb7 questions ");
    out.number(u64::from(me.needs.questions));
    out.put(b" \xc2\xb7 proposals ");
    out.number(u64::from(me.needs.proposals));
    out.put(b" \xc2\xb7 escalations ");
    out.number(u64::from(me.needs.escalations));
    out.put(b" \xc2\xb7 person tasks ");
    out.number(u64::from(me.needs.person_tasks));
    if me.needs.words > 0 {
        out.put(b" \xc2\xb7 words ");
        out.number(u64::from(me.needs.words));
    }
    out.put(b"\nupdates: ");
    out.number(u64::from(me.updates.value));
    if me.updates.limited {
        out.put(b"+");
    }
    out.put(b"\nretention: ");
    out.number(me.retention.as_nanos().checked_div(1_000_000_000).expect("nonzero divisor"));
    out.put(b" seconds\n");
    offers::text(me, limits, out);
}
fn creating_text(creating: &jig_client::contract::Creating, me: &Me, book: &Phrasebook, out: &mut Text) {
    out.put(b"    creating within ");
    acts::create_bounds(&creating.within, out);
    match &creating.beyond {
        jig_client::contract::Beyond::Proposed { to } => acts::proposed(to, Some(me), out),
        jig_client::contract::Beyond::Refused(why) => {
            out.put(b"; refused beyond them: ");
            acts::refusal(why, book, out);
        }
    }
    out.put(b"\n    creating delegation: tasks = min(role tasks, deployment tree tasks) - 1; depth = role depth - 1");
    out.put(b"; the root task consumes one task and one depth level\n");
}
pub(super) fn role(role: HeldRole, out: &mut Text) {
    match role {
        HeldRole::Owner => out.put(b"owner"),
        HeldRole::Maintainer => out.put(b"maintainer"),
        HeldRole::Member => out.put(b"member"),
        HeldRole::Observer => out.put(b"observer"),
        HeldRole::Policy { role } => {
            out.put(b"role ");
            out.number(u64::from(role));
        }
    }
}
fn task_text(
    task: &Task,
    me: Option<&Me>,
    book: &Phrasebook,
    vocabulary: &dyn crate::jig::render::Parts,
    limits: &Limits,
    out: &mut Text,
) {
    task_with_specification(task, me, book, vocabulary, None, limits, out);
}
fn task_heading(
    task: &Task,
    me: Option<&Me>,
    book: &Phrasebook,
    vocabulary: &dyn crate::jig::render::Parts,
    out: &mut Text,
) {
    out.put(b"task ");
    out.number(task.chip.task);
    out.put(b" \xc2\xb7 ");
    match task.flags.conversation {
        true => out.put(b"chat"),
        false if task.goal == Some(task.chip.task) => out.put(b"goal"),
        false => match task.result_contract {
            jig_client::contract::TaskContractDocument::Job { .. } => {
                out.put(b"job");
                match task.chip.executor {
                    jig_client::contract::ChipExecutor::Job { kind } => {
                        out.put(b" ");
                        out.number(u64::from(kind));
                    }
                    jig_client::contract::ChipExecutor::Agent { .. }
                    | jig_client::contract::ChipExecutor::Procedure { .. }
                    | jig_client::contract::ChipExecutor::Party { .. }
                    | jig_client::contract::ChipExecutor::Role { .. } => {}
                }
            }
            jig_client::contract::TaskContractDocument::Approval { .. } => out.put(b"approval"),
            jig_client::contract::TaskContractDocument::Report { .. } => out.put(b"report"),
            jig_client::contract::TaskContractDocument::Verdict { .. } => out.put(b"verdict"),
            jig_client::contract::TaskContractDocument::Change { connector, kind, .. } => {
                vocabulary.change_kind(connector, kind, out);
            }
        },
    }
    out.put(b" \xc2\xb7 ");
    if task.chip.phase == jig_client::contract::Phase::Due && llm::waits_for_account(task) {
        out.put(b"Waiting for an account");
    } else {
        out.put(&book.say(0, Word::Phase(task.chip.phase).id(), &[]).expect("phase phrase").text);
    }
    out.put(b" \xc2\xb7 ");
    project(task.project, me, out);
    if let Some(priority) = task.priority {
        out.put(b" \xc2\xb7 priority ");
        out.number(u64::from(priority));
    } else {
        out.put(b" \xc2\xb7 untracked");
    }
}
fn task_with_specification(
    task: &Task,
    me: Option<&Me>,
    book: &Phrasebook,
    vocabulary: &dyn crate::jig::render::Parts,
    source: Option<&crate::jig::runner::specification::Specification>,
    limits: &Limits,
    out: &mut Text,
) {
    task_heading(task, me, book, vocabulary, out);
    out.put(b"\nasked: ");
    super::task_source::asked(task, source, vocabulary, out);
    out.put(b"\nrequester: ");
    requester(task.requester, me, out);
    out.put(b" \xc2\xb7 spent ");
    amount(task.budget.numbers.spent, out);
    out.put(b" of ");
    amount(task.budget.numbers.budget, out);
    match task.budget.deadline {
        None => out.put(b" \xc2\xb7 no deadline"),
        Some(wall) => {
            out.put(b" \xc2\xb7 deadline ");
            clock::deadline(wall, out);
        }
    }
    task_way(task, out);
    placed_hold::text(task, me, out);
    if let Some(instructions) = &task.instructions {
        instruction_words::text(instructions, out);
    }
    super::task_source::summary(task, vocabulary, out);
    task_settings::text(task.settings.as_ref(), out);
    dependencies::text(task, me, book, out);
    llm::text_choice(task.llm.as_ref(), out);
    llm::text_wait(task, limits, vocabulary, out);
    out.put(b"\nwaiting on: ");
    waiting(task, me, book, vocabulary, out);
    out.put(b"\n");
    unread::text(task, me, vocabulary, out);
    waits::text(task, me, vocabulary, out);
    waits::received_text(task, me, vocabulary, out);
    task_details(task, me, book, vocabulary, out);
}
fn task_way(task: &Task, out: &mut Text) {
    if task.work == 0 {
        return;
    }
    if let Some(way) = &task.recipes {
        // A chat's recipes use the reserved work name `chat`.
        if way.name.as_ref() == b"chat" {
            out.put(b"\nchat: ");
            out.put(&way.source);
            return;
        }
        out.put(b"\nway: ");
        out.put(&way.name);
        if !way.shown.is_empty() {
            out.put(b" \xc2\xb7 ");
            out.put(&way.shown);
        }
        out.put(b" \xc2\xb7 ");
        out.put(&way.source);
        out.put(b" \xc2\xb7 revision ");
        out.number(way.revision);
    }
    if let Some(recipe) = &task.recipe {
        out.put(b"\nrecipe: ");
        out.put(recipe);
        if task.work != task.chip.task {
            out.put(b" \xc2\xb7 work: task ");
            out.number(task.work);
        }
    }
}
fn task_details(
    task: &Task,
    me: Option<&Me>,
    book: &Phrasebook,
    vocabulary: &dyn crate::jig::render::Parts,
    out: &mut Text,
) {
    if let Some(context) = &task.context {
        out.put(b"plan: ");
        out.number(
            u64::from(context.impact.tasks.running)
                .checked_add(u64::from(context.impact.tasks.waiting))
                .expect("plan counts fit")
                .checked_add(u64::from(context.impact.tasks.held))
                .expect("plan counts fit"),
        );
        out.put(b" live (");
        out.number(u64::from(context.impact.tasks.running));
        out.put(b" running, ");
        out.number(u64::from(context.impact.tasks.waiting));
        out.put(b" waiting, ");
        out.number(u64::from(context.impact.tasks.held));
        out.put(b" held below)\n");
    }
    for resource in &task.resources {
        {
            out.put(b"resource: ");
            vocabulary.owner_part(&resource.part, out);
            out.put(b"\n");
        }
    }
    super::holds::text(task, vocabulary, out);
    acts::text(task, me, book, vocabulary, out);
}
pub(super) fn budget_hold_text(task: u64, book: &Phrasebook, out: &mut Text) {
    let word = Word::hold(&jig_client::contract::HoldCategory::Budget);
    out.put(&book.say(0, word.id(), &[skein_ui::phrases::Hole::Number(task)]).expect("budget hold phrase").text);
    out.put(b"\n");
}
fn requester(value: Requester, me: Option<&Me>, out: &mut Text) {
    match value {
        Requester::Person(party) => acts::party(party, me, out),
        Requester::Task(task) => {
            out.put(b"task ");
            out.number(task);
        }
        Requester::Deployment { project } => {
            out.put(b"deployment ");
            out.number(u64::from(project));
        }
    }
}
fn project(number: u32, me: Option<&Me>, out: &mut Text) {
    if let Some(me) = me {
        for project in &me.projects {
            if project.project == number {
                out.words(project.name.bytes());
                return;
            }
        }
    }
    out.put(b"project ");
    out.number(u64::from(number));
}
fn waiting(
    task: &Task,
    me: Option<&Me>,
    book: &Phrasebook,
    vocabulary: &dyn crate::jig::render::Parts,
    out: &mut Text,
) {
    match &task.waits_on {
        WaitsOn::Party { whom, task: at_task, kind, entries } => {
            match whom {
                Whom::Person(party) => acts::party(*party, me, out),
                Whom::Role { project, role } => {
                    acts::recipient(&Recipient::Role { project: *project, role: *role }, me, out);
                }
            }
            out.put(b": ");
            out.put(waits::entry_kind(*kind));
            if let Some(jig_client::contract::Wait {
                object: jig_client::contract::WaitObject::Entry { number, .. },
                ..
            }) = &task.wait
            {
                out.put(b" ");
                out.number(*number);
            }
            out.put(b" of task ");
            out.number(*at_task);
            out.put(b" \xc2\xb7 ");
            out.number(u64::from(*entries));
            out.put(b" waiting");
        }
        WaitsOn::Question { number } => {
            out.put(
                &book
                    .say(0, Word::waiting(&task.waits_on).id(), &[skein_ui::phrases::Hole::Number(*number)])
                    .expect("waiting phrase")
                    .text,
            );
        }
        WaitsOn::Dependencies { .. } | WaitsOn::Delegates | WaitsOn::News => {
            out.put(&book.say(0, Word::waiting(&task.waits_on).id(), &[]).expect("waiting phrase").text);
        }
        WaitsOn::Nothing => {
            let word = if task.hold.is_some() {
                Some(Word::Waiting(WaitingWord::Held))
            } else if llm::waits_for_account(task) {
                Some(Word::Waiting(WaitingWord::Account))
            } else if let Some(wait) = &task.wait {
                waits::object_text(wait, me, vocabulary, out);
                None
            } else {
                Some(Word::waiting(&task.waits_on))
            };
            if let Some(word) = word {
                out.put(&book.say(0, word.id(), &[]).expect("waiting phrase").text);
            }
        }
    }
    waits::summary(task.wait.as_ref(), task.nearest, out);
}

fn inline_words(bytes: &[u8]) -> Box<[u8]> {
    let mut words = skein_lib::bytes::copy_of(bytes);
    for byte in &mut words {
        if byte.is_ascii_control() {
            *byte = b' ';
        }
    }
    words
}

pub(super) fn utc(wall: skein_lib::Wall, out: &mut Text) {
    let minute = wall.as_secs() / 60;
    let hour = (minute / 60) % 24;
    if hour < 10 {
        out.put(b"0");
    }
    out.number(hour);
    out.put(b":");
    if minute % 60 < 10 {
        out.put(b"0");
    }
    out.number(minute % 60);
}
pub(super) fn run_end(value: &jig_client::contract::RunEnd, out: &mut Encoder) {
    read_owner_activity::encode_owner_run_end(value, out, &mut Cut::whole());
}

struct Cut {
    room: usize,
    left: u64,
    turn: Option<turn_window::Window>,
    subject: bool,
    digest: Option<crate::jig::digest::Digest>,
}
impl Cut {
    fn limited(text: u32) -> Self {
        Self { room: usize::try_from(text).expect("text limit fits"), ..Self::whole() }
    }

    fn whole() -> Self {
        Self { room: usize::MAX, left: 0, turn: None, subject: false, digest: None }
    }
    fn words(&mut self, bytes: &[u8], out: &mut Encoder) {
        let end = super::text_end(bytes, self.room);
        self.room = self.room.checked_sub(end).expect("within text budget");
        self.left = self
            .left
            .checked_add(u64::try_from(bytes.len().checked_sub(end).expect("within value")).expect("byte count fits"))
            .expect("within document budget");
        out.string(bytes.get(..end).expect("UTF-8 cut"));
    }
}
#[expect(clippy::disallowed_methods, reason = "each hex pair has exactly the two digits copied into it")]
pub fn hex(bytes: &[u8], out: &mut Encoder) {
    let mut hex = skein_lib::bytes::zeroed(bytes.len().checked_mul(2).expect("document bound fits"));
    for (pair, byte) in hex.as_chunks_mut::<2>().0.iter_mut().zip(bytes) {
        pair.copy_from_slice(&[skein_lib::bytes::hex_digit(byte >> 4u32), skein_lib::bytes::hex_digit(byte & 15)]);
    }
    out.string(&hex);
}
fn task_read(reading: &crate::jig::runner::reads::Reading) -> (&Task, Option<&jig_client::contract::Result>) {
    let Some(jig_client::Readout::Jig(jig_client::contract::ReadResult::Value(value))) = reading.pages.get(&1) else {
        unreachable!("validated task document")
    };
    super::read_task(value).expect("validated task document")
}
fn subject_digest(document: &Document<'_>, limits: &Limits) -> Option<crate::jig::digest::Digest> {
    match document {
        Document::Me(me) => Some(crate::jig::digest::part(&super::Part::Me(me), limits)),
        Document::Task(task, _) | Document::EndedTask(task, _, _) => {
            Some(crate::jig::digest::part(&super::Part::Task(task), limits))
        }
        Document::TaskRead(reading, _) => {
            Some(crate::jig::digest::part(&super::Part::Task(task_read(reading).0), limits))
        }
        Document::Budgets(_)
        | Document::Accounts(_)
        | Document::ReadSet(..)
        | Document::Wait(_)
        | Document::SizedTurn { .. } => None,
    }
}
fn encode(
    document: &Document<'_>,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
    digest: Option<crate::jig::digest::Digest>,
    asked_room: usize,
    out: &mut Encoder,
) {
    let mut cut = Cut::limited(limits.text);
    match document {
        Document::Wait(wait) => waiting::encode(wait, limits, vocabulary, out),
        Document::Accounts(value) => accounts::encode(*value, limits, true, out),
        Document::Me(me) => subjects::encode_as(&super::Part::Me(me), limits, digest, Some(vocabulary), out),
        Document::Budgets(budgets) => super::budgets_json(*budgets, out),
        Document::Task(task, _) => subjects::encode_as(&super::Part::Task(task), limits, digest, Some(vocabulary), out),
        Document::EndedTask(task, result, _) => {
            cut.digest = digest;
            tasks::encode_ended_task(task, result, out, &mut cut, vocabulary);
        }
        Document::TaskRead(reading, _) => {
            if let Some(person) = &reading.person {
                out.object_start();
                out.key(b"person_task");
                encode_person_task(person, out, &mut cut);
                out.key(b"task");
            }
            let (task, result) = task_read(reading);
            match result {
                Some(result) => {
                    cut.digest = digest;
                    tasks::encode_ended_task(task, result, out, &mut cut, vocabulary);
                }
                None => subjects::task_read(
                    task,
                    limits,
                    digest,
                    vocabulary,
                    super::TaskDetails::from_read(reading.task_details.as_ref()),
                    out,
                ),
            }
            if reading.person.is_some() {
                out.object_end();
            }
        }
        Document::ReadSet(reading, me, wall) => {
            read_sets::encode(reading, *me, limits, vocabulary, *wall, out, asked_room);
        }
        Document::SizedTurn { task, name, bytes } => {
            out.object_start();
            out.key(b"task");
            out.unsigned(*task);
            out.key(b"name");
            encode_turn_name(name, out, &mut cut);
            out.key(b"bytes");
            out.unsigned(*bytes);
            out.key(b"error");
            out.string(b"past the limit; report it");
            out.object_end();
        }
    }
}
mod admissions;
mod bounds;
mod chips;
mod creation;
mod endings;
mod hold_reasons;
mod hold_states;
mod holds;
mod limits;
mod llm;
mod me;
mod offers;
mod outcomes;
mod owner_authority;
mod owner_chips;
mod owner_links;
mod owner_resources;
mod parties;
mod parts;
mod placed_hold;
mod results;
mod runs;
mod runtime;
mod task_fields;
mod tasks;
mod templates;
use admissions::{encode_act_kind, encode_active_run, encode_actor, encode_admission};
use bounds::{encode_admission_limit, encode_attempt_failure, encode_beyond, encode_bounds, encode_call_identity};
use chips::{encode_chip, encode_closing, encode_closing_stage};
use creation::{
    encode_count, encode_create_bounds, encode_creating, encode_current_hold, encode_decision,
    encode_document_specification, encode_document_text, encode_effect,
};
use endings::{encode_ending, encode_executor, encode_failure_class, encode_field_rule};
use hold_reasons::{encode_hold_reason, encode_impact};
use hold_states::{encode_hold_category, encode_hold_failure};
use holds::{encode_funder, encode_held_role, encode_held_runtime};
use limits::{encode_lacking, encode_limit};
use me::{encode_live_delegate, encode_malformed, encode_me, encode_moved, encode_offered, encode_owner_authority};
use outcomes::{encode_proposer, encode_recipient, encode_refusal, encode_release_effect, encode_result};
use owner_authority::{
    encode_owner_authority_document, encode_owner_authority_executor, encode_owner_budget, encode_owner_chip_details,
    encode_owner_chip_ending, encode_owner_chip_hold,
};
use owner_chips::{
    encode_owner_chip_phase, encode_owner_chip_work, encode_owner_delegation, encode_owner_escalation_holder,
    encode_owner_executor, encode_owner_failure_tries,
};
use owner_links::{
    encode_owner_person_wait, encode_owner_prior_phase, encode_owner_requester, encode_owner_resource_line,
    encode_owner_resource_scope, encode_owner_task_link,
};
use owner_resources::{
    encode_owner_grant, encode_owner_hold_escalation, encode_owner_kind_implication, encode_owner_numbers,
    encode_owner_part, encode_owner_pattern, encode_owner_person_stall_notice,
};
use parties::{
    encode_part_scope, encode_party, encode_party_kind, encode_person_address, encode_phase, encode_phase_counts,
    encode_pool_ledger, encode_proposal_key,
};
use parts::{encode_owner_wake_policy, encode_parameter_document, encode_part};
use results::{encode_result_details, encode_result_field, encode_result_value, encode_results_wake, encode_retention};
use runs::{encode_retry_notice, encode_revision, encode_run_observation, encode_run_stage};
use runtime::{encode_runtime, encode_specification_document, encode_spend_line, encode_subscription};
use task_fields::{
    encode_task_contract_document, encode_task_flags, encode_task_hold, encode_task_resource, encode_task_result,
    encode_template,
};
use tasks::{encode_subscription_kind, encode_task};
use templates::{
    encode_template_deadline, encode_template_executor, encode_verdict_choice, encode_waits_on, encode_wake_rule,
    encode_writer_slot,
};

mod read_activity;
use read_activity::encode_archived_turn;

mod read_turns;
use read_turns::{
    encode_current_call, encode_live_call, encode_provisional_turn_name, encode_turn_name, encode_turn_read,
};

mod read_queries;
use read_queries::{encode_cursor, encode_owner_phase_counts, encode_task_line, encode_task_page};

mod read_inbox;
use read_inbox::encode_owner_inbox_page;

mod read_owner_activity;
use read_owner_activity::encode_owner_activity_line;

mod read_owner_words;
use read_owner_words::encode_owner_message_kind;

mod read_watches;
use read_watches::{encode_object_key, encode_owner_tree, encode_run_state, encode_run_text};

mod read_sets;

mod turn_window;

pub(super) fn part(part: &jig_client::contract::ApplicationPart, out: &mut Text) {
    let limits = skein_json::writer::Limits { depth: 32, length: u32::MAX };
    let mut budget = Cut { room: 0, left: 0, turn: None, subject: false, digest: None };
    let mut measure = Encoder::measure(&limits);
    encode_part(part, &mut measure, &mut budget);
    let size = measure.measured().expect("bounded part identity");
    let mut write = Encoder::write(size, &limits);
    encode_part(part, &mut write, &mut budget);
    out.put(&write.finish());
}

mod act_answers;
use act_answers::encode_answer;
pub(super) use act_answers::reissued_json;
pub fn answer_json(answer: &jig_client::contract::Answer, out: &mut Encoder) {
    let mut budget = Cut { room: usize::MAX, left: 0, turn: None, subject: false, digest: None };
    encode_answer(answer, out, &mut budget);
}
pub(super) fn recipient_json(to: &Recipient, out: &mut Encoder) {
    let mut budget = Cut { room: usize::MAX, left: 0, turn: None, subject: false, digest: None };
    encode_recipient(to, out, &mut budget);
}

pub fn refusal_json(refusal: &jig_client::contract::Refusal, out: &mut Encoder) {
    let mut budget = Cut { room: usize::MAX, left: 0, turn: None, subject: false, digest: None };
    encode_refusal(refusal, out, &mut budget);
}

pub mod subjects;
pub use subjects::part_bytes;

fn subject_end(digest: Option<crate::jig::digest::Digest>, out: &mut Encoder) {
    if let Some(digest) = digest {
        out.key(b"digest");
        out.string(&digest.hex());
    }
    out.object_end();
}

pub(crate) mod waiting;

pub(crate) mod accounts;

pub mod clock;
mod dependencies;
mod instruction_words;
mod result_words;
mod task_settings;
use result_words::text as result_text;

// jig/docs/design/client/domain/contract/requests.md, 2: person answers name their revision and offers.
fn person_text(
    person: &jig_client::contract::PersonTask,
    answerer: Option<u64>,
    me: Option<&Me>,
    book: &Phrasebook,
    parts: &dyn super::Parts,
    out: &mut Text,
) {
    out.put(b"person task ");
    out.number(person.task.task);
    out.put(b" --rev ");
    out.number(person.revision.value);
    out.put(b"\n");
    out.words(person.spec.specification.words.bytes());
    if person.spec.cut {
        out.put(b" (cut)");
    }
    out.put(b"\ncontract: ");
    person_contract_text(&person.contract, out);
    if let Some(party) = answerer {
        out.put(b"\nanswered by: ");
        acts::party(party, me, out);
    } else if let Some(party) = person.taken_by {
        out.put(b"\ntaken by: ");
        acts::party(party, me, out);
    } else if person.task.phase != jig_client::contract::Phase::Closing {
        out.put(b"\ntaken by: none");
    }
    out.put(b"\nacts:\n");
    for offer in &person.acts {
        out.put(b"  ");
        person_call(person, offer.act, parts, out);
        match &offer.admission {
            jig_client::contract::Admission::Allowed => {}
            jig_client::contract::Admission::Refused(why) => {
                out.put(b": ");
                acts::refusal(why, book, out);
            }
            jig_client::contract::Admission::Proposed { to } => acts::proposed(to, me, out),
            jig_client::contract::Admission::Bounded { .. } if offer.act == jig_client::contract::ActKind::Amend => {}
            jig_client::contract::Admission::Bounded { within, .. } => acts::bounds(within, out),
        }
        out.put(b"\n");
    }
}
fn person_contract_text(contract: &jig_client::contract::TaskContractDocument, out: &mut Text) {
    use jig_client::contract::TaskContractDocument as C;
    match contract {
        C::Report { words } => {
            out.put(b"words, at most ");
            out.number(u64::from(*words));
        }
        C::Verdict { choices, cut } => {
            out.put(b"choice\n");
            for choice in choices {
                out.put(b"  ");
                out.number(u64::from(choice.code));
                out.put(b" (reason bytes ");
                out.number(u64::from(choice.words));
                out.put(b")\n");
            }
            if *cut {
                out.put(b"  (choices cut)\n");
            }
        }
        C::Approval { state, .. } => {
            out.put(b"approve state ");
            let hex = crate::jig::argv::value::encode(
                &[],
                crate::jig::table::Kind::Cursor,
                &crate::jig::call::Value::Cursor(state.clone()),
            )
            .expect("bounded state hexadecimal");
            out.put(&hex);
        }
        C::Job { .. } | C::Change { .. } => out.put(b"owner result"),
    }
}
fn person_call(
    person: &jig_client::contract::PersonTask,
    act: jig_client::contract::ActKind,
    parts: &dyn super::Parts,
    out: &mut Text,
) {
    use super::{ShellCall, next_step};
    use crate::jig::{call::Value, rows};
    use jig_client::contract::{ActKind, TaskContractDocument as C};
    let task = person.task.task;
    let (tool, row) = match act {
        ActKind::Take => (rows::TAKE_AT, &rows::TAKE),
        ActKind::HandBack => (rows::HAND_BACK_AT, &rows::HAND_BACK),
        ActKind::Answer => {
            let form = match person.contract {
                C::Verdict { .. } => 1,
                C::Approval { .. } => 3,
                C::Report { .. } | C::Job { .. } | C::Change { .. } => 2,
            };
            out.put(&next_step::person_answer(parts, task, person.revision.value, form, true));
            return;
        }
        ActKind::Amend => {
            out.put(&acts::amend(parts, task, None));
            return;
        }
        ActKind::Talk
        | ActKind::Leave
        | ActKind::Message
        | ActKind::Accept
        | ActKind::Reject
        | ActKind::PassUp
        | ActKind::Release
        | ActKind::LeaveHeld
        | ActKind::Stop
        | ActKind::Cancel
        | ActKind::Move
        | ActKind::Reorder
        | ActKind::Seen
        | ActKind::EditNote
        | ActKind::DeleteNote
        | ActKind::Adopt
        | ActKind::ChangePolicy
        | ActKind::SetRoles
        | ActKind::MakeService
        | ActKind::RemoveProject
        | ActKind::Rename
        | ActKind::SetPool
        | ActKind::Withdraw => {
            // No person-task call form for the other offers is supplied by this document.
            out.put(acts::name(act));
            out.put(b" ");
            out.number(task);
            out.put(b" --key KEY");
            return;
        }
    };
    let call = next_step::call(tool, row, 0, &[(b"task", Value::Number(task))]);
    out.put(&parts.print_call(&call, b"", ShellCall::KeyPlaceholder));
}
fn encode_person_task(person: &jig_client::contract::PersonTask, out: &mut Encoder, budget: &mut Cut) {
    out.object_start();
    out.key(b"task");
    encode_chip(&person.task, out, budget);
    out.key(b"revision");
    encode_revision(person.revision, out, budget);
    out.key(b"spec");
    encode_specification_document(&person.spec, out, budget);
    out.key(b"address");
    encode_person_address(&person.address, out, budget);
    out.key(b"taken_by");
    match person.taken_by {
        Some(party) => out.unsigned(party),
        None => out.null(),
    }
    out.key(b"contract");
    encode_task_contract_document(&person.contract, out, budget);
    out.key(b"acts");
    out.array_start();
    for offer in &person.acts {
        encode_offered(offer, out, budget);
    }
    out.array_end();
    out.key(b"cut");
    out.boolean(person.cut);
    out.object_end();
}

/// Encode a whole task line for a host's joined record.
pub fn task_line(value: &jig_client::contract::TaskLine, out: &mut Encoder) {
    let mut cut = Cut::whole();
    encode_task_line(value, out, &mut cut);
}
/// Encode fields inside a host's task-line object, so it may add its own facts.
pub fn task_line_fields(value: &jig_client::contract::TaskLine, out: &mut Encoder) {
    let mut cut = Cut::whole();
    read_queries::encode_task_line_fields(value, out, &mut cut);
}
/// Encode the supplied requester using jig's integer JSON form.
pub fn requester_json(value: &Requester, out: &mut Encoder) {
    let mut cut = Cut::whole();
    encode_owner_requester(value, out, &mut cut);
}
