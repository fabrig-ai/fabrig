use super::fixtures::{self as f, panel as p, task as t};

use crate::look;

use jig_client::{Down, Up, Watchable, contract as c};

use skein_lib::{List, Queue, Token};

use skein_ui::{Role, Tree};

use temper_client_domain::{Domain, Event, Request, forge};

use temper_client_protocol_wire::{self as wire, v1 as w};

const TASK: u64 = 9;

fn event(root: &mut Domain, up: Up) -> Queue<Request> {
    let limits = f::limits();
    let mut out = Queue::uncapped();
    temper_client_domain::step(
        root,
        &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits },
        Event::Client { event: jig_client::Event::Up { up } },
        &mut out,
    );
    out
}

fn opened() -> (Domain, Token, Token) {
    let mut task = t::document();
    task.chip.task = TASK;
    let c::ChipPhaseFacts { details, .. } = task.chip.details.as_mut();
    details.procedure =
        Some(c::Part { connector: f::FORGE, kind: c::PartKind::Procedure, key: c::PartKey::Number(TASK) });
    task.priority = Some(3);
    task.chip.executor = c::ChipExecutor::Procedure { connector: f::FORGE + 1, kind: 1 };
    let (mut root, watch, forges) = t::supplied_root_with_forges(task.clone(), false);
    task.chip.executor = c::ChipExecutor::Procedure { connector: f::FORGE, kind: 1 };
    let mut out =
        event(&mut root, Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) });
    let mut family = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject: Watchable::Family { .. }, .. } },
        } = request
        {
            assert!(family.is_none());
            family = Some(watch);
            event(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
        }
    }
    (root, family.expect("family_open"), forges)
}

fn deliver(root: &mut Domain, watch: Token, panel: &w::ChangePanel) {
    event(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::change_panel(panel),
            },
            digest: [0; 32],
        },
    );
}

pub(super) fn parts(step: w::Step) -> w::ChangePanel {
    let mut parts = p::panel(TASK, step);
    parts.owner = Box::from(*b"acme");
    parts.name = Box::from(*b"shop");
    parts.branch = Box::from(*b"temper/9");
    parts.landing = Box::from(*b"main");
    parts.pull = Some(w::Pull { number: 23, address: Box::from(*b"https://forge.example/acme/shop/pull/23") });
    parts.hold = None;
    parts.runs = None;
    parts.gates = List::with_capacity(0);
    parts
}

fn panel(parts: w::ChangePanel) -> w::ChangePanel {
    parts
}

pub(super) fn draw(parts: w::ChangePanel) -> Tree {
    let (mut root, watch, _) = opened();
    deliver(&mut root, watch, &panel(parts));
    draw_root(&root, &f::words())
}

fn draw_root(root: &Domain, words: &crate::words::Words) -> Tree {
    let limits = crate::Limits::of(&f::limits(), words).unwrap();
    let mut builder = skein_ui::Builder::new(&limits.tree);
    crate::pages::task::main(
        &mut builder,
        root,
        words,
        &mut crate::bindings::Bindings::new(limits.tree.bindings),
        f::limits().client.domain.rows,
        &mut crate::words::Times::new(super::fixtures::NOW),
        &crate::forge_sign_in::Forges::new(),
    );
    builder.finish()
}

fn position(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    for (index, span) in bytes.windows(needle.len()).enumerate() {
        if span == needle {
            return Some(index);
        }
    }
    None
}

pub(super) fn contains(tree: &Tree, value: &str) -> bool {
    position(&f::text(tree), value.as_bytes()).is_some()
}

pub(super) fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).unwrap();
    }
    let mut writer = skein_lib::Writer::new(length);
    for part in parts {
        writer.put(part).unwrap();
    }
    writer.finish()
}

fn task_name(task: u64) -> Box<[u8]> {
    joined(&[b"Task ", skein_lib::Decimal::of(task).as_bytes()])
}

pub(super) fn styled(tree: &Tree, token: skein_ui::Style) -> Box<[usize]> {
    let mut found = List::with_capacity(u32::try_from(tree.nodes().len()).unwrap());
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&token) {
            found.push(index).unwrap();
        }
    }
    found.into_boxed()
}

fn queued(place: u32, names: &[u64]) -> w::Step {
    let mut ahead = List::with_capacity(u32::try_from(names.len()).unwrap());
    for n in names {
        ahead.push(*n).unwrap();
    }
    w::Step::Queued(w::Queued { place, ahead })
}

pub(super) fn repair(reason: w::Reason) -> w::Step {
    w::Step::Repairing(w::Repairing { reason })
}

#[test]
fn shown_header_has_its_tag_pull_and_optional_safe_external_link() {
    let mut parts = parts(w::Step::Opening);
    parts.checks = Some(w::HeadChecks { head: [0xab; 32], finish: w::FinishCheck::NoHook, base: None });
    for (pull, expected, link) in [
        (parts.pull.clone(), "PR #23 · acme/shop · temper/9 → main", true),
        (Some(w::Pull { number: 23, address: Box::default() }), "PR #23 · acme/shop · temper/9 → main", false),
        (
            Some(w::Pull { number: 23, address: Box::from(*b"javascript:bad") }),
            "PR #23 · acme/shop · temper/9 → main",
            false,
        ),
        (None, "No pull request yet · acme/shop · temper/9 → main", false),
    ] {
        parts.pull = pull;
        let tree = draw(parts.clone());
        assert_eq!(styled(&tree, look::CHANGE_TAG).len(), 1);
        assert!(contains(&tree, "Change · Task 9"));
        assert!(!contains(&tree, "Goal · priority"));
        assert!(contains(&tree, expected));
        assert!(contains(&tree, "No finish hook at abababa."));
        assert!(!contains(&tree, "Shown on the forge."));
        let mut external = List::with_capacity(1);
        for node in tree.nodes() {
            if node.role == Role::Link && node.external.is_some() {
                external.push(node).unwrap();
            }
        }
        assert_eq!(external.len(), u32::from(link));
        if link {
            assert_eq!(external.as_slice()[0].external.as_deref().unwrap(), b"https://forge.example/acme/shop/pull/23");
            assert!(contains(&tree, "View on forge ↗"));
        }
    }
}

#[test]
fn direct_files_keep_the_panel_order_and_say_how_many_are_unnamed() {
    let mut panel = parts(w::Step::Gating);
    panel.direct = true;
    panel.pull = None;
    let tree = draw(panel.clone());
    assert!(contains(&tree, "Files not read yet."));

    let mut compare = w::Compare { base: [0; 32], address: Box::default(), files: List::with_capacity(2), changed: 5 };
    panel.compare = Some(compare.clone());
    assert!(contains(&draw(panel.clone()), "Files not read yet."));
    compare.files.push(Box::from(*b"src/main.rs")).unwrap();
    compare.files.push(Box::from(*b"README.md")).unwrap();
    panel.compare = Some(compare.clone());
    let tree = draw(panel.clone());
    let mut lines = tree.nodes().iter().enumerate();
    for expected in ["src/main.rs", "README.md", "and 3 more"] {
        let mut shown = false;
        for (index, node) in lines.by_ref() {
            if node.role == Role::Paragraph && f::node_text(&tree, index).as_ref() == expected.as_bytes() {
                shown = true;
                break;
            }
        }
        assert!(shown, "{expected}");
    }
    let page = f::text(&tree);
    assert!(position(&page, b"Waiting for its gates at its head.").unwrap() < position(&page, b"src/main.rs").unwrap());
    assert!(!contains(&tree, "Files not read yet."));
    assert!(!contains(&tree, "View its changes"));

    compare.changed = 2;
    panel.compare = Some(compare);
    let tree = draw(panel);
    assert!(contains(&tree, "README.md"));
    assert!(!contains(&tree, " more"));
}

#[test]
fn head_checks_are_drawn_only_when_the_panel_names_them() {
    const CHECKED_HEAD: [u8; 32] =
        [0x89, 0xab, 0xcd, 0xef, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for direct in [false, true] {
        let mut panel = parts(w::Step::Gating);
        panel.direct = direct;
        if direct {
            panel.pull = None;
        }
        let unread = draw(panel.clone());
        for phrase in ["Finish hook passed at", "No finish hook at", "No finish ran at"] {
            assert!(!contains(&unread, phrase));
        }
        for (finish, expected) in [
            (w::FinishCheck::Passed, "Finish hook passed at 89abcde."),
            (w::FinishCheck::NoHook, "No finish hook at 89abcde."),
            (w::FinishCheck::NotRun, "No finish ran at 89abcde."),
        ] {
            panel.checks = Some(w::HeadChecks { head: CHECKED_HEAD, finish, base: None });
            assert!(contains(&draw(panel.clone()), expected), "{expected}");
        }
    }
}

#[test]
fn each_step_draws_its_current_done_slots_and_its_sentence() {
    for (step, current, sentence, queue_word) in [
        (
            w::Step::Ready(w::InLanding { landing: Some(61) }),
            Some(4),
            "Ready: its landing, task 61, lands it.",
            "Queued",
        ),
        (w::Step::Ready(w::InLanding { landing: None }), Some(4), "Ready: waiting for room for its landing.", "Queued"),
        (
            w::Step::Preparing(w::InLanding { landing: Some(61) }),
            Some(4),
            "Being rebased onto main for its landing.",
            "Queued",
        ),
        (w::Step::Producing, Some(0), "Producing its branch.", "Queued"),
        (w::Step::Opening, Some(1), "Opening its pull request.", "Queued"),
        (w::Step::Recreating, Some(1), "Making its branch again at the head temper last knew.", "Queued"),
        (w::Step::Reopening, Some(1), "Reopening its pull request.", "Queued"),
        (w::Step::Checking, Some(2), "Waiting for CI at its head.", "Queued"),
        (w::Step::Gating, Some(3), "Waiting for its gates at its head.", "Queued"),
        (queued(2, &[7]), Some(4), "2nd in the queue for main, after Task 7.", "Queued · 2nd"),
        (w::Step::First, Some(4), "First in the queue for main.", "Queued · 1st"),
        (w::Step::Updating, Some(4), "Updating from main.", "Queued"),
        (w::Step::Resolving, Some(4), "Resolving its conflicts with main.", "Queued"),
        (repair(w::Reason::Ci), Some(2), "Repairing: CI failed at its head.", "Queued"),
        (
            repair(w::Reason::Gate(w::GateReason { gate: 33 })),
            Some(3),
            "Repairing: gate 33 asked for changes.",
            "Queued",
        ),
        (repair(w::Reason::Semantic), Some(4), "Repairing: CI failed at its updated head.", "Queued"),
        (repair(w::Reason::Review), Some(3), "Repairing: a person asked for changes on the forge.", "Queued"),
        (w::Step::Landing, Some(5), "Merging at its head.", "Queued"),
        (w::Step::Landed(w::Landed { merge: [0xab; 32] }), None, "Landed · merge commit abababa", "Queued"),
    ] {
        let tree = draw(parts(step));
        let steps = styled(&tree, look::STEP);
        assert_eq!(steps.len(), 6);
        assert_eq!(styled(&tree, look::STEP_DONE).len(), current.unwrap_or(6));
        assert_eq!(styled(&tree, look::STEP_CURRENT).len(), usize::from(current.is_some()));
        for (slot, index) in steps.iter().enumerate() {
            let node = &tree.nodes()[*index];
            assert_eq!(node.states.as_slice().contains(&skein_ui::State::Current), current == Some(slot));
            assert_eq!(
                node.states.as_slice().contains(&skein_ui::State::Completed),
                node.styles.as_slice().contains(&look::STEP_DONE)
            );
        }
        assert_eq!(f::node_text(&tree, steps[4]).as_ref(), queue_word.as_bytes());
        assert!(contains(&tree, sentence), "{sentence}");
    }
}

#[test]
fn a_copy_hold_shows_the_repair_line_before_its_notice() {
    const GATE: u64 = 7;
    for (reason, line) in [
        (w::Reason::Gate(w::GateReason { gate: GATE }), b"Repairing: gate 7 asked for changes.".as_slice()),
        (w::Reason::Ci, b"Repairing: CI failed at its head."),
    ] {
        let mut panel = parts(repair(reason));
        panel.hold = Some(w::Hold::Copy);
        let text = f::text(&draw(panel));
        let notice = b"Held while repairing: its copy is responsible for the repair.";
        let repair = position(&text, line).expect("repair line names what asked for the repair");
        let copy = position(&text, notice).expect("copy hold has its own notice");
        assert!(repair < copy);
    }
}

#[test]
fn a_landing_repair_names_its_gate_at_the_queued_step() {
    let step = repair(w::Reason::Landing(w::GateReason { gate: 7 }));
    let tree = draw(parts(step));
    let current = styled(&tree, look::STEP_CURRENT);
    assert_eq!(current.len(), 1);
    assert_eq!(f::node_text(&tree, current[0]).as_ref(), b"Queued");
    assert!(contains(&tree, "Repairing: landing gate 7 failed."));
}

#[test]
fn queues_keep_the_sentence_and_each_named_tasks_link() {
    for (place, names, sentence) in [
        (1, &[][..], "1st in the queue for main."),
        (2, &[7][..], "2nd in the queue for main, after Task 7."),
        (3, &[7, 9][..], "3rd in the queue for main, after Task 7 and Task 9."),
        (4, &[7, 9][..], "4th in the queue for main, after Task 7, Task 9 and 1 more."),
        (3, &[][..], "3rd in the queue for main, after 2 tasks."),
        (2, &[][..], "2nd in the queue for main, after 1 task."),
    ] {
        let tree = draw(parts(queued(place, names)));
        let mut line = None;
        for (index, node) in tree.nodes().iter().enumerate() {
            if node.role == Role::Slot && f::node_text(&tree, index).as_ref() == sentence.as_bytes() {
                line = Some(index);
                break;
            }
        }
        let line = line.expect(sentence);
        let end = line + usize::try_from(tree.nodes()[line].size).unwrap();
        let mut links = List::with_capacity(2);
        for node in &tree.nodes()[line..end] {
            if node.role == Role::Link {
                links.push(node).unwrap();
            }
        }
        assert_eq!(usize::try_from(links.len()).unwrap(), names.len());
        for (node, task) in links.as_slice().iter().zip(names) {
            assert_eq!(node.name.as_deref().unwrap(), task_name(*task).as_ref());
        }
    }
}

#[test]
fn the_running_task_has_its_link_after_the_step_line() {
    let mut parts = parts(w::Step::Producing);
    parts.runs = Some(29);
    let tree = draw(parts);
    assert!(f::find(&tree, Role::Link, b"Task 29").is_some());
    let text = f::text(&tree);
    assert!(position(&text, b"Producing its branch.").unwrap() < position(&text, b"Task 29").unwrap());
}

#[test]
fn each_hold_draws_its_step_and_exact_reason_as_a_notice() {
    for (hold, reason) in [
        (w::Hold::Stalled, "its wait stalled"),
        (w::Hold::Repairs, "its repairs are spent"),
        (w::Hold::Questions, "its questions are spent"),
        (w::Hold::Resolutions, "its resolutions are spent"),
        (w::Hold::Updates, "its updates are spent"),
        (w::Hold::Moved, "its branch was moved on the forge"),
        (w::Hold::Missing, "its branch is missing on the forge"),
        (w::Hold::Closed, "its pull request was closed on the forge"),
        (w::Hold::Retargeted, "its pull request was retargeted on the forge"),
        (w::Hold::Failed, "a change stopped: a delegate or forge effect failed"),
        (w::Hold::Runner, "CI's runner kept failing"),
        (w::Hold::RedStands, "a red stands after a repair that changed nothing"),
        (w::Hold::CloseRefused, "the close check refused the branch"),
        (w::Hold::Copy, "its copy is responsible for the repair"),
        (w::Hold::GoalBase, "the landing base gained .goal/"),
        (w::Hold::Rejected, "a person rejected a gate"),
    ] {
        let mut parts = parts(w::Step::First);
        parts.hold = Some(hold);
        let tree = draw(parts);
        let notice = styled(&tree, look::CHANGE_HOLD);
        assert_eq!(notice.len(), 1);
        assert_eq!(
            f::node_text(&tree, notice[0]).as_ref(),
            joined(&[b"Held while first in the queue: ", reason.as_bytes(), b"."]).as_ref()
        );
    }
}

#[test]
fn an_outbox_wait_draws_a_notice_after_the_step_line() {
    let mut parts = parts(w::Step::Opening);
    parts.wait = Some(w::ChangeWait::OutboxRoom);
    let tree = draw(parts.clone());
    let notices = styled(&tree, look::CHANGE_HOLD);
    assert_eq!(notices.len(), 1);
    let notice = b"Waiting for room in the forge outbox.";
    assert_eq!(f::node_text(&tree, notices[0]).as_ref(), notice);
    let text = f::text(&tree);
    assert!(position(&text, b"Opening its pull request.").unwrap() < position(&text, notice).unwrap());
    parts.wait = None;
    assert!(styled(&draw(parts), look::CHANGE_HOLD).is_empty());
}
#[test]
fn a_held_change_with_an_outbox_wait_draws_its_hold_alone() {
    let mut parts = parts(w::Step::Opening);
    parts.wait = Some(w::ChangeWait::OutboxRoom);
    parts.hold = Some(w::Hold::Stalled);
    let tree = draw(parts);
    let notices = styled(&tree, look::CHANGE_HOLD);
    assert_eq!(notices.len(), 1);
    assert_eq!(f::node_text(&tree, notices[0]).as_ref(), b"Held while opening: its wait stalled.");
    assert!(!contains(&tree, "Waiting for room in the forge outbox."));
}
#[test]
fn ci_gates_and_bounds_draw_the_supplied_words_in_order() {
    for (ci, state) in
        [(w::Ci::Unknown, "Not yet"), (w::Ci::Pending, "Running"), (w::Ci::Passed, "Passed"), (w::Ci::Failed, "Failed")]
    {
        let mut parts = parts(w::Step::Gating);
        parts.ci = ci;
        let tree = draw(parts);
        let rows = styled(&tree, look::GATE);
        assert_eq!(f::node_text(&tree, rows[0]).as_ref(), joined(&[b"CI at its head", state.as_bytes()]).as_ref());
        assert_eq!(f::node_text(&tree, rows[1]).as_ref(), b"No other gate.");
    }
    // A landed change's unknown CI is a restart's forgetting, not CI to come.
    for (ci, state) in [(w::Ci::Unknown, "Not read since the restart"), (w::Ci::Passed, "Passed")] {
        let mut parts = parts(w::Step::Landed(w::Landed { merge: [0xab; 32] }));
        parts.ci = ci;
        let tree = draw(parts);
        let rows = styled(&tree, look::GATE);
        assert_eq!(f::node_text(&tree, rows[0]).as_ref(), joined(&[b"CI at its head", state.as_bytes()]).as_ref());
    }
    let mut parts = parts(w::Step::Gating);
    parts.gates = List::with_capacity(24);
    let mut expected = List::with_capacity(24);
    for (kind, name) in
        [(w::GateKind::Review, "review"), (w::GateKind::Approval, "approval"), (w::GateKind::Check, "check")]
    {
        for (blocks, rule) in [(true, "blocking"), (false, "advisory")] {
            for (verdict, word) in [
                (w::Verdict::None, "Not yet"),
                (w::Verdict::Pending, "Waiting"),
                (w::Verdict::Approved, "Approved"),
                (w::Verdict::Changes, "Changes asked"),
            ] {
                let number = u64::from(parts.gates.len()) + 1;
                parts.gates.push(w::Gate { number, kind: kind.clone(), blocks, verdict }).unwrap();
                expected
                    .push(joined(&[
                        b"Gate ",
                        skein_lib::Decimal::of(number).as_bytes(),
                        " · ".as_bytes(),
                        name.as_bytes(),
                        " · ".as_bytes(),
                        rule.as_bytes(),
                        word.as_bytes(),
                    ]))
                    .unwrap();
            }
        }
    }
    let tree = draw(parts);
    let rows = styled(&tree, look::GATE);
    assert_eq!(rows.len(), 25);
    for (index, expected) in rows[1..].iter().zip(expected.as_slice()) {
        assert_eq!(f::node_text(&tree, *index).as_ref(), expected.as_ref());
    }
    assert!(!contains(&tree, "No other gate."));
    assert!(contains(&tree, "Repairs 1 of 2 · resolutions 3 of 4 · updates 5 of 6"));
}

#[test]
fn the_card_keeps_the_parts_in_design_order() {
    let mut parts = parts(w::Step::Producing);
    parts.runs = Some(29);
    parts.hold = Some(w::Hold::Moved);
    let tree = draw(parts);
    let text = f::text(&tree);
    let mut previous = 0;
    for part in [
        "Change · Task 9",
        "PR #23",
        "View on forge ↗",
        "ProducingOpeningCheckingGatingQueuedLanded",
        "Producing its branch.",
        "Task 29",
        "Held while",
        "Its tasks",
        "Gates at its head",
        "CI at its head",
        "No other gate.",
        "Repairs 1 of 2",
    ] {
        let at = position(&text, part.as_bytes()).expect(part);
        assert!(at >= previous, "{part}");
        previous = at;
    }
}

#[test]
fn a_full_length_safe_forge_address_fits_with_its_label() {
    let mut parts = p::panel(TASK, p::queued());
    let mut address = skein_lib::bytes::zeroed(usize::try_from(wire::ADDRESS_BYTES).unwrap());
    address.fill(b'a');
    for (byte, prefix) in address.iter_mut().zip(b"https://forge.example/") {
        *byte = *prefix;
    }
    parts.pull = Some(w::Pull { number: u64::MAX, address: address.clone() });
    let tree = draw(parts);
    let mut links = List::with_capacity(1);
    for node in tree.nodes() {
        if node.external.is_some() {
            links.push(node).unwrap();
        }
    }
    assert_eq!(links.len(), 1);
    assert_eq!(links.as_slice()[0].external.as_deref().unwrap(), address.as_ref());
    assert!(contains(&tree, "View on forge ↗"));
}

fn playground_toolbar(on_playground: bool, address: &[u8]) -> Tree {
    let root = f::playground_root(temper_client_domain::Address::Forges, f::PROJECT, true);
    let playground = root.forge().playground().expect("running playground").forge;
    let mut parts = parts(w::Step::Opening);
    parts.forge = if on_playground { playground } else { playground.checked_add(1).unwrap() };
    parts.pull = Some(w::Pull { number: 23, address: address.into() });
    let state = forge::panel::State::Shown(Box::new(panel(parts)));
    let change = forge::change::shown(&state).unwrap();
    let words = f::words();
    let limits = crate::Limits::of(&f::limits(), &words).unwrap();
    let mut builder = skein_ui::Builder::new(&limits.tree);
    crate::pages::change::toolbar(
        &mut builder,
        change,
        &words,
        words.capacity().unwrap(),
        crate::common::serves_pages(&root, change.forge()),
    );
    builder.finish()
}

#[test]
fn a_playground_changes_address_is_text_not_a_link() {
    let address = b"https://forge.example/acme/shop/pull/23";
    let tree = playground_toolbar(true, address);
    assert_eq!(styled(&tree, look::TASK_ACTS).len(), 1);
    let mut paragraph = false;
    for node in tree.nodes() {
        paragraph |= node.role == Role::Paragraph;
        assert_ne!(node.role, Role::Link);
        assert!(node.external.is_none());
    }
    assert!(paragraph);
    assert!(contains(&tree, "View on forge ↗ https://forge.example/acme/shop/pull/23"));
}

#[test]
fn another_forges_change_keeps_its_link() {
    let address = b"https://forge.example/acme/shop/pull/23";
    let tree = playground_toolbar(false, address);
    let mut link = false;
    for node in tree.nodes() {
        link |= node.role == Role::Link && node.external.as_deref() == Some(address);
    }
    assert!(link);
}

#[test]
fn a_playground_address_at_its_receiving_bound_is_still_readable() {
    let fixture = p::panel(TASK, w::Step::Opening);
    let address = &fixture.pull.as_ref().unwrap().address;
    let tree = playground_toolbar(true, address);
    assert!(position(&f::text(&tree), address).is_some());
    for node in tree.nodes() {
        assert!(node.external.is_none());
    }
}

#[test]
fn an_authority_hold_draws_its_count_release_and_way_out() {
    let reason = b"its 6 tasks are made; released without more tasks; cancel: task cancel 2 REASON; or ask afresh; bare release holds again";
    let mut value = parts(w::Step::Gating);
    value.hold = Some(w::Hold::Authority(w::AuthorityHold { reason: reason.as_slice().into() }));
    let tree = draw(value);
    let notice = styled(&tree, look::CHANGE_HOLD);
    assert_eq!(notice.len(), 1);
    assert_eq!(f::node_text(&tree, notice[0]).as_ref(), joined(&[b"Held while gating: ", reason, b"."]).as_ref());
}

#[test]
fn after_landing_page_draws_each_tier_line_and_the_merge() {
    let mut tiers = List::with_capacity(2);
    tiers.push(Box::from(b"fast run 2".as_slice())).unwrap();
    tiers.push(Box::from(b"slow run 3 running".as_slice())).unwrap();
    for (step, label) in [
        (w::Step::Verifying(w::Verifying { merge: [0xab; 32], tiers: tiers.clone() }), "Verifying"),
        (w::Step::Red(w::Red { merge: [0xab; 32], tiers: tiers.clone() }), "Red"),
        (w::Step::Cleared(w::Cleared { merge: [0xab; 32], tiers: tiers.clone(), uncleared: false }), "Cleared"),
        (
            w::Step::Cleared(w::Cleared { merge: [0xab; 32], tiers: tiers.clone(), uncleared: true }),
            "Landed, uncleared",
        ),
    ] {
        let tree = draw(parts(step));
        let text = f::node_text(&tree, 0);
        for fragment in [label.as_bytes(), b"abababa", b"fast run 2", b"slow run 3 running"] {
            assert!(skein_lib::bytes::find(&text, fragment).is_some(), "missing {fragment:?}");
        }
        assert_eq!(styled(&tree, look::STEP_DONE).len(), 6);
    }
}

#[test]
fn no_ci_rule_draws_not_required_for_a_retained_pending_verdict() {
    let mut parts = parts(w::Step::Landed(w::Landed { merge: [0xab; 32] }));
    parts.ci = w::Ci::Pending;
    parts.ci_required = false;
    let tree = draw(parts);
    let rows = styled(&tree, look::GATE);
    assert_eq!(f::node_text(&tree, rows[0]).as_ref(), joined(&[b"CI at its head", b"Not required"]).as_ref());
}

#[test]
fn taking_names_the_source_and_its_kept_head_in_the_panel() {
    let mut kept_head = [0xab; 32];
    kept_head.get_mut(20..).unwrap().fill(0);
    for (kept, expected) in [
        (None, "taking docs/x"),
        (Some(kept_head), "taking docs/x abababababababababababababababababababab"),
        (Some([0xab; 32]), "taking docs/x abababababababababababababababababababababababababababababababab"),
    ] {
        let mut parts = parts(w::Step::Taking);
        parts.source = Some(w::PanelSource { branch: b"docs/x".as_slice().into(), at: None, kept });
        let tree = draw(parts);
        assert!(contains(&tree, expected));
        assert_eq!(styled(&tree, look::STEP_CURRENT).len(), 1);
        assert_eq!(styled(&tree, look::STEP_DONE).len(), 0);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks rendered nodes and the absence of a close request")]
fn change_panel_refusal_replaces_loading_and_held_forge_facts_then_heals() {
    let (mut root, watch, _) = opened();
    let words = f::browser_words();
    let shown = parts(w::Step::Checking);
    let notice = b"This couldn't be shown: it's too large to read.";
    assert!(contains(&draw_root(&root, &words), "Loading the change from the forge."));
    for (bound, details) in [
        (16, "Change · Task 9: Owned.record passes its bound of 16."),
        (32, "Change · Task 9: Owned.record passes its bound of 32."),
    ] {
        let out = event(&mut root, f::oversized_family(watch, bound));
        for request in &out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: closed } },
            } = request
            {
                assert_ne!(*closed, watch);
            }
        }
        let tree = draw_root(&root, &words);
        assert!(f::find(&tree, Role::Status, notice).is_some());
        assert!(contains(&tree, details));
        assert!(!contains(&tree, "Loading the change from the forge."));
        assert!(!contains(&tree, "The forge knows no change for this task."));
        assert!(!contains(&tree, "PR #23"));
        assert!(tree.nodes().iter().any(|node| node.role == Role::Heading { level: 1 }));
        deliver(&mut root, watch, &shown);
        let tree = draw_root(&root, &words);
        assert!(contains(&tree, "PR #23"));
        assert!(f::find(&tree, Role::Status, notice).is_none());
    }
}

#[test]
fn a_tour_check_reach_leaves_both_ordinary_gate_rows_in_place() {
    let (mut root, watch, forges) = opened();
    let mut panel = parts(repair(w::Reason::Ci));
    panel.head = Some([9; 32]);
    panel.gates = List::from_boxed(Box::new([w::Gate {
        number: 7,
        kind: w::GateKind::Review,
        blocks: true,
        verdict: w::Verdict::Changes,
    }]));
    let browser = f::browser_words();
    let focus = |task| w::TourFocus::FailedCheck(w::TourFailedCheck { task });
    f::playground::focus(&mut root, &f::limits(), forges, focus(TASK));
    for (ci, expected) in [(w::Ci::Failed, true), (w::Ci::Passed, false)] {
        panel.ci = ci;
        deliver(&mut root, watch, &panel);
        let tree = draw_root(&root, &browser);
        let rows = styled(&tree, look::GATE);
        assert_eq!(rows.len(), 2);
        assert_eq!(tree.nodes()[rows[0]].styles.as_slice(), [look::GATE]);
        if expected {
            assert_eq!(f::node_text(&tree, rows[0]).as_ref(), b"CI at its headFailed");
        }
    }
    panel.ci = w::Ci::Failed;
    deliver(&mut root, watch, &panel);
    let other = w::TourReached { step: 2, revision: 1, focus: Some(focus(TASK + 1)), since: None };
    f::playground::refresh(&mut root, &f::limits(), forges, 2, &f::playground::answer(Some(other), false));
    assert_eq!(styled(&draw_root(&root, &browser), look::GATE).len(), 2);
}
