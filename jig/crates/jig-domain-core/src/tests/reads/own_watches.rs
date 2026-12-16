//! The core names own watch subjects from live and restored sign-ins (protocol/client/README.md, 5).
use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_contract as contract;
use jig_domain_link::{Hello, Hosting, Phase};

fn identity(party: u8) -> people::Identity {
    people::Identity {
        key: people::IdentityKey { provider: 0, subject: Box::new([party]) },
        login: Box::from(&b"watcher"[..]),
        name: Box::from(&b"Watcher"[..]),
    }
}

fn sign_in(core: &mut Core, limits: &Limits, party: u8) -> (u64, Box<[Record]>) {
    let out = watch_outputs(
        core,
        limits,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(90)),
            identity: identity(party),
        }),
    );
    let mut sign_in = None;
    let mut records = List::with_capacity(u32::try_from(out.len()).expect("bounded sign-in outputs"));
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Write(Write::Save(record))) => records.push(record).expect("decision records"),
            Output::Port(Request::Held(value)) => {
                if let Peer::Party(crate::engine::party::Out::Reply {
                    reply: people::Reply::SignedIn { sign_in: number, .. },
                    ..
                }) = value
                {
                    sign_in = Some(number);
                }
            }
            Output::Port(
                Request::Write(
                    Write::Erase(_)
                    | Write::Wires
                    | Write::CopySettingsRevision(_)
                    | Write::DropHistory { .. }
                    | Write::Output { .. }
                    | Write::DropTranscript { .. },
                )
                | Request::Ask(..)
                | Request::AskDecided(..)
                | Request::Now(_),
            )
            | Output::Host(_) => {}
        }
    }
    (sign_in.expect("live sign-in reply"), records.into_boxed())
}

fn signed_core() -> (Core, Limits, u64, Box<[Record]>) {
    let limits = limits();
    let mut configuration = config(41);
    configuration.owners = Box::new([]);
    let needs = fleet_needs::configured(&configuration, &limits);
    let mut core = new_core(configuration, &limits).expect("fixture core configuration");
    fixtures::restore_needs(&mut core.fleet, &limits, needs);
    core.people.start_restore(Wall::EPOCH);
    finish_people(&mut core.people, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people });
    let (sign_in, records) = sign_in(&mut core, &limits, 1);
    (core, limits, sign_in, records)
}

fn started_signed_core() -> (Core, Limits, u64, Box<[Record]>) {
    let limits = limits();
    let mut configuration = config(41);
    configuration.owners = Box::new([]);
    let mut core = new_core(configuration, &limits).expect("fixture core configuration");
    let mut seeded = finish_start(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits });
    settle_fleet(&mut core.fleet, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet });
    let (sign_in, records) = sign_in(&mut core, &limits, 1);
    let mut saved = List::with_capacity(
        seeded.len().checked_add(u32::try_from(records.len()).expect("sign-in records")).expect("saved records"),
    );
    while let Some(request) = seeded.pop() {
        if let Output::Port(Request::Write(Write::Save(record))) = request {
            saved.push(record).expect("saved records");
        }
    }
    for record in records {
        saved.push(record).expect("saved records");
    }
    let records = saved.into_boxed();
    (core, limits, sign_in, records)
}

fn open(core: &mut Core, limits: &Limits, sign_in: u64, watcher: u64, subject: Watched) -> Box<[Output]> {
    watch_outputs(
        core,
        limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher: Token::new(watcher),
            sign_in,
            subject,
            window: window(),
        }),
    )
}

fn named(core: &Core, watcher: u64) -> &Subject {
    let binding = core.flights.named_watch(Token::new(watcher)).expect("admitted watch");
    core.watches.subject(binding.subject).expect("bound subject")
}

fn frame_party(out: &[Output]) -> u64 {
    let Output::Port(Request::Held(value)) = &out[0] else { panic!("held delivery") };
    let Peer::Party(crate::engine::party::Out::Delivery { document, .. }) = value else { panic!("document delivery") };
    let Document::Frame(frame) = document.as_ref() else { panic!("frame delivery") };
    frame.party
}

#[test]
fn an_own_subject_names_the_sign_ins_party() {
    let (mut core, limits, sign_in, _) = signed_core();
    for (label, subject, expected) in [
        ("Frame", Watched::Frame, Subject::Frame { party: 1 }),
        (
            "Inbox",
            Watched::Inbox { project: None, parts: List::with_capacity(0) },
            Subject::Inbox { party: 1, project: None, parts: List::with_capacity(0) },
        ),
        ("Accounts", Watched::Accounts, Subject::Accounts { party: 1 }),
    ] {
        let out = open(&mut core, &limits, sign_in, 30, subject);
        assert_eq!(named(&core, 30), &expected, "{label}");
        assert_eq!(out.len(), 1, "{label}");
        drop(watch_outputs(
            &mut core,
            &limits,
            CoreEvent::Party(crate::engine::party::In::Unwatch { watcher: Token::new(30) }),
        ));
        drop(watch_outputs(
            &mut core,
            &limits,
            CoreEvent::Party(crate::engine::party::In::Delivered { watcher: Token::new(30) }),
        ));
    }
}

#[test]
fn an_unwatched_party_token_can_open_a_new_watch() {
    use crate::engine::party::In;

    let (mut core, limits, sign_in, _) = signed_core();
    let watcher = Token::new(30);
    assert_eq!(frame_party(&open(&mut core, &limits, sign_in, watcher.raw(), Watched::Frame)), 1);
    let first = core.flights.watch_flight_id(watcher).expect("first watch flight");
    let duplicate = open(&mut core, &limits, sign_in, watcher.raw(), Watched::Frame);
    assert_eq!(duplicate.len(), 1);
    assert_watch_refusal(&duplicate[0], WatchRefusal::Busy);
    assert_eq!(core.flights.watch_flight_id(watcher), Some(first));

    assert!(watch_outputs(&mut core, &limits, CoreEvent::Party(In::Unwatch { watcher })).is_empty());
    let ended = watch_outputs(&mut core, &limits, CoreEvent::Party(In::Delivered { watcher }));
    assert_one_watch_ending(&ended, views::End::Unwatched);
    assert_eq!(core.flights.watch_flight_id(watcher), None);
    // An unknown unwatch still acknowledges the party, without closing a child watch.
    let again = watch_outputs(&mut core, &limits, CoreEvent::Party(In::Unwatch { watcher }));
    assert_eq!(again.len(), 1);
    assert_one_watch_ending(&again, views::End::Unwatched);
    for event in [In::Delivered { watcher }, In::StreamDelivered { watcher }] {
        assert!(watch_outputs(&mut core, &limits, CoreEvent::Party(event)).is_empty());
    }
    assert_eq!(core.flights.watch_flights(), 0);

    assert_eq!(frame_party(&open(&mut core, &limits, sign_in, watcher.raw(), Watched::Frame)), 1);
    let second = core.flights.watch_flight_id(watcher).expect("new watch flight");
    assert_ne!(first, second);
    assert!(core.flights.watch_binding(first).is_none());
}

fn idle_frame_watch() -> (Core, Limits, u64, Token) {
    let (mut core, limits, sign_in, _) = signed_core();
    let watcher = Token::new(30);
    drop(open(&mut core, &limits, sign_in, watcher.raw(), Watched::Frame));
    drop(watch_outputs(&mut core, &limits, CoreEvent::Party(crate::engine::party::In::Delivered { watcher })));
    (core, limits, sign_in, watcher)
}

#[test]
fn taking_project_charters_marks_members_frames() {
    const PROJECT: u32 = 1;
    const MEMBER_WATCH: u64 = 30;
    const OUTSIDER_WATCH: u64 = 31;
    let (mut core, limits, member_sign_in, _) = started_signed_core();
    let (outsider_sign_in, _) = sign_in(&mut core, &limits, 2);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    drop(step(
        &mut core,
        &env,
        CoreEvent::People(people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        }),
    ));
    for (sign_in, watcher) in [(member_sign_in, MEMBER_WATCH), (outsider_sign_in, OUTSIDER_WATCH)] {
        drop(open(&mut core, &env.limits, sign_in, watcher, Watched::Frame));
        drop(watch_outputs(
            &mut core,
            &env.limits,
            CoreEvent::Party(crate::engine::party::In::Delivered { watcher: Token::new(watcher) }),
        ));
    }
    drop(finish_watch_outputs(&mut core, &env.limits));
    let member = core.flights.named_watch(Token::new(MEMBER_WATCH)).unwrap().subject;
    let outsider = core.flights.named_watch(Token::new(OUTSIDER_WATCH)).unwrap().subject;
    assert!(!core.watches.subject_marks().contains(&member));
    assert!(!core.watches.subject_marks().contains(&outsider));

    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::Charters { set: project_charters::set(1), followers: Box::new([]) }),
    ));
    assert_eq!(core.project_charters(PROJECT), 1);
    assert!(core.watches.subject_marks().contains(&member));
    assert!(!core.watches.subject_marks().contains(&outsider));
}

#[test]
fn finishing_ends_a_watch_whose_subject_is_missing() {
    let (mut core, limits, _, watcher) = idle_frame_watch();
    let subject = core.flights.named_watch(watcher).expect("admitted watch").subject;
    core.watches.release_subject(subject);
    core.reclaim();

    let out = finish_watch_outputs(&mut core, &limits);
    assert_one_watch_ending(&out, views::End::Gone);
    assert!(core.flights.named_watch(watcher).is_none());
}

#[test]
fn a_watch_reopened_before_reclaim_keeps_its_subject() {
    const REOPENED: u64 = 31;
    let (mut core, limits, sign_in, watcher) = idle_frame_watch();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Party(crate::engine::party::In::Unwatch { watcher })));
    drop(open(&mut core, &limits, sign_in, REOPENED, Watched::Frame));
    let subject = core.flights.named_watch(Token::new(REOPENED)).expect("reopened watch").subject;
    core.reclaim();

    assert_eq!(core.watches.subject(subject), Some(&Subject::Frame { party: 1 }));
}

#[test]
fn a_subject_reopened_before_reclaim_stays_bound() {
    use crate::engine::party::In;

    let (mut core, limits, sign_in, _) = signed_core();
    let watcher = Token::new(30);
    assert_eq!(frame_party(&open(&mut core, &limits, sign_in, watcher.raw(), Watched::Frame)), 1);
    assert!(watch_outputs(&mut core, &limits, CoreEvent::Party(In::Unwatch { watcher })).is_empty());
    let ended = watch_outputs(&mut core, &limits, CoreEvent::Party(In::Delivered { watcher }));
    assert_one_watch_ending(&ended, views::End::Unwatched);

    // A client can subscribe again in the same pass, before reclaim.
    assert_eq!(frame_party(&open(&mut core, &limits, sign_in, 31, Watched::Frame)), 1);
    core.reclaim();
    assert_eq!(named(&core, 31), &Subject::Frame { party: 1 });
}

#[test]
fn a_watch_refused_by_views_does_not_reserve_its_party_token() {
    let (mut core, mut limits, sign_in, _) = signed_core();
    limits.views.watchers_per_party = 1;
    assert_eq!(frame_party(&open(&mut core, &limits, sign_in, 30, Watched::Frame)), 1);
    let refused = open(&mut core, &limits, sign_in, 31, Watched::Frame);
    assert_eq!(refused.len(), 1);
    assert_watch_refusal(&refused[0], WatchRefusal::Busy);
    assert_eq!(core.views.watchers(), 1);
    assert_eq!(core.flights.watch_flight_id(Token::new(31)), None);

    limits.views.watchers_per_party = 2;
    assert_eq!(frame_party(&open(&mut core, &limits, sign_in, 31, Watched::Frame)), 1);
    assert_eq!(core.views.watchers(), 2);
}

#[test]
fn an_own_subject_after_a_restart_names_the_restored_sign_ins_party() {
    let (original, limits, sign_in, records) = started_signed_core();
    let mut restored = new_core(config(42), &limits).expect("fixture core configuration");
    let _start = restored.start_begin(false, Wall::EPOCH);
    let mut header = original.counters.deployment();
    header.commits = 1;
    assert_eq!(
        restored.restore_core(CoreRecord::Deployment(header), &limits),
        Restored::Deployment { commits: header.commits }
    );
    for record in records {
        match record {
            Record::People(people::Stored::Policy { project, name, value }) => {
                assert!(restored.restore_policy(&limits, project, name, value));
            }
            Record::People(record) => {
                drop(watch_outputs(&mut restored, &limits, CoreEvent::People(people::Event::Restore { record })));
            }
            Record::Core(record) => {
                assert_ne!(restored.restore_core(record, &limits), Restored::Rejected);
            }
            Record::Tasks(_) | Record::Notes(_) | Record::Accounts(_) => {
                panic!("sign-in saves only its people and header")
            }
        }
    }
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let action = restored.start_done(&env, crate::start::Phase::LoadCore, &mut Queue::uncapped());
    drop(finish_started(&mut restored, &env, action));
    let out = open(&mut restored, &limits, sign_in, 30, Watched::Frame);
    assert_eq!(named(&restored, 30), &Subject::Frame { party: 1 });
    assert_eq!(frame_party(&out), 1);
}

#[test]
fn two_parties_frames_stay_two_subjects() {
    let (mut core, limits, first, _) = signed_core();
    let (second, _) = sign_in(&mut core, &limits, 2);
    let first_out = open(&mut core, &limits, first, 30, Watched::Frame);
    let second_out = open(&mut core, &limits, second, 31, Watched::Frame);
    assert_eq!(named(&core, 30), &Subject::Frame { party: 1 });
    assert_eq!(named(&core, 31), &Subject::Frame { party: 2 });
    assert_eq!(core.watches.subjects().len(), 2);
    assert_eq!(frame_party(&first_out), 1);
    assert_eq!(frame_party(&second_out), 2);
}

#[test]
fn an_own_subject_of_an_ended_sign_in_is_refused_signed_out() {
    let (mut core, limits, sign_in, _) = signed_core();
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::SignOut { sign_in, reply_to: ReplyTo::new(Token::new(91)) }),
    ));
    for (label, subject) in [
        ("Frame", Watched::Frame),
        ("Inbox", Watched::Inbox { project: None, parts: List::with_capacity(0) }),
        ("Accounts", Watched::Accounts),
    ] {
        let out = open(&mut core, &limits, sign_in, 30, subject);
        assert_watch_refusal(&out[0], WatchRefusal::SignedOut);
        assert!((core.flights.watch_flights() == 0), "{label}");
    }
}

#[test]
fn an_own_accounts_subject_names_the_sign_ins_party() {
    let (mut core, limits, first, _) = signed_core();
    let (second, _) = sign_in(&mut core, &limits, 2);
    drop(open(&mut core, &limits, first, 30, Watched::Accounts));
    drop(open(&mut core, &limits, second, 31, Watched::Accounts));
    assert_eq!(named(&core, 30), &Subject::Accounts { party: 1 });
    assert_eq!(named(&core, 31), &Subject::Accounts { party: 2 });
    assert_eq!(core.watches.subjects().len(), 2);
}

fn watching_accounts() -> (Core, Limits) {
    let (mut core, limits, sign_in, _) = signed_core();
    drop(open(&mut core, &limits, sign_in, 30, Watched::Accounts));
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Delivered { watcher: Token::new(30) }),
    ));
    drop(finish_watch_outputs(&mut core, &limits));
    (core, limits)
}

fn accounts_marked(core: &Core) -> bool {
    core.watches.subject_marks().contains(&core.flights.named_watch(Token::new(30)).unwrap().subject)
}

fn hello() -> fleet::Event {
    fleet::Event::Hello {
        worker: 0,
        channel: Token::new(77),
        hello: Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::default(),
            bounds: fixtures::bounds(),
            stop_bound: Duration::ZERO,
            slots: 1,
            workstreams: Box::new([]),
            hosting: Box::new([]),
        },
    }
}

#[test]
fn a_fleet_hello_marks_an_open_accounts_watch() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(hello())));
    assert!(accounts_marked(&core));
}

#[test]
fn a_fleet_loss_marks_an_open_accounts_watch() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(hello())));
    drop(finish_watch_outputs(&mut core, &limits));
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(fleet::Event::Lost { channel: Token::new(77) })));
    assert!(accounts_marked(&core));
}

#[test]
fn a_host_grace_expiry_marks_an_open_accounts_watch() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(fleet::Event::Loaded)));
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(listed_host())));
    drop(finish_watch_outputs(&mut core, &limits));
    let now = core.fleet.next_deadline().expect("adopted worker grace");
    drop(fire(&mut core, &Env { now, wall: Wall::EPOCH, limits }, Timer::Fleet));
    assert!(accounts_marked(&core));
}

#[test]
fn a_role_change_marks_an_open_accounts_watch() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::Roles {
            project: people::DEPLOYMENT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        }),
    ));
    assert!(accounts_marked(&core));
}

#[test]
fn a_period_ledger_save_leaves_an_accounts_watch_unmarked() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Tasks(tasks::Event::Check)));
    drop(watch_outputs(&mut core, &limits, CoreEvent::Tasks(tasks::Event::Restored)));
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Tasks(tasks::Event::OpenPeriod {
            reply_to: ReplyTo::new(Token::new(91)),
            project: 1,
            period: 1,
            budget: 1000,
        }),
    );
    let mut saved = false;
    for request in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ledger(_))))) = request {
            saved = true;
        }
    }
    assert!(saved, "exercise a real period-ledger save");
    assert!(!accounts_marked(&core));
}

#[test]
fn an_attempt_acknowledgement_leaves_an_accounts_watch_unmarked() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Fleet(fleet::Event::Acknowledge { run: Token::new(90), attempt: Token::new(92) }),
    ));
    assert!(!accounts_marked(&core));
}

fn listed_host() -> fleet::Event {
    let fleet::Event::Hello { channel, worker, mut hello } = hello() else { panic!("hello fixture") };
    hello.hosting = Box::new([Hosting { run: Token::new(90), attempt: Token::new(92), phase: Phase::Active }]);
    fleet::Event::Hello { channel, worker, hello }
}

fn busy() -> fleet::Event {
    fleet::Event::Answer {
        channel: Token::new(77),
        run: Token::new(90),
        attempt: Token::new(92),
        answer: fleet::Answer::Busy,
        terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
    }
}

#[test]
fn a_host_drain_marks_an_open_accounts_watch() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(listed_host())));
    drop(finish_watch_outputs(&mut core, &limits));
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(busy())));
    assert!(accounts_marked(&core));
}

#[test]
fn lifting_a_host_drain_marks_an_open_accounts_watch() {
    let (mut core, limits) = watching_accounts();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(listed_host())));
    drop(watch_outputs(&mut core, &limits, CoreEvent::Fleet(busy())));
    drop(finish_watch_outputs(&mut core, &limits));
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Fleet(fleet::Event::Cancel { run: Token::new(90), attempt: Token::new(92) }),
    ));
    assert!(!accounts_marked(&core), "fencing keeps the draining slot until its host answers");
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Fleet(fleet::Event::Answer {
            channel: Token::new(77),
            run: Token::new(90),
            attempt: Token::new(92),
            answer: fleet::Answer::Parked,
            terminal: terminal_fixture(fleet::Outcome::End(tasks::End::Parked)),
        }),
    ));
    assert!(accounts_marked(&core));
}

#[test]
fn whose_routes_a_read_and_its_whole_reply_and_refuses_it_while_stopping() {
    let (mut core, limits, sign_in, _) = signed_core();
    let to = Token::new(987);
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::Whose { reply_to: ReplyTo::new(to), sign_in }),
    );
    let mut replies = 0_u32;
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Held(value)) => {
                if let Peer::Party(crate::engine::party::Out::Reply {
                    to: destination,
                    reply: people::Reply::Signer(signer),
                }) = value
                {
                    assert_eq!(destination.into_token(), to);
                    assert_eq!(signer, Some(people::Signer { identity: identity(1), kind: people::Kind::Person }));
                    replies = replies.saturating_add(1);
                }
            }
            Output::Port(Request::Write(_)) => panic!("Whose writes nothing"),
            Output::Port(Request::Ask(..) | Request::AskDecided(..) | Request::Now(_)) | Output::Host(_) => {}
        }
    }
    assert_eq!(replies, 1);
    drop(watch_outputs(&mut core, &limits, CoreEvent::Application(application::In::Stopping)));
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::Whose { reply_to: ReplyTo::new(to), sign_in }),
    );
    let mut answered = false;
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Held(value)) => {
                if let Peer::Party(crate::engine::party::Out::Reply { to: destination, reply }) = value {
                    assert_eq!(destination.into_token(), to);
                    assert_eq!(reply, people::Reply::Again(people::Again::NotReady));
                    answered = true;
                }
            }
            Output::Port(Request::Write(_)) => panic!("Whose writes nothing while stopping"),
            Output::Port(Request::Ask(..) | Request::AskDecided(..) | Request::Now(_)) | Output::Host(_) => {}
        }
    }
    assert!(answered);
}

#[test]
fn a_stopping_core_refuses_renewal_as_new_work() {
    let (mut core, limits, sign_in, _) = signed_core();
    drop(watch_outputs(&mut core, &limits, CoreEvent::Application(application::In::Stopping)));
    let to = Token::new(987);
    for event in [
        CoreEvent::Party(crate::engine::party::In::Renew { reply_to: ReplyTo::new(to), sign_in }),
        CoreEvent::People(people::Event::Renew { reply_to: ReplyTo::new(to), sign_in }),
    ] {
        assert!(event.new_work());
        let out = watch_outputs(&mut core, &limits, event);
        let [Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply { to: destination, reply })))] =
            &*out
        else {
            panic!("one held renewal refusal: {out:?}");
        };
        assert_eq!(*destination, ReplyTo::new(to));
        assert_eq!(*reply, people::Reply::Again(people::Again::NotReady));
    }
}

#[test]
fn a_delivered_watch_permits_idle_but_an_unanswered_request_does_not() {
    let (mut core, limits, sign_in, _) = started_signed_core();
    drop(open(&mut core, &limits, sign_in, 30, Watched::Frame));
    let _committed = core.counters.next_commit();
    assert!(core.quiescent(true), "a retained watch awaits no answer");
    let owner = core.flights.effect_owner();
    assert!(!core.quiescent(true), "a staged effect still needs its answer");
    drop(core.flights.land_kind(owner, flight::Kind::EffectStaging));
    assert!(core.quiescent(true));
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Unwatch { watcher: Token::new(30) }),
    ));
    drop(watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Delivered { watcher: Token::new(30) }),
    ));
    let _committed = core.counters.next_commit();
    assert!(core.flights.is_empty());
    assert!(core.quiescent(true));
}

#[test]
fn an_application_wait_permits_idle_while_its_effect_is_unanswered() {
    let (mut core, limits, sign_in, _) = started_signed_core();
    let mut out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(91)), sign_in, key: [2; 16] },
                people::ApplicationScope::Own,
                ops::Op::Application { connector: 1, digest: [3; 32] },
            )),
            carrying: Some(Carrying::Application { owner: Token::new(92), carried: None, named_tasks: Box::new([]) }),
            models: Box::new([]),
        },
    );
    let mut application = None;
    for row in &mut out {
        if let Output::Port(Request::Ask(
            _,
            contract::Ask::Requests(contract::requests::Ask::Decide { request, token, .. }),
        )) = row
        {
            application = Some((*request, *token));
        }
    }
    let (request, token) = application.expect("admitted application");
    let _committed = core.counters.next_commit();
    assert!(core.quiescent(true), "external application action is a permitted wait");
    let effect = core.flights.effect_owner();
    assert!(!core.quiescent(true), "active application work still prevents idle");
    drop(core.flights.land_kind(effect, flight::Kind::EffectStaging));
    assert!(core.quiescent(true));
    drop(watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Requests(contract::requests::Up::Decided { request, outcome: Ok(token) }),
    ));
    let _committed = core.counters.next_commit();
    assert!(core.flights.is_empty());
    assert!(core.quiescent(true));
}
