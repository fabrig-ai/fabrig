use super::fixtures;

use jig_client::contract as c;

use skein_lib::{List, Queue, Wall};

use skein_ui::Role;

use temper_client_domain::{Address, GoalsFilter, pages::goals::State};

// The mock's row has six landed tasks out of nine (client/pages/README.md).

pub(super) use super::fixtures::goals::{TEXT_BYTES, line, template};

const EMPTY: u32 = 0;

const ONE: u32 = 1;

// The state table has five live rows (two needs) and three ended rows.
const PAGE_ROWS: u32 = 8;

const RUNNING_TASK: u64 = 105;

const CURSOR_BYTES: u32 = 32;

struct Page {
    root: temper_client_domain::Domain,
    out: Queue<temper_client_domain::Request>,
    watch: Option<skein_lib::Token>,
    needs: Option<skein_lib::Token>,
    limits: temper_client_domain::Limits,
}

impl Page {
    fn new() -> Self {
        let mut limits = fixtures::domain_limits();
        limits.client.domain.rows = PAGE_ROWS;
        // Work keeps its lists and the project's needs watch alongside the frame.
        limits.client.domain.handles = 64;
        limits.client.domain.reads = 32;
        limits.client.exchanges = 32;
        let (mut root, me, _) = fixtures::root_at(
            Address::Inbox {
                filter: temper_client_domain::address::Filter {
                    project: Some(fixtures::PROJECT),
                    ..temper_client_domain::address::Filter::ALL
                },
            },
            &limits,
        );
        let mut frame = root.pages().me(root.client()).unwrap().clone();
        frame.projects.get_mut(EMPTY).unwrap().templates =
            List::from_boxed(Box::new([template(jig_client::shapes::GOAL, b"goal", true)]));
        fixtures::deliver_me(&mut root, me, frame);
        let mut page = Self { root, out: Queue::uncapped(), watch: None, needs: None, limits };
        page.event(temper_client_domain::Event::Went {
            place: temper_client_domain::Place::Address(Address::Goals {
                project: fixtures::PROJECT,
                filter: GoalsFilter::All,
            }),
        });
        for request in &page.out {
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, .. }),
                                ..
                            },
                    },
            } = request
                && query.tracked == Some(true)
            {
                assert_eq!(page.watch.replace(*watch), None);
            }
            // temper/docs/design/client/pages/needs-you-state.md, 1, The project's needs.
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch,
                                subject:
                                    jig_client::Watchable::Jig(c::Subject::Inbox {
                                        project: Some(fixtures::PROJECT), ..
                                    }),
                                ..
                            },
                    },
            } = request
            {
                assert_eq!(page.needs.replace(*watch), None);
            }
        }
        page
    }
    fn event(&mut self, event: temper_client_domain::Event) {
        temper_client_domain::step(
            &mut self.root,
            &skein_lib::Env { now: skein_lib::Time::ZERO, wall: fixtures::NOW, limits: self.limits },
            event,
            &mut self.out,
        );
    }
    fn up(&mut self, up: jig_client::Up) {
        self.event(temper_client_domain::Event::Client { event: jig_client::Event::Up { up } });
    }
    fn ended_read(&mut self) -> Option<skein_lib::Token> {
        let mut found = None;
        let mut held = Queue::uncapped();
        while let Some(request) = self.out.pop() {
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) },
                    },
            } = &request
                && query.tracked == Some(true)
            {
                assert_eq!(found.replace(*read), None);
            } else {
                held.push(request);
            }
        }
        self.out = held;
        found
    }
    fn answer(&mut self, read: skein_lib::Token, value: c::ReadValue) {
        self.up(jig_client::Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::Value(value)) });
    }
    fn live(&mut self, lines: &[c::TaskLine], more: bool) {
        self.live_at(lines, more, 0);
    }
    fn live_at(&mut self, lines: &[c::TaskLine], more: bool, ended_mark: u64) {
        self.up(jig_client::Up::Watched {
            watch: self.watch.expect("goals watch"),
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                ended_mark,
                rows: List::from_boxed(lines.into()),
                more,
            }))),
        });
    }
    fn ended(&mut self, lines: &[c::TaskLine], more: bool) {
        let read = self.ended_read().expect("ended goals read");
        self.answer(
            read,
            c::ReadValue::Tasks(Box::new(c::TaskPage {
                ended_mark: 0,
                live: List::uncapped(),
                live_after: None,
                ended: c::EndedGroup::Rows {
                    rows: List::from_boxed(lines.into()),
                    cut: false,
                    after: if more {
                        Some(c::Cursor::new(b"next".as_slice().into(), CURSOR_BYTES).unwrap())
                    } else {
                        None
                    },
                },
            })),
        );
    }
}

fn page_line(task: u64, state: State) -> c::TaskLine {
    let mut line = line();
    line.chip.task = task;
    match state {
        State::Waits(_) | State::WaitsForRoom => unreachable!("this fixture supplies no waiting row"),
        State::Planning => line.delegates_total = EMPTY,
        State::Needs { funds: false } | State::Running => {}
        State::Needs { funds: true } => {
            line.chip.details.phase = c::ChipPhase::Held {
                reason: c::HoldCategory::Exceeded(c::Exceeded { bound: c::Bound::Answer, value: ONE.into() }),
                revision: ONE.into(),
            }
        }
        State::Paused => {
            line.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: ONE.into() };
            line.chip.details.details.hold = Some(c::ChipHold {
                placed: Some(c::PlacedHold {
                    number: ONE.into(),
                    owner: c::HoldOwner::Party { person: ONE.into() },
                    mode: c::HoldMode::Stop,
                    scope: c::HoldScope::Subtree { task },
                    reason: Box::default(),
                    placed_at: Wall::EPOCH,
                    revision: c::Revision { value: ONE.into() },
                    lifted: false,
                    may_lift: true,
                }),
                words: None,
                circle: None,
                account: None,
                source: None,
                reason: c::HoldCategory::Stopped,
                revision: ONE.into(),
                before: c::PriorPhase::Active(c::RunStage::Idle),
                escalation: None,
                tries: c::FailureTries {
                    transient: EMPTY,
                    permanent: EMPTY,
                    run: EMPTY,
                    agent: EMPTY,
                    lost: EMPTY,
                    invalid: EMPTY,
                    infrastructure: 0,
                },
                hold_wait_since: None,
            });
        }
        State::Landed | State::Closed | State::Failed => {
            line.chip.phase = c::Phase::Ended;
            line.chip.details.phase = c::ChipPhase::Ended;
            let text = || c::DocumentText::complete(c::Text::new(b"Done".as_slice().into(), TEXT_BYTES).unwrap());
            line.chip.details.details.ending = Some(match state {
                State::Landed => c::ChipEnding::Done(c::ResultValue::Report(text())),
                State::Closed => {
                    c::ChipEnding::Cancelled { reason: text(), result: None, by: line.requester, at: Wall::EPOCH }
                }
                State::Failed => c::ChipEnding::Failed(text()),
                State::Needs { .. }
                | State::Paused
                | State::Waits(_)
                | State::WaitsForRoom
                | State::Planning
                | State::Running => unreachable!(),
            });
        }
    }
    line
}

#[test]
fn an_unanswered_goals_page_claims_no_empty() {
    let mut page = Page::new();
    page.live(&[], false);
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        let main = fixtures::main_text(view.tree());
        for name in [b"No goals yet.".as_slice(), b"None."] {
            assert!(skein_lib::bytes::find(&main, name).is_none());
        }
        for node in view.tree().nodes() {
            if node.role == (Role::Heading { level: 1 }) {
                assert!(node.name.is_none());
                assert!(node.text.is_empty());
            }
        }
    }
}

#[test]
fn a_lost_ended_read_keeps_the_ended_rows() {
    let mut page = Page::new();
    page.up(jig_client::Up::WatchEnded {
        watch: page.needs.expect("project needs watch"),
        end: c::WatchEnd::NotAllowed,
    });
    let ended = page_line(RUNNING_TASK, State::Closed);
    page.live(&[], false);
    page.ended(core::slice::from_ref(&ended), false);
    // temper/docs/design/client/forge/parts.md, 6: equal ended marks don't reread; a growing mark does.
    page.live(&[], false);
    assert_eq!(page.ended_read(), None);
    page.live_at(&[], false, 1);
    let read = page.ended_read().expect("refresh of ended goals");
    page.up(jig_client::Up::ReadDone {
        read,
        result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)),
    });
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        assert!(skein_lib::bytes::find(&fixtures::main_text(view.tree()), ended.chip.title.bytes()).is_some());
    }
}

#[test]
fn busy_goal_rows_keep_their_headline_and_waiting_state_in_both_shells() {
    let mut page = Page::new();
    let row = temper_fixtures::client_documents::entry(
        c::ObjectKey::PersonTask(RUNNING_TASK),
        fixtures::PROJECT,
        1,
        fixtures::NOW,
        None,
    );
    let selection = c::InboxSelection { cursor: row.cursor, goals: List::from_boxed(Box::new([RUNNING_TASK])) };
    let mut needs = temper_fixtures::client_documents::inbox(
        List::from_boxed(Box::new([row])),
        1,
        c::Count { value: 0, limited: false },
        0,
        false,
    );
    needs.selection = Some(List::from_boxed(Box::new([selection])));
    page.up(jig_client::Up::Watched {
        watch: page.needs.expect("project needs watch"),
        event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(needs))),
    });
    page.ended(&[], false);
    let mut row = page_line(RUNNING_TASK, State::Running);
    row.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
        Some((b"K3 lands the codec's shape", fixtures::NOW)),
        None,
    )]));
    page.live(core::slice::from_ref(&row), false);
    row.parts = List::from_boxed(Box::new([c::RowPart::Failed(c::PartFailure::Busy)]));
    page.live(core::slice::from_ref(&row), false);
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        let text = fixtures::main_text(view.tree());
        assert!(skein_lib::bytes::find(&text, b"K3 lands the codec's shape").is_some());
        assert!(skein_lib::bytes::find(&text, b"needs you").is_some());
        assert!(skein_lib::bytes::find(&text, b"tasks done.").is_none());
    }
    row.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(None, None)]));
    page.live(&[row], false);
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        let text = fixtures::main_text(view.tree());
        assert!(skein_lib::bytes::find(&text, b"K3 lands the codec's shape").is_none());
        assert!(skein_lib::bytes::find(&text, b"tasks done.").is_some());
    }
}
