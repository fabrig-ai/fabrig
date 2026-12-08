use super::fixtures as f;
use crate::{
    forge::{self, playground},
    pages::Act,
};
use jig_client::{Handle, Link, Readable, Readout, Told, contract as c};
use skein_lib::{Duration, List, Queue, Time};
use temper_client_protocol_wire::{self as wire, v1 as w};
const PROVIDER: u32 = 17;
const CUE: &[u8] = b"Change the title";
const CSV: &[u8] = b"Add CSV export to widget";
const DRAFT: &[u8] = b"My draft";
mod tours;
pub(super) fn answer(cue: &[u8]) -> Box<[u8]> {
    let mut cues = List::with_capacity(1);
    cues.push(cue.into()).unwrap();
    wire::playground_answer(&w::PlaygroundAnswer {
        tours: List::with_capacity(0),
        state: w::PlaygroundState::Running,
        project: Some(f::PROJECT),
        forge: wire::FORGE,
        provider: PROVIDER,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        cues,
    })
}
fn page() -> Readout {
    Readout::Family { family: wire::FORGE, record: Some(answer(CUE)) }
}
pub(super) fn page_with_state(state: w::PlaygroundState) -> Readout {
    let mut parts = wire::decode_playground_answer(&answer(CUE), &w::CEILINGS).unwrap();
    parts.state = state;
    Readout::Family { family: wire::FORGE, record: Some(wire::playground_answer(&parts)) }
}
fn read(side: &mut forge::Side) -> Handle {
    let mut out = Queue::with_capacity(1);
    assert!(!playground::told(side, &Told::Link { link: Link::Live }, Time::ZERO, f::limits().forge, &mut out));
    let Some(forge::Request::Client { asked: jig_client::Event::Read { handle, read } }) = out.pop() else {
        panic!("playground read");
    };
    let Readable::Family { scope, window, record } = read else { panic!("family read") };
    assert_eq!(scope, c::Scope::Deployment);
    assert_eq!(window, c::Window { rows: 0, after: None });
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(&wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read, &w::Read::Playground);
    assert_ne!(handle.number, 0, "zero belongs to me");
    assert!(out.is_empty());
    handle
}
#[test]
fn the_playground_is_read_once_per_live_link_and_replaced_pages_are_dropped() {
    for (row, gap, reads) in [
        ("live again", Link::Live, false),
        ("offline then live", Link::Offline, true),
        ("signed out then live", Link::SignedOut, true),
    ] {
        let mut side = forge::Side::new(&f::limits().forge, f::SEED);
        let first = read(&mut side);
        let mut out = Queue::with_capacity(1);
        assert!(
            !playground::told(&mut side, &Told::Link { link: gap }, Time::ZERO, f::limits().forge, &mut out),
            "{row}"
        );
        assert!(out.is_empty(), "{row}");
        if reads {
            let next = read(&mut side);
            assert_ne!(first, next, "{row}");
            assert!(playground::told(
                &mut side,
                &Told::Page { handle: first, page: page() },
                Time::ZERO,
                f::limits().forge,
                &mut out
            ));
            assert!(side.playground().is_none(), "{row}: replaced page dropped");
            playground::told(
                &mut side,
                &Told::Page { handle: next, page: page() },
                Time::ZERO,
                f::limits().forge,
                &mut out,
            );
            assert!(side.playground().is_some(), "{row}");
        } else {
            assert!(!playground::told(
                &mut side,
                &Told::Link { link: Link::Live },
                Time::ZERO,
                f::limits().forge,
                &mut out
            ));
            assert!(out.is_empty(), "{row}");
        }
    }
}
#[test]
fn a_failed_playground_refresh_keeps_the_last_answer() {
    let mut another_version = answer(CUE);
    *another_version.get_mut(1).unwrap() = u8::try_from(wire::CLIENT_VERSION + 1).unwrap();
    for (row, page, present) in [
        ("playground", page(), true),
        ("none", Readout::Family { family: wire::FORGE, record: None }, false),
        ("not served", Readout::NotServed { family: Some(wire::FORGE) }, true),
        ("limit", Readout::Limit, true),
        ("undecodable", Readout::Family { family: wire::FORGE, record: Some(Box::new([255])) }, true),
        ("another version", Readout::Family { family: wire::FORGE, record: Some(another_version) }, true),
        ("empty cue", Readout::Family { family: wire::FORGE, record: Some(answer(b"")) }, true),
        ("wrong family", Readout::Family { family: 99, record: Some(answer(CUE)) }, true),
        ("jig page", Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)), true),
    ] {
        let mut side = forge::Side::new(&f::limits().forge, f::SEED);
        let first = read(&mut side);
        assert!(!side.playground_answered(), "{row}: no answer yet");
        playground::told(
            &mut side,
            &Told::Page { handle: first, page: self::page() },
            Time::ZERO,
            f::limits().forge,
            &mut Queue::with_capacity(1),
        );
        let shown = forge::shown(&side);
        playground::told(
            &mut side,
            &Told::Link { link: Link::Offline },
            Time::ZERO,
            f::limits().forge,
            &mut Queue::with_capacity(1),
        );
        assert!(side.playground().is_some(), "{row}: keep the last answer across the gap");
        assert!(side.playground_answered(), "{row}: keep that the read answered across the gap");
        let handle = read(&mut side);
        assert!(
            playground::told(
                &mut side,
                &Told::Page { handle, page },
                Time::ZERO,
                f::limits().forge,
                &mut Queue::with_capacity(1)
            ),
            "{row}"
        );
        assert_eq!(side.playground().is_some(), present, "{row}");
        assert_eq!(forge::shown(&side) != shown, !present, "{row}: redraw only on change");
    }
}
pub(super) fn accounts(provider: Option<u32>, usable: bool, cut: bool) -> c::Accounts {
    let mut sources = List::with_capacity(1);
    sources
        .push(c::AccountSource {
            name: None,
            number: 1,
            place: 1,
            kind: c::AccountKind::Key,
            state: c::AccountState::Granted,
            usable,
            expiring: false,
            attention: false,
            spent_until: None,
        })
        .unwrap();
    let mut accounts = List::with_capacity(1);
    accounts
        .push(c::AccountLine {
            list: None,
            facts: List::with_capacity(0),
            number: 1,
            place: 1,
            uses: None,
            plan: false,
            provider,
            provider_name: None,
            manage_usage: None,
            display: c::DocumentText::complete(f::acts::text(b"Model")),
            holder: c::AccountHolder::Party(f::PARTY),
            sources,
            cut,
        })
        .unwrap();
    c::Accounts {
        program_hosts: List::with_capacity(0),
        readiness: List::with_capacity(0),
        readiness_cut: false,
        accounts,
        signing: List::with_capacity(0),
        lendable: false,
        lending: None,
        lent_end: None,
        last_end: None,
        usable,
        settled: true,
        cut: false,
    }
}
fn event(root: &mut crate::Domain, event: crate::Event) -> Queue<crate::Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
fn act(root: &mut crate::Domain, act: Act) -> Queue<crate::Request> {
    event(root, crate::Event::Act { action: crate::Action::Pages(act) })
}
fn with_model(address: crate::Address) -> (crate::Domain, skein_lib::Token, skein_lib::Token, Queue<crate::Request>) {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me = f::start_at(&mut root, List::with_capacity(0), address);
    let mut party = f::chats::me();
    party.projects.get_mut(0).unwrap().models = List::from_boxed(Box::new([c::MeModel {
        new_until: None,
        number: 1,
        source: c::ModelSource::Stock,
        estimated: false,
        effort: Some(f::acts::text(b"low")),
        picker: true,
        accounts: List::with_capacity(0),
        shown: None,
        prices: c::ModelPrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1000 },
        description: None,
        name: f::acts::text(b"demo"),
        provider: Some(PROVIDER),
        window: 1024,
        output: 128,
        efforts: List::from_boxed(Box::new([f::acts::text(b"low"), f::acts::text(b"high")])),
        speeds: List::with_capacity(0),
        speed: None,
    }]));
    let out = event(
        &mut root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: me,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(party))),
                },
            },
        },
    );
    let account = f::accounts_watch(&out);
    event(
        &mut root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: account,
                    event: c::WatchEvent::Delivered(c::Delivery::Accounts(Box::new(accounts(
                        Some(PROVIDER),
                        true,
                        false,
                    )))),
                },
            },
        },
    );
    (root, me, account, out)
}
fn opened(cue: &[u8]) -> (crate::Domain, skein_lib::Token) {
    let (mut root, _, account, _) = with_model(crate::Address::NewChat);
    deliver_playground_read(&mut root, Readout::Family { family: wire::FORGE, record: Some(answer(cue)) });
    act(&mut root, Act::ChatWords { words: DRAFT.into() });
    (root, account)
}
#[test]
fn a_suggestion_starts_one_copy_with_its_cue_and_preserves_the_draft() {
    let mut at_bound = skein_lib::bytes::zeroed(usize::try_from(wire::CUE_BYTES).unwrap());
    at_bound.fill(b'a');
    let above_receiving_fixture = [b'a'; 33];
    for (row, words, pending, project, model, cue, picked, count) in [
        ("playground project", CSV, false, f::PROJECT, true, 0, false, 1),
        ("picked model and effort", CSV, false, f::PROJECT, true, 0, true, 1),
        ("at the cue bound", &at_bound, false, f::PROJECT, true, 0, false, 1),
        ("independent of typed words' bound", &above_receiving_fixture, false, f::PROJECT, true, 0, false, 1),
        ("pending", CSV, true, f::PROJECT, true, 0, false, 0),
        ("other project", CSV, false, f::PROJECT + 1, true, 0, false, 0),
        ("another provider", CSV, false, f::PROJECT, false, 0, false, 1),
        ("past cues", CSV, false, f::PROJECT, true, 1, false, 0),
    ] {
        let (mut root, account) = opened(words);
        if pending {
            act(&mut root, Act::StartChat);
        }
        if project != f::PROJECT {
            let limits = forge::wire_limits(&f::limits().forge).unwrap();
            let mut parts = wire::decode_playground_answer(&answer(CUE), &limits).unwrap();
            parts.project = Some(project);
            let record = wire::playground_answer(&parts);
            deliver_playground_read(&mut root, Readout::Family { family: wire::FORGE, record: Some(record) });
        }
        if !model {
            event(
                &mut root,
                crate::Event::Client {
                    event: jig_client::Event::Up {
                        up: jig_client::Up::Watched {
                            watch: account,
                            event: c::WatchEvent::Delivered(c::Delivery::Accounts(Box::new(accounts(
                                Some(PROVIDER + 1),
                                true,
                                false,
                            )))),
                        },
                    },
                },
            );
        }
        let choice = if picked {
            use crate::pages::choice;
            act(&mut root, Act::Choice(choice::Act::Model { index: 0, account: None }));
            act(&mut root, Act::Choice(choice::Act::Effort { index: 1 }));
            Some(w::WorkLlm {
                model: Some(b"demo".as_slice().into()),
                effort: Some(b"high".as_slice().into()),
                speed: None,
                account: None,
            })
        } else {
            None
        };
        let mut out = act(&mut root, Act::Suggest { cue });
        let mut sent = List::with_capacity(1);
        while let Some(request) = out.pop() {
            if let crate::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { request, .. } },
            } = request
            {
                let jig_client::Ask::Family { scope, record } = request else {
                    panic!("a suggestion never sends Jig Create")
                };
                assert_eq!(scope, c::Scope::Project(f::PROJECT));
                assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
                sent.push(wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request).expect("one start");
            }
        }
        assert_eq!(sent.len(), count, "{row}");
        if count == 1 {
            assert_eq!(
                sent.as_slice(),
                [w::Request::StartChat(w::StartChat {
                    project: f::PROJECT,
                    words: words.into(),
                    budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })),
                    deadline: None,
                    llm: choice,
                    after: List::with_capacity(0),
                })],
                "{row}"
            );
            let key = root.pages().chats().unwrap().start.expect("copy start pending");
            assert!(act(&mut root, Act::Suggest { cue }).is_empty(), "no second suggestion while pending");
            assert!(act(&mut root, Act::StartChat).is_empty(), "no composer send while pending");
            answer_copy_start(&mut root, key);
        }
        assert_eq!(root.pages().chats().unwrap().words.as_ref(), DRAFT, "{row}");
    }
}

fn answer_copy_start(root: &mut crate::Domain, key: jig_client::Key) {
    let mut out = Queue::uncapped();
    crate::route::told(
        root,
        &f::env(&f::limits()),
        Told::Answered {
            key,
            outcome: jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer {
                    outcome: w::Outcome::Started(w::Started {
                        task: 9,
                        way: b"chat".as_slice().into(),
                        source: b"stock".as_slice().into(),
                        ignored: List::with_capacity(0),
                    }),
                }),
            })),
        },
        &mut out,
    );
    let mut shown = false;
    for request in &out {
        if let crate::Request::Show { address: crate::Address::Chat { task: 9 }, replace: true } = request {
            shown = true;
        }
    }
    assert!(shown, "the copy chat opens on success");
}

#[test]
fn a_failed_first_playground_read_retries_without_confirming_absence() {
    for (failure, confirmed, absent) in [
        (Readout::NotServed { family: Some(wire::FORGE) }, page(), false),
        (Readout::Limit, Readout::Family { family: wire::FORGE, record: None }, true),
        (Readout::Jig(c::ReadResult::None(c::ReadNone::SignedOut)), page(), false),
        (Readout::Family { family: wire::FORGE, record: Some(Box::new([255])) }, page(), false),
    ] {
        let mut side = forge::Side::new(&f::limits().forge, f::SEED);
        let handle = read(&mut side);
        let before = forge::shown(&side);
        let now = Time::from_nanos(1);
        let mut out = Queue::with_capacity(1);
        playground::told(&mut side, &Told::Page { handle, page: failure }, now, f::limits().forge, &mut out);
        assert!(out.is_empty(), "the failed read cannot spin at the same time");
        assert!(side.playground_read_waiting());
        assert!(!side.playground_answered());
        assert!(!side.playground_absent());
        assert_eq!(forge::shown(&side), before, "a failure cannot redraw as an absence");
        let at = now.saturating_add(Duration::from_secs(1));
        assert_eq!(playground::next_deadline(&side), Some(at));
        playground::fire(&mut side, now, &mut out);
        assert!(out.is_empty());
        playground::fire(&mut side, at, &mut out);
        let Some(forge::Request::Client { asked: jig_client::Event::Read { handle: retry, read } }) = out.pop() else {
            panic!("a fresh playground read at the deadline");
        };
        assert_ne!(retry, handle);
        assert_eq!(read, playground::readable());
        assert_eq!(playground::next_deadline(&side), None);
        playground::told(&mut side, &Told::Page { handle: retry, page: confirmed }, at, f::limits().forge, &mut out);
        assert!(side.playground_answered());
        assert_eq!(side.playground_absent(), absent);
        assert_eq!(side.playground_running(), !absent);
        assert!(forge::shown(&side) > before);
        assert_eq!(playground::next_deadline(&side), None);
    }
}

pub(super) type DeploymentAccount = (Option<u32>, bool, bool, c::AccountHolder);
pub(super) const PLAYGROUND_ACCOUNT: DeploymentAccount = (Some(PROVIDER), true, false, c::AccountHolder::Deployment);
pub(super) const OTHER_ACCOUNT: DeploymentAccount = (Some(PROVIDER + 1), true, false, c::AccountHolder::Deployment);
pub(super) fn deployment(rows: &[DeploymentAccount]) -> c::Deployment {
    let bounds = jig_client_protocol_link::Limits::new(f::limits().client.domain, 8).unwrap();
    let mut document = jig_client_protocol_link::translate::documents::deployment(
        jig_client_test_records::owner_deployment_record(),
        &bounds,
    )
    .unwrap();
    document.accounts = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for (provider, usable, cut, holder) in rows {
        let personal = accounts(*provider, *usable, *cut);
        let line = personal.accounts.get(0).unwrap();
        document
            .accounts
            .push(c::Account {
                list: None,
                facts: List::with_capacity(0),
                number: if *provider == Some(PROVIDER) { 42 } else { 43 },
                place: 0,
                provider: *provider,
                provider_name: None,
                manage_usage: None,
                display: line.display.clone(),
                holder: *holder,
                uses: None,
                plan: false,
                sources: line.sources.clone(),
                generation: None,
                state: c::AccountState::Granted,
                usable: *usable,
                expiring: false,
                attention: false,
                spent_until: None,
                runs: List::with_capacity(0),
                waiting: List::with_capacity(0),
                cut: *cut,
            })
            .unwrap();
    }
    document
}
pub(super) fn deliver_deployment(
    root: &mut crate::Domain,
    watch: skein_lib::Token,
    document: c::Deployment,
) -> Queue<crate::Request> {
    event(
        root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Deployment(Box::new(document))),
                },
            },
        },
    )
}
pub(super) fn deployment_watch(out: &mut Queue<crate::Request>) -> Option<skein_lib::Token> {
    let mut watch = None;
    let mut rest = Queue::with_capacity(out.len());
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Open {
                            watch: token,
                            subject: jig_client::Watchable::Jig(c::Subject::Deployment),
                            ..
                        },
                },
        } = request
        {
            assert!(watch.replace(token).is_none(), "one deployment watch");
        } else {
            rest.push(request);
        }
    }
    *out = rest;
    watch
}
pub(super) fn deliver_playground_read(root: &mut crate::Domain, page: Readout) -> Queue<crate::Request> {
    super::deployment::answer(root, true, true);
    playground::told(
        &mut root.forge,
        &Told::Link { link: Link::Offline },
        Time::ZERO,
        f::limits().forge,
        &mut Queue::with_capacity(1),
    );
    let handle = read(&mut root.forge);
    let mut out = Queue::uncapped();
    crate::route::told(root, &f::env(&f::limits()), Told::Page { handle, page }, &mut out);
    crate::route::playground_progress(root, &f::env(&f::limits()), &mut out);
    out
}
pub(super) fn removed(out: &mut Queue<crate::Request>) -> List<skein_lib::Token> {
    let mut attempts = List::with_capacity(4);
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Send { attempt, request: jig_client::Ask::Jig(ask), .. },
                },
        } = request
        {
            assert_eq!(
                *ask,
                c::Ask::AccountChange {
                    holder: c::AskAccountHolder::Deployment,
                    change: c::AccountChange::Remove { account: 42 }
                }
            );
            attempts.push(attempt).unwrap();
        }
    }
    attempts
}

fn confirmed() -> forge::Side {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me = f::start(&mut root, List::with_capacity(0));
    event(
        &mut root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: me,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(f::chats::me()))),
                },
            },
        },
    );
    root.forge
}
fn choose(side: &mut forge::Side, act: forge::Act) -> Queue<forge::Request> {
    let mut out = Queue::uncapped();
    forge::step(
        side,
        &skein_lib::Env { limits: f::limits().forge, now: f::env(&f::limits()).now, wall: f::env(&f::limits()).wall },
        forge::Event::Act { act },
        &mut out,
    );
    out
}
fn sent(out: &mut Queue<forge::Request>, expected: w::Request) -> skein_lib::Token {
    let Some(forge::Request::Send { request, ask: jig_client::Ask::Family { scope, record }, .. }) = out.pop() else {
        panic!("playground request")
    };
    assert_eq!(scope, c::Scope::Deployment);
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(&wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request, &expected);
    assert!(out.is_empty());
    request
}
fn refresh(side: &mut forge::Side, page: Readout) -> Queue<forge::Request> {
    playground::told(side, &Told::Link { link: Link::Offline }, Time::ZERO, f::limits().forge, &mut Queue::uncapped());
    let handle = read(side);
    let mut out = Queue::uncapped();
    assert!(playground::told(side, &Told::Page { handle, page }, Time::ZERO, f::limits().forge, &mut out));
    out
}
fn result(side: &mut forge::Side, request: skein_lib::Token, outcome: w::Outcome) -> Queue<forge::Request> {
    let mut out = Queue::uncapped();
    assert!(playground::told(
        side,
        &Told::Answered {
            key: jig_client::Key { asker: crate::owner::Owner::Forge.asker(), number: request.raw() },
            outcome: jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer { outcome }),
            })),
        },
        Time::ZERO,
        f::limits().forge,
        &mut out
    ));
    out
}
fn end(side: &mut forge::Side) -> skein_lib::Token {
    refresh(side, page());
    sent(&mut choose(side, forge::Act::EndPlayground), w::Request::EndPlayground)
}
#[test]
fn try_the_playground_sends_one_start() {
    let mut side = confirmed();
    refresh(&mut side, Readout::Family { family: wire::FORGE, record: None });
    sent(&mut choose(&mut side, forge::Act::StartPlayground), w::Request::StartPlayground);
    assert!(side.playground_starting());
    assert!(choose(&mut side, forge::Act::StartPlayground).is_empty());
}
#[test]
fn a_running_read_sends_no_start() {
    let mut side = confirmed();
    assert!(refresh(&mut side, page()).is_empty());
    assert!(choose(&mut side, forge::Act::StartPlayground).is_empty());
    assert!(!side.playground_starting());
    assert_eq!(side.playground().unwrap().project, Some(f::PROJECT));
}
#[test]
fn end_sends_one_end_and_shows_leaving_until_the_read_is_none() {
    let mut side = confirmed();
    end(&mut side);
    assert!(side.leaving());
    assert!(choose(&mut side, forge::Act::EndPlayground).is_empty());
    refresh(&mut side, page_with_state(w::PlaygroundState::Resetting));
    assert!(side.leaving());
    refresh(&mut side, Readout::Limit);
    assert!(side.leaving(), "an unavailable read does not finish a reset");
    let mut out = refresh(&mut side, Readout::Family { family: wire::FORGE, record: None });
    assert!(!side.leaving());
    let Some(forge::Request::PlaygroundReset) = out.pop() else { panic!("reset navigation") };
    assert!(out.is_empty());
}
#[test]
fn a_resetting_read_after_a_restart_shows_leaving() {
    let mut side = confirmed();
    let mut out = refresh(&mut side, page_with_state(w::PlaygroundState::Resetting));
    assert!(side.leaving());
    assert!(choose(&mut side, forge::Act::EndPlayground).is_empty());
    let Some(forge::Request::Client { asked: jig_client::Event::Read { handle, .. } }) = out.pop() else {
        panic!("reset reread")
    };
    assert!(out.is_empty());
    playground::told(
        &mut side,
        &Told::Page { handle, page: Readout::Family { family: wire::FORGE, record: None } },
        Time::ZERO,
        f::limits().forge,
        &mut out,
    );
    assert!(!side.leaving());
    let Some(forge::Request::PlaygroundReset) = out.pop() else { panic!("reset navigation") };
    assert!(out.is_empty());
}

#[test]
fn the_reset_opens_the_welcome_at_forge() {
    for answered in [true, false] {
        let mut root = crate::unlinked(&f::limits(), f::SEED);
        root.forge = confirmed();
        let request = end(&mut root.forge);
        let mut child = if answered {
            result(&mut root.forge, request, w::Outcome::Reset)
        } else {
            refresh(&mut root.forge, Readout::Family { family: wire::FORGE, record: None })
        };
        assert!(!root.forge().leaving());
        let mut out = Queue::uncapped();
        crate::route::route_forge(&mut root, &f::env(&f::limits()), &mut child, &mut out);
        let mut addresses = List::with_capacity(1);
        while let Some(request) = out.pop() {
            if let crate::Request::Show { address, .. } = request {
                addresses.push(address).unwrap();
            }
        }
        assert_eq!(addresses.as_slice(), [crate::Address::Welcome { step: crate::Step::Forge { forge: None } }]);
        assert_eq!(
            crate::address::print(addresses.get(0).unwrap(), None).expect("fixed page path").as_ref(),
            b"/welcome?at=forge"
        );
    }
}
#[test]
fn not_offered_ends_leaving_and_rereads_without_navigation() {
    let mut side = confirmed();
    let request = end(&mut side);
    let mut out = result(&mut side, request, w::Outcome::EndRefused(w::EndRefused { why: w::EndRefusal::NotOffered }));
    assert!(!side.leaving());
    let Some(forge::Request::Client { asked: jig_client::Event::Read { .. } }) = out.pop() else {
        panic!("playground reread")
    };
    assert!(out.is_empty());
}
#[test]
fn no_account_removal_is_ever_sent_by_the_client() {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me = f::start(&mut root, List::with_capacity(0));
    let mut frame = f::chats::me();
    frame.deployment_role = Some(c::HeldRole::Owner);
    event(
        &mut root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: me,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(frame))),
                },
            },
        },
    );
    event(
        &mut root,
        crate::Event::Went { place: crate::Place::Address(crate::Address::Welcome { step: crate::Step::Ready }) },
    );
    let mut out = deliver_playground_read(&mut root, page());
    let watch = deployment_watch(&mut out).expect("owner deployment watch on Ready");
    for document in [deployment(&[PLAYGROUND_ACCOUNT, OTHER_ACCOUNT]), deployment(&[OTHER_ACCOUNT]), deployment(&[])] {
        let mut out = deliver_deployment(&mut root, watch, document);
        assert!(removed(&mut out).is_empty());
        assert!(root.forge().playground().is_some(), "a real account does not end the playground");
    }
    let mut out = event(&mut root, crate::Event::Act { action: crate::Action::Forge(forge::Act::EndPlayground) });
    assert!(removed(&mut out).is_empty());
    let mut out = deliver_playground_read(&mut root, Readout::Family { family: wire::FORGE, record: None });
    assert!(removed(&mut out).is_empty());
}

#[test]
fn a_starting_playground_can_have_no_project() {
    let mut side = confirmed();
    let mut parts = wire::decode_playground_answer(&answer(CUE), &w::CEILINGS).unwrap();
    parts.state = w::PlaygroundState::Starting;
    parts.project = None;
    refresh(&mut side, Readout::Family { family: wire::FORGE, record: Some(wire::playground_answer(&parts)) });
    assert!(side.playground_starting());
    assert_eq!(side.playground().unwrap().project, None);
    assert_eq!(side.playground_provider(), Some(PROVIDER));
    assert!(choose(&mut side, forge::Act::StartPlayground).is_empty());
}

#[test]
fn a_starting_read_waits_for_the_local_start_answer() {
    let mut side = confirmed();
    refresh(&mut side, Readout::Family { family: wire::FORGE, record: None });
    let request = sent(&mut choose(&mut side, forge::Act::StartPlayground), w::Request::StartPlayground);
    let pending = refresh(&mut side, page_with_state(w::PlaygroundState::Starting));
    assert!(pending.is_empty(), "the pending start, not a tight read loop, advances the page");
    let mut answered = result(&mut side, request, w::Outcome::Running);
    let Some(forge::Request::Client { asked: jig_client::Event::Read { .. } }) = answered.pop() else {
        panic!("the terminal answer rereads the playground");
    };
    assert!(answered.is_empty());
}

#[test]
fn a_failed_start_can_retry_with_a_new_key_before_resetting() {
    let mut side = confirmed();
    refresh(&mut side, Readout::Family { family: wire::FORGE, record: None });
    let first = sent(&mut choose(&mut side, forge::Act::StartPlayground), w::Request::StartPlayground);
    result(&mut side, first, w::Outcome::StartFailed(w::StartFailed { why: w::StartFailure::Account }));
    assert_eq!(side.playground_failure(), Some(&playground::StartFailure::Account));
    assert!(!side.playground_starting());
    refresh(&mut side, page_with_state(w::PlaygroundState::Starting));
    let retry = sent(&mut choose(&mut side, forge::Act::StartPlayground), w::Request::StartPlayground);
    assert_ne!(first, retry);
    assert!(side.playground_failure().is_none());
    assert!(choose(&mut side, forge::Act::StartPlayground).is_empty());
    refresh(&mut side, page_with_state(w::PlaygroundState::Resetting));
    assert!(choose(&mut side, forge::Act::StartPlayground).is_empty());
}

#[test]
fn a_fake_row_gained_or_lost_reads_the_playground_again() {
    for (row, before, after, expected) in [
        ("first fake", None, Some(w::Mode::Fake), 1),
        ("first real", None, Some(w::Mode::Connected), 0),
        ("gained fake", Some(None), Some(w::Mode::Fake), 1),
        ("lost fake", Some(Some(w::Mode::Fake)), None, 1),
        ("kept fake", Some(Some(w::Mode::Fake)), Some(w::Mode::Fake), 0),
        ("added real", Some(None), Some(w::Mode::Connected), 0),
    ] {
        let (mut root, _, watch) = super::connect::opened(true);
        let mut side = forge::Side::new(&f::limits().forge, f::SEED);
        let pending = read(&mut side);
        let changed = Told::Changed { handle: forge::forges::handle() };
        let mut out = Queue::uncapped();
        if let Some(before) = before {
            super::forges::deliver_forges(&mut root, watch, super::forges::forges_document(before.as_slice(), false));
            assert!(forge::forges::told(&mut side, root.client(), &changed, f::limits().forge, &mut out));
            assert_eq!(out.len(), u32::from(before == Some(w::Mode::Fake)), "{row}: first delivery");
            out.clear();
        }
        super::forges::deliver_forges(&mut root, watch, super::forges::forges_document(after.as_slice(), false));
        assert!(forge::forges::told(&mut side, root.client(), &changed, f::limits().forge, &mut out));
        let mut reads = 0_u32;
        for request in &out {
            if let forge::Request::Client {
                asked: jig_client::Event::Read { handle, read: Readable::Family { record, .. } },
            } = request
                && wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read == w::Read::Playground
            {
                reads += 1;
                assert_ne!(*handle, pending, "{row}: replaces the pending read");
            }
        }
        assert_eq!(reads, expected, "{row}");
    }
}
