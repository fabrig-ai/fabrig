//! A call joins its selected documents before answering once.
use super::{Cut, Limits, Text};
use crate::jig::runner::reads::Reading;
use jig_client::{Readout, contract as c};
use skein_json::writer::Encoder;
use skein_lib::Wall;
use skein_ui::phrases::Phrasebook;
#[expect(
    clippy::too_many_lines,
    reason = "read-set dispatch keeps each selected document and its joined limit values together"
)]
pub(super) fn text(
    reading: &Reading,
    me: Option<&c::Me>,
    book: &Phrasebook,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
    wall: Wall,
    out: &mut Text,
) {
    if let Some(person) = &reading.person {
        super::person_text(person, reading.person_answerer, me, book, out);
    }
    let call = &reading.called.call;
    if crate::jig::runner::providers::all(call) {
        super::settings::providers_text(reading, limits, vocabulary, out);
        return;
    }
    if call.tool == 1 {
        super::super::lists::inboxes(reading, limits, book, wall, out);
        return;
    }
    if let Some(thread) = &reading.thread {
        super::super::activity::chat(thread, reading.chat_asked(), call, limits, out);
        return;
    }
    for (&local, page) in reading.pages.range(..crate::jig::runner::proposal::FIRST) {
        if call.tool == crate::jig::rows::SETTINGS_AT && (local == 2 || local == 3) {
            continue;
        }
        match page {
            Readout::Jig(c::ReadResult::Value(c::ReadValue::TaskText(page))) => {
                super::super::task_source::text(page, limits, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(project))) => {
                super::projects::text(project, call, me, limits, vocabulary, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Deployment(deployment))) => {
                if call.tool == crate::jig::rows::WORKER_LIST_AT {
                    super::workers::text(deployment, out);
                    super::subjects::text_digest(b"workers", &super::super::Part::Workers(deployment), limits, out);
                } else {
                    super::census::text(deployment.census.as_deref(), out);
                }
            }
            Readout::Jig(c::ReadResult::Value(
                value @ (c::ReadValue::Settings(_)
                | c::ReadValue::Setting(_)
                | c::ReadValue::Revision(_)
                | c::ReadValue::Revisions(_)),
            )) => {
                super::settings::text(value, call, limits, vocabulary, reading.application.shown.as_ref(), out);
                if call.tool == crate::jig::rows::SETTINGS_AT {
                    super::settings::inventory_limits(reading, vocabulary, out);
                }
                super::settings::provider_marks(value, reading, out);
            }

            Readout::Jig(c::ReadResult::Value(value @ c::ReadValue::Proposal(_))) => {
                super::proposal::text(value, reading, limits, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(task))) => {
                super::task_with_specification(task, me, book, vocabulary, reading.specification.as_ref(), limits, out);
                vocabulary.task_next(task, out);
                super::subjects::text_digest(b"task", &super::super::Part::Task(task), limits, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(value)))
                if super::super::ended_proposal(value).is_some() =>
            {
                super::proposal::history_text(value, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(value))) => {
                ended_text(value, reading, me, book, limits, vocabulary, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) => {
                super::super::lists::tasks(page, call, limits, book, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Waits(page))) => {
                super::waits::page_text(page, reading.project.expect("waits project"), call, me, vocabulary, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page))) => {
                super::super::activity::page(page, call, limits, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Turn(turn))) => {
                super::super::turn::text(turn.task, turn.name, &turn.turn, call, limits, out);
            }

            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
                unreachable!("validated read value")
            }
        }
    }
    for (local, document) in &reading.documents {
        match local {
            3 => {
                let mut project = None;
                for page in reading.pages.values() {
                    if let Readout::Jig(c::ReadResult::Value(value)) = page
                        && let Some((task, _)) = super::super::read_task(value)
                    {
                        project = Some(task.project);
                        break;
                    }
                }
                super::super::lists::tree(document, project, book, out);
                super::subjects::text_digest(
                    b"tree",
                    &super::super::Part::delivery(document).expect("tree form"),
                    limits,
                    out,
                );
            }
            4 => {
                super::super::activity::run(document, reading.text.as_ref(), out);
                if call.tool != 4 {
                    super::subjects::text_digest(
                        b"run",
                        &super::super::Part::delivery(document).expect("run form"),
                        limits,
                        out,
                    );
                }
            }
            _ => unreachable!("selected watch"),
        }
    }
    if let Some(details) = &reading.task_details {
        vocabulary.task_details_text(crate::jig::render::TaskDetails::Read(details), out);
    }
}
fn ended_text(
    value: &c::Ended,
    reading: &Reading,
    me: Option<&c::Me>,
    book: &Phrasebook,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
    out: &mut Text,
) {
    let (task, result) = super::super::ended_task(value).expect("validated ended task");
    super::task_with_specification(task, me, book, vocabulary, reading.specification.as_ref(), limits, out);
    super::result_text(result, vocabulary, out);
    vocabulary.task_next(task, out);
    super::subjects::text_digest(b"task", &super::super::Part::Task(task), limits, out);
}
#[expect(clippy::too_many_lines, reason = "read-set dispatch keeps each selected document's encoding together")]
pub(super) fn encode(
    reading: &Reading,
    me: Option<&c::Me>,
    limits: &Limits,
    vocabulary: &dyn crate::jig::render::Parts,
    wall: Wall,
    out: &mut Encoder,
    asked_room: usize,
) {
    let mut cut = Cut::limited(limits.text);
    let budget = &mut cut;
    let call = &reading.called.call;
    if crate::jig::runner::providers::all(call) {
        super::settings::providers_encode(reading, out);
        return;
    }
    if call.tool == 1 && super::subjects::inbox_eligible(call) {
        super::subjects::encode_inbox_read(reading, limits, wall, out);
        return;
    }
    let compound = call.tool == 1 || (call.tool == 3 && !super::super::single_task(reading)) || call.tool == 4;
    if compound {
        out.object_start();
    }
    if let Some(person) = &reading.person {
        out.key(b"person_task");
        super::encode_person_task(person, out, budget);
    }
    for (local, page) in reading.pages.range(..crate::jig::runner::proposal::FIRST) {
        if call.tool == crate::jig::rows::SETTINGS_AT && (*local == 2 || *local == 3) {
            continue;
        }
        if reading.called.call.tool == 1 && *local == 5 && !super::super::lists::updates_fit(reading, limits.rows) {
            continue;
        }
        if reading.called.call.tool == 1 {
            out.key(if *local == 1 { b"needs" } else { b"updates" });
        }
        match page {
            Readout::Jig(c::ReadResult::Value(c::ReadValue::TaskText(page))) => {
                super::super::task_source::encode(page, limits, out);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(project))) => {
                super::projects::encode(project, call, me, limits, out, budget);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Deployment(deployment))) => {
                if call.tool == crate::jig::rows::WORKER_LIST_AT {
                    super::subjects::encode(&super::super::Part::Workers(deployment), limits, true, out);
                } else {
                    super::census::encode(deployment.census.as_deref(), out);
                }
            }
            Readout::Jig(c::ReadResult::Value(
                value @ (c::ReadValue::Settings(_)
                | c::ReadValue::Setting(_)
                | c::ReadValue::Revision(_)
                | c::ReadValue::Revisions(_)),
            )) => super::settings::encode_read(value, reading, out),

            Readout::Jig(c::ReadResult::Value(value @ c::ReadValue::Proposal(_))) => {
                super::proposal::encode(value, reading, out, budget);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(task))) => {
                if compound {
                    out.key(b"task");
                }
                let digest = crate::jig::digest::part(&super::super::Part::Task(task), limits);
                super::subjects::task_read(
                    task,
                    limits,
                    Some(digest),
                    vocabulary,
                    crate::jig::render::TaskDetails::from_read(reading.task_details.as_ref()),
                    out,
                );
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(value)))
                if super::super::ended_proposal(value).is_some() =>
            {
                super::proposal::encode_history(value, out, budget);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(value))) => {
                let details = match &reading.task_details {
                    Some(page) => Some((vocabulary, crate::jig::render::TaskDetails::Read(page))),
                    None => None,
                };
                encode_ended(value, compound, limits, details, out, budget);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) => {
                encode_tasks(reading, page, limits, out, budget);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Waits(page))) => {
                super::waits::encode_page(page, call, out, budget);
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page))) => {
                if compound {
                    out.key(b"activity");
                }
                let call = &reading.called.call;
                let task = crate::jig::call::number(call, 0).expect("activity task");
                budget.turn = Some(super::turn_window::Window::new(
                    call,
                    task,
                    c::TurnName { attempt: 0, number: 0 },
                    limits.part,
                ));
                let next = super::super::activity::read_on(page, call, limits.rows);
                super::encode_activity_page(
                    page,
                    super::super::lists::activity_limit(&reading.called.call, limits.rows),
                    next.as_deref(),
                    out,
                    budget,
                );
                budget.turn = None;
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Turn(turn))) => {
                encode_turn(reading, turn, limits, out, budget);
            }

            Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(page))) => {
                super::encode_owner_inbox_page(page, &reading.inbox, wall, out, budget);
            }
            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
                unreachable!("validated read value")
            }
        }
    }
    encode_documents(reading, limits, compound, out);
    if call.tool == crate::jig::rows::CHAT_AT {
        let task = crate::jig::call::number(call, 0).expect("chat task");
        super::super::task_source::asked_json(task, reading.chat_asked(), budget.room.min(asked_room), out);
    }
    if reading.called.call.tool == 1 {
        super::question::encode(reading, out);
        reading.parts.inbox_offers_json(&reading.inbox, out);
        out.key(b"read_on");
        match super::super::lists::inbox_cursor(reading, limits.rows) {
            Some(cursor) => out.string(&super::super::lists::read_on(&reading.called.call, 3, &cursor)),
            None => out.null(),
        }
    }
    if let Some(output) = reading.output_page() {
        out.key(b"output");
        output.encode(out);
    }
    if compound {
        out.object_end();
    }
}

fn encode_documents(reading: &Reading, limits: &Limits, compound: bool, out: &mut Encoder) {
    for (local, document) in &reading.documents {
        if compound {
            out.key(if *local == 3 { b"tree" } else { b"run" });
        }
        match document {
            c::Delivery::Tree(tree) => {
                super::subjects::encode(&super::super::Part::Tree(tree), limits, true, out);
            }
            c::Delivery::Run(_) | c::Delivery::RunState(_) => {
                super::subjects::encode(
                    &super::super::Part::delivery(document).expect("run form"),
                    limits,
                    reading.called.call.tool != 4,
                    out,
                );
            }
            c::Delivery::Project(_)
            | c::Delivery::Me(_)
            | c::Delivery::Task(_)
            | c::Delivery::Proposal(_)
            | c::Delivery::Chips(_)
            | c::Delivery::Inbox(_)
            | c::Delivery::Tasks(_)
            | c::Delivery::Settings(_)
            | c::Delivery::Deployment(_)
            | c::Delivery::Terminal(_)
            | c::Delivery::Summary(_)
            | c::Delivery::Accounts(_) => unreachable!("selected watch value"),
        }
    }
}

fn encode_tasks(reading: &Reading, page: &c::TaskPage, limits: &Limits, out: &mut Encoder, budget: &mut Cut) {
    let call = &reading.called.call;
    let next = super::super::lists::task_read_on(page, call);
    if super::subjects::tasks_eligible(call) {
        out.object_start();
        out.key(b"tasks");
        super::subjects::encode(&super::super::Part::TaskPage(page), limits, true, out);
        out.key(b"read_on");
        match next {
            Some(next) => out.string(&next),
            None => out.null(),
        }
        out.object_end();
    } else {
        super::encode_task_page(page, crate::jig::call::value(call, 4).is_some(), next.as_deref(), out, budget);
    }
}

fn encode_turn(reading: &Reading, turn: &c::ArchivedTurn, limits: &Limits, out: &mut Encoder, budget: &mut Cut) {
    budget.turn = Some(super::turn_window::Window::new(&reading.called.call, turn.task, turn.name, limits.part));
    super::encode_archived_turn(turn, out, budget);
    budget.turn = None;
}

fn encode_ended(
    value: &c::Ended,
    compound: bool,
    limits: &Limits,
    details: Option<(&dyn crate::jig::render::Parts, crate::jig::render::TaskDetails<'_>)>,
    out: &mut Encoder,
    budget: &mut Cut,
) {
    let (task, result) = super::super::ended_task(value).expect("validated ended task");
    if compound {
        out.key(b"task");
    }
    budget.digest = Some(crate::jig::digest::part(&super::super::Part::Task(task), limits));
    super::tasks::encode_ended_task_with_details(task, result, out, budget, details);
}
