//! Scripted launchpad read ahead (temper/docs/design/client/tui/pages/kept-chats.md, 2).
use super::*;
use crate::{address::Filter, forge, pages::launchpad::answered, tests::documents};
use temper_client_protocol_wire::{self as wire, v1 as w};

const NEXT_CHAT: u64 = 11;
const THIRD_CHAT: u64 = 12;
const FOURTH_CHAT: u64 = 4;
const FIFTH_CHAT: u64 = 15;
const SIXTH_CHAT: u64 = 2;
const SEVENTH_CHAT: u64 = 1;
// In Chats' order, with NEXT_CHAT and THIRD_CHAT tied on activity.
const NEWEST: &[u64] = &[CHAT, NEXT_CHAT, THIRD_CHAT, FOURTH_CHAT, FIFTH_CHAT];
// Delivered out of order, so the read follows Chats' projection, not the delivery.
const OPEN: &[u64] = &[SEVENTH_CHAT, THIRD_CHAT, CHAT, SIXTH_CHAT, FIFTH_CHAT, FOURTH_CHAT, NEXT_CHAT];
const TWO: &[u64] = &[CHAT, NEXT_CHAT];
const NEW_LINE: u64 = 4;
const WITH_TAIL: &[u64] = &[1, 2, 3, NEW_LINE];
const LATEST: &[u64] = &[3];
const OLDER: &[u64] = &[1, 2];
const ROLE_LABEL: u32 = 3;
const OLD_TOOL: &[u8] = b"read";
const NEW_TOOL: &[u8] = b"search";
// A page's thinking block is over half the read-ahead weight, including or excluding structural room.
const THINKING_TEXT: &[u8] = &[b'x'; 17 * 1024];

struct Launchpad {
    world: World,
    live: Token,
    settings: Token,
    closed: Token,
}

impl Launchpad {
    fn before_settings(kept: KeptChats, tasks: &[u64]) -> (Self, Queue<Request>) {
        let mut limits = Limits { kept, opening: Opening::Tail, ..f::limits() };
        limits.client.domain.rows = u32::try_from(OPEN.len()).unwrap();
        limits.client.domain.turn_text = u32::try_from(THINKING_TEXT.len()).unwrap();
        let (mut world, me) = World::starting(&limits, Address::Inbox { filter: Filter::ALL });
        let mut out = world.up(Up::FamilyServed { family: wire::FORGE, served: true });
        append(&mut out, world.deliver(me, c::Delivery::Me(Box::new(f::chats::me()))));
        append(&mut out, world.go(HOME));
        let live = live_watch(&out);
        let settings = watch(&out, &c::Subject::Settings).expect("launchpad watches ways");
        let (roles, inbox) = roles_and_inbox(&out);
        let approvals = watched(&out, &forge::approvals::watch(&limits.forge).unwrap());
        let findings = watched(&out, &forge::findings::watch(f::PROJECT, &limits.forge).unwrap());
        // These are the other start values. Leave the settings watch unanswered.
        let mut closed = None;
        for request in &out {
            let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read, what } } } = request
            else {
                continue;
            };
            match what {
                Readable::Jig(c::Read::Project { project: f::PROJECT }) => {
                    let mut project = super::super::team::project(Box::default(), false);
                    project.number = f::PROJECT;
                    world.value(*read, c::ReadValue::Project(Box::new(project)));
                }
                Readable::Jig(c::Read::Tasks { query, .. }) if query.phase == Some(c::PhaseClass::Ended) => {
                    closed = Some(*read);
                }
                Readable::Family { record, .. } => {
                    world.up(Up::ReadDone {
                        read: *read,
                        result: Readout::Family { family: record.family, record: None },
                    });
                }
                Readable::Jig(other) => panic!("unexpected launchpad read {other:?}"),
            }
        }
        world.live(roles, &[], false);
        world.deliver(
            inbox,
            c::Delivery::Inbox(Box::new(documents::inbox(
                List::with_capacity(0),
                0,
                c::Count { value: 0, limited: false },
                0,
                false,
            ))),
        );
        family(
            &mut world,
            approvals,
            wire::approvals(&w::Approvals {
                rows: List::with_capacity(0),
                more: 0,
                follows: List::with_capacity(0),
                stock: List::with_capacity(0),
                role_files: List::with_capacity(0),
            }),
        );
        family(
            &mut world,
            findings,
            wire::findings(&w::Findings {
                project: f::PROJECT,
                reds_owed: 0,
                rows: List::with_capacity(0),
                areas: List::with_capacity(0),
                triager: None,
                holder: w::Holder::Party(w::HolderParty { number: f::PARTY }),
                cut: false,
                areas_from: None,
                roles_from: None,
            }),
        );
        let mut pad = Self { world, live, settings, closed: closed.expect("launchpad requested a closed page") };
        let out = pad.rows(tasks, None);
        (pad, out)
    }

    fn started(tasks: &[u64]) -> (Self, Queue<Request>) {
        let (mut pad, _) = Self::before_settings(TERMINAL, tasks);
        pad.closed_page();
        let out = pad.settings();
        (pad, out)
    }

    fn filled() -> Self {
        let (mut pad, mut out) = Self::started(NEWEST);
        for &task in NEWEST {
            let read = activity(&out, end(task, None));
            out = pad.world.chat_page(read, task, FIRST, None);
        }
        pad
    }

    fn closed_page(&mut self) -> Queue<Request> {
        self.world.value(
            self.closed,
            c::ReadValue::Tasks(Box::new(c::TaskPage {
                live: List::with_capacity(0),
                live_after: None,
                ended: c::EndedGroup::Rows { rows: List::with_capacity(0), after: None, cut: false },
                ended_mark: 0,
            })),
        )
    }

    fn settings(&mut self) -> Queue<Request> {
        self.world.deliver(
            self.settings,
            c::Delivery::Settings(Box::new(c::SettingsDocument {
                newest: 0,
                settings: List::with_capacity(0),
                held: List::with_capacity(0),
                pending: List::with_capacity(0),
            })),
        )
    }

    fn rows(&mut self, tasks: &[u64], change: Option<(u64, Change)>) -> Queue<Request> {
        let mut rows = List::with_capacity(u32::try_from(tasks.len()).unwrap());
        for &task in tasks {
            let mut row = super::super::chats::chat_line();
            row.chip.task = task;
            row.last_activity = Wall::from_nanos(match task {
                CHAT => 7,
                NEXT_CHAT | THIRD_CHAT => 6,
                FOURTH_CHAT => 5,
                FIFTH_CHAT => 4,
                SIXTH_CHAT => 3,
                SEVENTH_CHAT => 2,
                _ => unreachable!("known open chats"),
            });
            let tool = if let Some((changed, Change::Tool)) = change
                && changed == task
            {
                NEW_TOOL
            } else {
                OLD_TOOL
            };
            row.chip.details.details.observation = Some(c::ChipObservation {
                channel: Token::new(0),
                work: c::ChipWork::Tool { call: b"call".as_slice().into(), tool: tool.into() },
                since: Wall::EPOCH,
                reported_at: Wall::EPOCH,
                started: None,
            });
            if let Some((changed, Change::Waiting)) = change
                && changed == task
            {
                row.waits_on = c::WaitsOn::Party {
                    whom: c::Whom::Person(f::PARTY),
                    entries: 1,
                    task,
                    kind: c::WaitedFor::Question,
                };
            }
            rows.push(row).unwrap();
        }
        self.world.live_rows(self.live, rows, false)
    }

    fn waits_on_you(&mut self, task: u64) -> Token {
        let out = self.rows(NEWEST, Some((task, Change::Waiting)));
        activity(&out, end(task, None))
    }
}

#[derive(Clone, Copy)]
enum Change {
    Tool,
    Waiting,
}

fn append(out: &mut Queue<Request>, mut more: Queue<Request>) {
    while let Some(request) = more.pop() {
        out.push(request);
    }
}

fn watched(out: &Queue<Request>, expected: &Watchable) -> Token {
    for request in out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } } } =
            request
            && subject == expected
        {
            return *watch;
        }
    }
    panic!("start watched {expected:?}")
}

fn roles_and_inbox(out: &Queue<Request>) -> (Token, Token) {
    let mut roles = None;
    let mut inbox = None;
    for &(watch, subject) in &openings(out) {
        if let c::Subject::Tasks { query, .. } = subject
            && query.project == Some(f::PROJECT)
            && query.label == Some(ROLE_LABEL)
        {
            roles = Some(watch);
        }
        if let c::Subject::Inbox { project: Some(f::PROJECT), .. } = subject {
            inbox = Some(watch);
        }
    }
    (roles.expect("launchpad watches roles"), inbox.expect("launchpad watches project needs"))
}

fn family(world: &mut World, watch: Token, bytes: Box<[u8]>) -> Queue<Request> {
    world.up(Up::FamilyDelivered {
        watch,
        record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        digest: [0; 32],
    })
}

fn failed(world: &mut World, read: Token, why: c::ReadNone) -> Queue<Request> {
    world.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(why)) })
}

fn activity_cursor(bytes: &[u8]) -> c::Cursor {
    c::Cursor::new(bytes.into(), u32::try_from(bytes.len()).unwrap()).unwrap()
}

fn thinking_row(task: u64, position: u64) -> c::DecodedActivityLine {
    let mut row = turn_line(task, position);
    row.decoded = Some(c::ArchivedTurn {
        task,
        name: c::TurnName { attempt: f::chat::ATTEMPT, number: u32::try_from(position).unwrap() },
        cumulative: position,
        read: None,
        at: Wall::EPOCH,
        turn: c::TurnRead::Decoded(c::Turn {
            context_reference: None,
            kind: c::TurnKind::Ordinary,
            messages: List::from_boxed(Box::new([c::Message {
                speaker: c::Speaker::Assistant,
                blocks: List::from_boxed(Box::new([c::Block::Thinking(
                    c::Text::new(THINKING_TEXT.into(), u32::try_from(THINKING_TEXT.len()).unwrap()).unwrap(),
                )])),
            }])),
            used: c::Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
            spent: 0,
            read_through: None,
            cut: false,
            llm: None,
        }),
    });
    row
}

#[test]
fn startup_answers_before_reading_the_five_newest_in_order() {
    let (mut pad, out) = Launchpad::before_settings(TERMINAL, OPEN);
    assert!(!answered(&pad.world.root, f::PROJECT));
    no_activity(&out);
    no_activity(&pad.closed_page());
    let mut out = pad.settings();
    assert!(answered(&pad.world.root, f::PROJECT));
    for &task in NEWEST {
        let read = activity(&out, end(task, None));
        out = pad.world.chat_page(read, task, FIRST, None);
    }
    no_activity(&out);
}

#[test]
fn read_ahead_waits_for_the_closed_page_to_answer() {
    let (mut pad, _) = Launchpad::before_settings(TERMINAL, TWO);
    no_activity(&pad.settings());
    assert!(answered(&pad.world.root, f::PROJECT));
    activity(&pad.closed_page(), end(CHAT, None));
}

#[test]
fn no_second_chat_starts_while_read_ahead_is_out() {
    let (mut pad, first) = Launchpad::started(TWO);
    let read = activity(&first, end(CHAT, None));
    let refreshed = pad.rows(TWO, Some((NEXT_CHAT, Change::Waiting)));
    no_activity(&refreshed);
    activity(&pad.world.chat_page(read, CHAT, FIRST, None), end(NEXT_CHAT, None));
}

#[test]
fn a_small_window_stops_after_four_pages() {
    let (mut pad, mut out) = Launchpad::started(TWO);
    let mut before = None;
    // Four small pages, all with an earlier cursor, from newest to oldest.
    for (position, cursor) in [(7, b"d"), (6, b"c"), (5, b"b"), (4, b"a")] {
        let read = activity(&out, end(CHAT, before));
        before = Some(activity_cursor(cursor));
        out = pad.world.chat_page(read, CHAT, &[position], before.clone());
    }
    activity(&out, end(NEXT_CHAT, None));
}

#[test]
fn thinking_weight_stops_the_read_after_two_pages() {
    let (mut pad, first) = Launchpad::started(TWO);
    let first = activity(&first, end(CHAT, None));
    let before = activity_cursor(b"older");
    let newest = List::from_boxed(Box::new([thinking_row(CHAT, 3)]));
    let second = pad.world.activity_page(first, newest, Some(before.clone()));
    let second = activity(&second, end(CHAT, Some(before)));
    let older = List::from_boxed(Box::new([thinking_row(CHAT, 2)]));
    let out = pad.world.activity_page(second, older, Some(activity_cursor(b"earlier")));
    activity(&out, end(NEXT_CHAT, None));
}

#[test]
fn opening_a_read_ahead_chat_already_has_its_lines() {
    let (mut pad, first) = Launchpad::started(&[CHAT]);
    let read = activity(&first, end(CHAT, None));
    pad.world.chat_page(read, CHAT, FIRST, None);
    let out = pad.world.go(CHAT_ADDRESS);
    pad.world.expect_kept(&out, FIRST);
}

#[test]
fn a_waiting_chat_catches_up_without_replacing_its_window() {
    let mut pad = Launchpad::filled();
    let read = pad.waits_on_you(CHAT);
    let out = pad.world.chat_page(read, CHAT, &[3, NEW_LINE], None);
    no_activity(&out);
    let out = pad.world.go(CHAT_ADDRESS);
    pad.world.expect_kept(&out, WITH_TAIL);
}

#[test]
fn changing_tools_does_not_refresh_a_working_chat() {
    let mut pad = Launchpad::filled();
    no_activity(&pad.rows(NEWEST, Some((CHAT, Change::Tool))));
}

#[test]
fn opening_during_read_ahead_takes_only_committed_lines() {
    let (mut pad, first) = Launchpad::started(TWO);
    let read = activity(&first, end(CHAT, None));
    let before = activity_cursor(b"older");
    let out = pad.world.chat_page(read, CHAT, LATEST, Some(before.clone()));
    let late = activity(&out, end(CHAT, Some(before)));
    let out = pad.world.go(CHAT_ADDRESS);
    pad.world.expect_kept(&out, LATEST);
    no_activity(&pad.world.chat_page(late, CHAT, OLDER, None));
    assert_eq!(pad.world.positions().as_slice(), LATEST);
    activity(&pad.world.go(HOME), end(NEXT_CHAT, None));
}

#[test]
fn a_transient_failure_waits_for_the_next_showing() {
    let mut pad = Launchpad::filled();
    pad.world.root.release_for_tests(TOLD);
    let read = pad.waits_on_you(CHAT);
    no_activity(&failed(&mut pad.world, read, c::ReadNone::Busy));
    no_activity(&pad.rows(NEWEST, Some((CHAT, Change::Waiting))));
    pad.world.go(Address::Told);
    activity(&pad.world.go(HOME), end(CHAT, None));
    let out = pad.world.go(CHAT_ADDRESS);
    pad.world.expect_kept(&out, FIRST);
}

#[test]
fn a_lasting_read_ahead_failure_drops_the_window() {
    for why in [c::ReadNone::Unknown, c::ReadNone::Gone, c::ReadNone::Refused] {
        let mut pad = Launchpad::filled();
        let read = pad.waits_on_you(CHAT);
        no_activity(&failed(&mut pad.world, read, why));
        let out = pad.world.go(CHAT_ADDRESS);
        pad.world.expect_cold(&out);
    }
}

#[test]
fn cold_chats_are_read_before_any_window_is_refreshed() {
    let mut pad = Launchpad::filled();
    let rows = &[CHAT, NEXT_CHAT, THIRD_CHAT, FIFTH_CHAT, SIXTH_CHAT];
    let out = pad.rows(rows, Some((CHAT, Change::Waiting)));
    let read = activity(&out, end(SIXTH_CHAT, None));
    activity(&pad.world.chat_page(read, SIXTH_CHAT, FIRST, None), end(CHAT, None));
}

#[test]
fn reading_a_different_chat_resumes_when_home_returns() {
    let (mut pad, first) = Launchpad::started(TWO);
    let ahead = activity(&first, end(CHAT, None));
    let out = pad.world.go(Address::Chat { task: NEXT_CHAT });
    let foreground = activity(&out, end(NEXT_CHAT, None));
    let before = activity_cursor(b"older");
    no_activity(&pad.world.chat_page(ahead, CHAT, LATEST, Some(before.clone())));
    no_activity(&pad.world.chat_page(foreground, NEXT_CHAT, FIRST, None));
    activity(&pad.world.go(HOME), end(CHAT, Some(before)));
}

#[test]
fn a_chat_closed_here_is_skipped_before_live_updates() {
    let (mut pad, _) = Launchpad::before_settings(TERMINAL, TWO);
    pad.closed_page();
    pad.world.fill(CHAT_ADDRESS);
    pad.world.close_chat();
    pad.world.go(HOME);
    activity(&pad.settings(), end(NEXT_CHAT, None));
}

#[test]
fn zero_figures_never_read_ahead_on_the_launchpad() {
    let (mut pad, _) = Launchpad::before_settings(KeptChats::NONE, OPEN);
    pad.world.root.release_for_tests(TOLD);
    pad.closed_page();
    no_activity(&pad.settings());
    assert!(answered(&pad.world.root, f::PROJECT));
    no_activity(&pad.rows(OPEN, Some((CHAT, Change::Waiting))));
    pad.world.go(Address::Told);
    no_activity(&pad.world.go(HOME));
}
