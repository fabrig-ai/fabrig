use crate::decision::{
    Counters, Decision, Delivery, Journal as SkeinJournal, JournalOutput as Output, accept_routed,
    committed as mark_committed, resume as release_ready,
};
use crate::{Deployment, Domain, Family, Key, Record, Write};
use alloc::boxed::Box;
use jig_domain_contract::parts;
use jig_domain_core as core;
use jig_domain_core::test_access;
use skein_lib::{Env, List, Queue, Token, Wall};
use step_journal_fixture::{Journal, accept, decision, fresh};
use temper_engine_step_kit::assignment::{held_assignment, held_fitted};
use temper_engine_step_kit::journal::{DEPLOYMENT, LIMITS, bytes, turn};

temper_engine_step_kit::journal_fixture!(crate);
temper_engine_step_kit::start_fixture!(crate);
temper_engine_step_kit::room_fixture!(crate);
temper_engine_step_kit::project_charter_fixture!(crate, super::step_start_fixture);
pub(crate) use temper_engine_step_kit::project_charters::owned_repository;

#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

mod admission;
temper_engine_step_kit::attention_fixture!(crate);
mod budget;
mod change_facts;
pub(crate) use temper_engine_step_kit::change_row;
mod checkpoints;
mod decided_facts;
mod dismiss;
mod document_call;
pub(crate) mod documents;
mod forge_effect_denied;
mod forge_route;
mod forge_task_facts;
pub(crate) mod guides;
mod history;
mod looked;
mod project_charters;
mod projection_room;
pub(crate) mod projection_settled;
mod public;
mod remember;
pub(crate) use projection_settled::{funded_task, live_task, make_task, make_task_with_budget, plain_task_batch};
pub(crate) mod host_ports;
mod kinds;
pub(crate) use kinds::facts as settings_facts;
pub(crate) use kinds::follow_way_settings;
mod release;
mod removal;
mod restore_fit;
mod resume;
temper_engine_step_kit::resume_fixture!(crate);
temper_engine_step_kit::role_file_fixture!(crate);
pub(crate) mod role_files;
mod setup;
mod start_stop;
mod start_wait;
mod validity;
mod watch_room;

pub(crate) fn accept_step(domain: &mut Domain, env: &Env<crate::Limits>, decision: Decision) {
    accept_test_decision(domain, &env.limits.journal, decision, false);
}

pub(crate) fn accept_test_decision(
    domain: &mut Domain,
    limits: &crate::JournalLimits,
    decision: Decision,
    persist_header: bool,
) {
    let env = Env { now: skein_lib::Time::ZERO, wall: Wall::EPOCH, limits: domain.limits };
    domain.refresh_status(&env);
    let header = crate::domain::seal_header(domain, &decision, persist_header);
    accept_routed(&mut domain.journal, limits, decision, header).unwrap();
}

#[test]
fn a_refused_commit_stops_the_root_once() {
    for (durable, sent, number) in [(0, 0, 0), (0, 0, 1), (0, 0, u64::MAX), (8, 9, 7), (8, 9, 10)] {
        let (mut domain, env) = resume_fixture::root();
        test_access::core_mut(&mut domain.engine).counters =
            Counters::new(Deployment { commits: durable, ..domain.deployment() });
        domain.journal = SkeinJournal::uncapped(1, durable);
        domain.sent_commit = durable;
        domain.durable_commit = durable;
        let mut setup = Queue::uncapped();
        for _ in durable..sent {
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            crate::domain::save(&mut decision, &env.limits, turn(1, 0));
            crate::domain::close(&mut domain, &env, decision, &mut setup);
            crate::domain::send_commit(&mut domain, &mut setup);
        }
        let mut out = Queue::uncapped();
        crate::step(&mut domain, &env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 }));
        crate::release(&mut domain, &env, &mut out);
        assert_eq!(out.pop(), Some(crate::Request::Stop), "refused commit {number}");
        assert!(out.is_empty());
        assert_eq!(domain.journal_stop(), Some(crate::JournalStop::Refused { commit: number, sent, durable }));
        crate::step(&mut domain, &env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 }));
        crate::release(&mut domain, &env, &mut out);
        assert!(out.is_empty(), "the stopped root emits Stop once");
    }
}

#[test]
fn a_root_store_edge_overrun_releases_only_stop_and_discards_immediate_outputs() {
    let (mut domain, env) = resume_fixture::root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    for number in 1..=env.limits.journal.writes {
        crate::domain::save(&mut decision, &env.limits, turn(number, 1));
    }
    let mut out = Queue::uncapped();
    out.push(crate::Request::Drained);
    crate::domain::close(&mut domain, &env, decision, &mut out);
    crate::domain::stage_now(&mut domain, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(out.pop(), Some(crate::Request::Stop));
    assert!(out.is_empty());
    crate::try_step(&mut domain, &env, crate::Event::Resume).unwrap();
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "nothing from the failed decision or after it leaves");
    assert!(domain.journal.stopped());
    assert_eq!(domain.journal_stop(), Some(crate::JournalStop::PastEdge { writes: env.limits.journal.writes }));
}

#[test]
fn a_sign_in_cap_routes_from_the_party_input_to_the_core() {
    let (mut domain, env) = resume_fixture::root();
    let cap = Wall::from_nanos(1200);
    crate::step(
        &mut domain,
        &env,
        crate::Event::Party(crate::PartyInput::SignedIn {
            reply_to: skein_lib::ReplyTo::new(Token::new(73)),
            identity: jig_domain_people::Identity {
                key: jig_domain_people::IdentityKey { provider: 0, subject: Box::new([1]) },
                login: b"person".as_slice().into(),
                name: b"Person".as_slice().into(),
            },
            held: None,
            until: Some(cap),
        }),
    );
    assert_eq!(test_access::core(&domain.engine).people.next_wall_expiry(), Some(cap));
}

#[test]
fn new_work_waits_at_the_watermark_and_admitted_work_is_always_taken() {
    use crate::{Event, PartyInput, StoreInput};
    use skein_lib::{ReplyTo, Token};
    fn call() -> Event {
        Event::Party(PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(72)),
                    sign_in: 99,
                    key: [7; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([]) },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        })
    }
    let mut limits = resume_fixture::limits();
    limits.watermark = limits.journal.commits + 2;
    assert_ne!(limits.watermark, crate::default_watermark(&limits.journal));
    let (mut domain, env) = budget::turn_root(&limits);
    // Header-only commits give an exact backlog without held-output entries.
    for _ in 0..u64::from(env.limits.watermark) - 1 {
        crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, Family::Message).unwrap();
        crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    }
    assert_eq!(crate::limits::backlog(&domain), u64::from(env.limits.watermark) - 1);
    assert!(crate::limits::backlog(&domain) > u64::from(env.limits.journal.commits));
    crate::try_step(&mut domain, &env, call()).expect("past commits but below the watermark the call is taken");
    // This unauthenticated call owns one held refusal, bringing backlog to the mark.
    assert_eq!(crate::limits::backlog(&domain), u64::from(env.limits.watermark));
    let returned = crate::try_step(&mut domain, &env, call()).expect_err("at the mark new work waits");
    let Event::Party(PartyInput::Act { act, carrying: None, models, .. }) = &returned else {
        panic!("the original call is returned");
    };
    let jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key, .. } = &act.by else {
        panic!("the original call is returned");
    };
    let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops.clone(), compound: act.compound };
    assert_eq!(reply_to, &ReplyTo::new(Token::new(72)));
    assert_eq!((*sign_in, *key), (99, [7; 16]));
    assert!(models.is_empty());
    assert_eq!(
        ask,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([]) }
        )
    );
    let mut callbacks = released_fleet_callbacks(&mut domain, &env, HostCallbacks::Turn);
    let released = callbacks.pop().expect("durable turn acknowledgement");
    crate::try_step(&mut domain, &env, released).expect("released work advances at the mark");
    let mut last = 0;
    while let Some(Output::Commit { number, .. }) = crate::commit(&mut domain.journal, &env.limits.journal) {
        last = number;
    }
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number: last, fill: 0 }))
        .expect("store completion is always taken");
    assert!(crate::limits::backlog(&domain) < u64::from(env.limits.watermark));
    crate::try_step(&mut domain, &env, returned).expect("after completion the returned call is taken");
    assert!(!domain.journal.stopped());
}

#[test]
fn a_worker_call_at_the_watermark_is_handed_back_whole_and_taken_after_progress() {
    use crate::{Call, CallInput, Event, StoreInput, Tool, WorkerInput};
    let mut limits = resume_fixture::limits();
    limits.watermark = limits.journal.commits + 2;
    let (mut domain, env) = budget::turn_root(&limits);
    for _ in 0..u64::from(env.limits.watermark) {
        crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, Family::Message).unwrap();
        crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    }
    assert_eq!(crate::limits::backlog(&domain), u64::from(env.limits.watermark));
    let call = || host_ports::arrival(1, 1, b"unavailable", Tool::Unavailable);
    let returned = crate::try_step(&mut domain, &env, call()).expect_err("at the mark a call waits");
    let Event::Worker(WorkerInput::Call { call: held, .. }) = &returned else {
        panic!("the original call is returned")
    };
    assert_eq!((held.run, held.attempt), (Token::new(1), Token::new(1)));
    assert_eq!(held.name.as_ref(), b"one typed call");
    let CallInput::Tool(Call { tool: Tool::Unavailable, .. }) = &held.decoded else {
        panic!("its decoded tool comes back with it");
    };
    let mut last = 0;
    while let Some(Output::Commit { number, .. }) = crate::commit(&mut domain.journal, &env.limits.journal) {
        last = number;
    }
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number: last, fill: 0 }))
        .expect("store completion is always taken");
    assert!(crate::limits::backlog(&domain) < u64::from(env.limits.watermark));
    crate::try_step(&mut domain, &env, returned).expect("after progress the returned call is taken");
}

#[test]
fn counter_and_commit_overflow_cannot_reuse_names() {
    let mut j = Journal::new(Deployment { tasks: u64::MAX, commits: u64::MAX, ..DEPLOYMENT }, &LIMITS);
    assert_eq!(fresh(&mut j, Family::Task), None);
    let mut out = Queue::with_capacity(1);
    let d = decision(&mut j, 1);
    accept(&mut j, &LIMITS, d, &mut out).unwrap();
    assert!(j.stopped());
    assert!(out.is_empty());
    assert_eq!(j.deployment().tasks, u64::MAX);

    let (mut domain, env) = resume_fixture::root();
    test_access::core_mut(&mut domain.engine).counters =
        Counters::new(Deployment { commits: u64::MAX, ..domain.deployment() });
    domain.journal = SkeinJournal::uncapped(1, u64::MAX);
    domain.sent_commit = u64::MAX;
    domain.durable_commit = u64::MAX;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::domain::save(&mut decision, &env.limits, turn(1, 1));
    let mut out = Queue::uncapped();
    crate::domain::close(&mut domain, &env, decision, &mut out);
    assert_eq!(out.pop(), Some(crate::Request::Stop));
    assert!(out.is_empty());
    assert_eq!(domain.journal_stop(), Some(crate::JournalStop::Counter));
    crate::try_step(&mut domain, &env, crate::Event::Resume).unwrap();
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "the counter stop is emitted once");
}

#[test]
fn deep_child_rows_and_arbitrary_internal_payloads_are_refused_before_retention() {
    use jig_domain_people as people;
    const OVER_BOUND: usize = 257; // One byte past the journal's playground note bound.
    let limits = crate::JournalLimits {
        commits: 1,
        held: 2,
        writes: 2,
        deliveries: 2,
        transcript_bytes: 4,
        result_bytes: 4,
        run_bytes: 1,
    };
    let mut journal = SkeinJournal::uncapped(1, 0);
    let mut decision = Decision::decide(&mut journal, &limits);
    let row = Record::Core(jig_domain_core::Record::People(people::Stored::Person {
        number: 1,
        identity: people::Identity {
            key: people::IdentityKey { provider: 0, subject: 1_u64.to_be_bytes().into() },
            login: b"abc".as_slice().into(),
            name: b"de".as_slice().into(),
        },
    }));
    assert_eq!(crate::record_bytes(&row), Some(13));
    assert!(decision.write(&limits, Write::Save(row)).is_err());
    let roster_answer = Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
        models: Box::new([]),
        key: people::RequestKey { person: 1, key: [1; 16] },
        intent: Box::new(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
            },
        )),
        outcome: people::Outcome::RolesSet { project: 1 },
        at: Wall::EPOCH,
    }));
    assert_eq!(
        crate::record_bytes(&roster_answer),
        Some(u64::try_from(size_of::<people::Holding>()).expect("holding slot"))
    );
    assert!(
        decision.write(&limits, Write::Save(roster_answer)).is_err(),
        "saved keyed roster has separately owned bounded bytes"
    );
    let line = [b'x'; OVER_BOUND];
    let callback = Delivery::PlaygroundNote { line: Box::from(line.as_slice()) };
    let refused = decision.deliver(&limits, callback);
    assert!(refused.is_err(), "a callback over its bound cannot bypass bounds through the journal");
    let Err(Delivery::PlaygroundNote { line: returned }) = refused else { panic!("the same callback is returned") };
    assert_eq!(returned.as_ref(), line.as_slice());
}

#[test]
fn held_assignment_checks_owned_bytes_and_section_backing_before_acceptance() {
    let limits = crate::JournalLimits {
        commits: 1,
        held: 1,
        writes: 1,
        deliveries: 1,
        transcript_bytes: 4,
        result_bytes: 4,
        run_bytes: 512,
    };
    let mut assignment = Box::new(held_assignment());
    let bytes = crate::limits::run_charter_bytes(&assignment.run).expect("fixture charter bytes");
    let limits = crate::JournalLimits { run_bytes: u32::try_from(bytes).expect("tiny charter"), ..limits };
    let mut journal = SkeinJournal::uncapped(1, 0);
    let mut decision = Decision::decide(&mut journal, &limits);
    let channel = Token::new(1);
    let mut over = held_fitted(&assignment, b"1234");
    over.gathered_text_bytes = 5; // Fit cut the body, but the original section exceeded its limit.
    assert!(
        decision
            .deliver(&limits, Delivery::Assigned { channel, assignment: assignment.clone(), fitted: over })
            .is_err()
    );
    let mut too_many = held_fitted(&assignment, b"");
    let first = ::core::mem::replace(&mut too_many.charter.brief.sections, Box::new([])).into_iter().next().unwrap();
    let second = held_fitted(&assignment, b"").charter.brief.sections.into_iter().next().unwrap();
    too_many.charter.brief.sections = Box::new([first, second]);
    assert!(
        decision
            .deliver(&limits, Delivery::Assigned { channel, assignment: assignment.clone(), fitted: too_many })
            .is_err()
    );
    for waiting in [skein_lib::Duration::from_secs(1), skein_lib::Duration::ZERO] {
        assignment.run.policy.waiting = waiting;
        let mut journal = SkeinJournal::uncapped(1, 0);
        let mut decision = Decision::decide(&mut journal, &limits);
        let fitted = held_fitted(&assignment, b"1234");
        decision
            .deliver(&limits, Delivery::Assigned { channel, assignment: assignment.clone(), fitted })
            .expect("the exact run and gathered brief envelopes accept the assignment");
    }
    let fitted = held_fitted(&assignment, b"1234");
    assignment.run.sources = Box::new([Some(1), Some(2)]);
    assignment.run.accounts = Box::new([
        jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 },
        jig_domain_authority::AccountBinding { provider: 2, account: 2, source: 2 },
    ]);
    let mut journal = SkeinJournal::uncapped(1, 0);
    let mut decision = Decision::decide(&mut journal, &limits);
    assert!(decision.deliver(&limits, Delivery::Assigned { channel, assignment, fitted }).is_err());
}

#[test]
fn a_retained_model_context_counts_its_owned_names() {
    use jig_domain_people as people;
    let row = Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
        key: people::RequestKey { person: 1, key: [1; 16] },
        intent: Box::new(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([]) },
        )),
        models: Box::new([Box::from(b"small".as_slice())]),
        outcome: people::Outcome::RolesSet { project: 1 },
        at: Wall::EPOCH,
    }));
    let expected = u64::try_from(size_of::<Box<[u8]>>() + b"small".len()).expect("one name fits");
    assert_eq!(crate::record_bytes(&row), Some(expected));
}

#[test]
fn a_program_declaration_counts_both_retained_names_and_models() {
    use jig_domain_people as people;
    let name = b"work-login";
    let row = Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
        key: people::RequestKey { person: 1, key: [1; 16] },
        intent: Box::new(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Own,
                change: people::AccountChange::DeclareProgram { provider: 1, join: None, name: name.as_slice().into() },
            },
        )),
        models: Box::new([Box::from(b"small".as_slice())]),
        outcome: people::Outcome::AccountProgramDeclared { source: 1, name: name.as_slice().into() },
        at: Wall::EPOCH,
    }));
    let expected = size_of::<Box<[u8]>>() + b"small".len() + 2 * name.len();
    assert_eq!(crate::record_bytes(&row), Some(u64::try_from(expected).expect("bounded owned bytes")));
}
#[test]
fn an_issued_program_counts_its_retained_name() {
    let name = b"work-login";
    let row = Record::Core(jig_domain_core::Record::Accounts(jig_domain_accounts::Stored::Issued {
        number: 1,
        holder: jig_domain_accounts::Holder::Party(1),
        name: name.as_slice().into(),
        signed_out: true,
    }));
    assert_eq!(crate::record_bytes(&row), Some(skein_lib::len_u64(name.len())));
}

#[test]
fn a_program_sign_out_counts_its_retained_worker_failures() {
    use jig_domain_people as people;
    let name = b"worker-a";
    let row = Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
        key: people::RequestKey { person: 1, key: [1; 16] },
        intent: Box::new(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountSignOut { holder: people::AccountHolder::Own, source: 1 },
        )),
        models: Box::new([]),
        outcome: people::Outcome::AccountSignedOut {
            confirmed: false,
            failed_hosts: Box::new([people::AccountHostFailure {
                name: name.as_slice().into(),
                why: people::AccountHostWhy::NotInContact,
            }]),
        },
        at: Wall::EPOCH,
    }));
    let expected = size_of::<people::AccountHostFailure>() + name.len();
    assert_eq!(crate::record_bytes(&row), Some(u64::try_from(expected).expect("bounded owned bytes")));
}

pub(crate) fn brief_plan(
    env: &Env<crate::Limits>,
    task: u64,
    requester: jig_domain_contract::ops::Party,
    root: u64,
    core: Box<[parts::Claim]>,
) -> parts::Preparation {
    parts::Preparation {
        task,
        project: 1,
        requester,
        root,
        attempt: 1,
        executor: jig_domain_contract::ops::Executor::Agent { charter: 1 },
        workspace_policy: None,
        write_verdict: jig_domain_contract::effects::Answer::Wait,
        spec: jig_domain_contract::ops::Spec {
            job: None,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
            asks: false,
        },
        saved: Box::new([]),
        documents: Box::new([]),
        slots: env.limits.brief.sections.checked_sub(u32::try_from(core.len()).unwrap()).unwrap(),
        core,
        budget: env.limits.brief.brief_bytes,
    }
}

fn keep_run_workspace(
    domain: &mut Domain,
    task: u64,
    part: Token,
    names: Box<[temper_engine_domain_forge::Name]>,
) -> parts::PartRef {
    let workspace = temper_engine_domain_procedures::workspace::RunWorkspace {
        size: 0,
        workstream: task,
        workspace: crate::ForgeWorkspace::default(),
        names,
        writes: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    };
    let plan = crate::route::forge_route::WorkspacePlan::required(workspace);
    domain.run_workspaces.insert((task, part), plan).unwrap();
    parts::PartRef { connector: domain.config.forge_connector, part, size: 0 }
}

fn agent_assignment(attempt: u64) -> core::Assignment {
    let mut fixture = held_assignment();
    fixture.run.policy.model.dialect = 3;
    core::Assignment {
        task: fixture.task,
        attempt,
        conversation: fixture.conversation,
        live: core::LiveAsk::NONE,
        charter: fixture.charter,
        run: fixture.run,
        messages: Box::new([]),
        transcript: Box::new([]),
        answered: Box::new([]),
        grants: Box::new([]),
        parts: Box::new([]),
        brief: Box::new([]),
    }
}

fn agent_claim(
    assignment: core::Assignment,
    workspace: Box<[parts::PartRef]>,
    unrendered: Box<[(core::CallKey, core::CallPart)]>,
) -> core::Claimed {
    core::Claimed {
        task: assignment.task,
        attempt: assignment.attempt,
        project: 1,
        workspace,
        requester: jig_domain_tasks::Party::Person(1),
        in_work: false,
        run: core::ClaimedRun::Agent {
            version: jig_domain_fleet::Version { charter: assignment.charter, revision: assignment.run.revision },
            assignment: Box::new(assignment),
            saved: Box::new([]),
            settled_parts: Box::new([]),
            unrendered,
            kinds: jig_domain_fleet::Kinds::Workers,
        },
    }
}

fn claim_requests(claim: core::Claimed) -> Queue<core::Request> {
    let mut requests = Queue::with_capacity(1);
    requests
        .push(core::Request::Held(core::engine::Peer::Hosting(core::engine::host::Assemble::Claimed(Box::new(claim)))));
    requests
}

#[test]
fn confinement_uses_the_claims_project_even_for_a_delegate() {
    use temper_engine_domain_forge::settings::{Asked, Edit, Kind, SizedValue, Value};

    for (project, confined) in [(1, true), (2, false), (0, false)] {
        let (mut domain, env) = resume_fixture::root();
        let edit = Asked {
            kind: Kind::RunConfinement.number(),
            scope: 0,
            number: 1,
            edit: Edit::Set(SizedValue { value: Value::RunConfinement([1].into()), size: 8 }),
        };
        let forge_env = crate::translate::environment_forge(&env);
        domain.forge.keep_settings(&forge_env, 2, None, &[edit], &mut Queue::uncapped());

        let mut claim = agent_claim(agent_assignment(1), Box::new([]), Box::new([]));
        claim.project = project;
        claim.requester = jig_domain_tasks::Party::Task(57);
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        route_requests_for_test(&mut domain, &env, &mut decision, claim_requests(claim));
        accept_step(&mut domain, &env, decision);
        let assignment = prepared_assignment(&mut domain, &env.limits.journal);
        assert_eq!(crate::link::assignment(&mut domain, *assignment).0.confined, confined, "project {project}");
    }
}

#[test]
fn a_restored_conversation_keeps_its_run_identity_on_a_later_attempt() {
    use core::engine::host::{Assembled, Channel, Down};

    let (mut store, env) = resume::restored_start_store();
    resume::stored_deployment(&mut store).id = [3; 16];
    let mut config = resume_fixture::config(7);
    config.core.deployment = [9; 16];
    let mut domain = Domain::new(config, &env.limits).unwrap();
    crate::step(&mut domain, &env, crate::Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());

    let channel = Token::new(8);
    for attempt in [29, 31] {
        let mut prepared = agent_assignment(attempt);
        prepared.task = 17;
        prepared.conversation = 29;
        let claim = agent_claim(prepared, Box::new([]), Box::new([]));
        let Assembled::Run { assignment, .. } = crate::assemble::assemble(&mut domain, claim) else {
            panic!("a prepared run")
        };
        let mut requests = Queue::uncapped();
        requests.push(core::Request::Held(core::engine::Peer::Host(Channel(channel), Down::Assign(assignment))));
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        route_requests_for_test(&mut domain, &env, &mut decision, requests);
        accept_step(&mut domain, &env, decision);
        let delivered = step_start_fixture::settle(&mut domain, &env);
        let [
            crate::Request::Worker(crate::WorkerRequest::Deliver(Delivery::Assigned {
                channel: to, assignment, ..
            })),
        ] = delivered.as_ref()
        else {
            panic!("one assignment reaches the worker: {delivered:?}")
        };
        assert_eq!((*to, assignment.task, assignment.attempt, assignment.conversation), (channel, 17, attempt, 29));
        assert_eq!(
            assignment.identity,
            [252, 129, 193, 120, 217, 168, 14, 238, 123, 174, 89, 65, 38, 144, 139, 54],
            "attempt {attempt} keeps the stored deployment and first attempt in its identity",
        );
    }
}

#[test]
fn an_emitted_assignment_pairs_routes_with_the_carried_models_and_their_own_accounts() {
    use crate::charter_fit::{ContextRoute, ContextRoutes, EndpointRef, EndpointSize};
    use core::engine::host::{Assembled, Channel, Down};
    use jig_domain_link::{Form, Grant, Scheme, SourceName};

    let (mut store, env) = resume::restored_start_store();
    let mut config = resume_fixture::config(7);
    let responses = EndpointRef { number: 17, dialect: 3 };
    let claude = EndpointRef { number: 24, dialect: 2 };
    config.charter_bindings.endpoints = Box::new([
        EndpointSize { number: responses.number, dialect: responses.dialect, name_bytes: 8 },
        EndpointSize { number: claude.number, dialect: claude.dialect, name_bytes: 8 },
        EndpointSize { number: responses.number, dialect: 2, name_bytes: 8 },
    ]);
    config.charter_bindings.context_routes =
        ContextRoutes { openai_responses: Some(responses), claude_code: Some(claude) };
    let mut domain = Domain::new(config, &env.limits).unwrap();
    crate::step(&mut domain, &env, crate::Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());

    let mut prepared = agent_assignment(1);
    let mut terra = prepared.run.policy.model.clone();
    terra.endpoint = responses.number;
    terra.dialect = responses.dialect;
    terra.name = b"gpt-6.1-terra".as_slice().into();
    let sonnet = core::Model {
        endpoint: claude.number,
        dialect: claude.dialect,
        name: b"claude-sonnet-5-5".as_slice().into(),
        ..terra.clone()
    };
    let other_dialect = core::Model { dialect: 2, ..terra.clone() };
    prepared.run.policy.model = terra.clone();
    prepared.run.policy.alternatives = Box::new([
        sonnet.clone(), // Eligible, but omitted.
        terra.clone(),  // On the program account, not the bearer account.
        sonnet,
        other_dialect,
        terra.clone(), // Key account.
        terra.clone(), // No grant for this account.
        terra,
    ]);
    prepared.run.carried_models = core::CarriedModels::Named { omitted: 1, more: true };
    prepared.run.sources = Box::new([Some(8), Some(9), Some(9), Some(9), Some(8), Some(10), Some(11), Some(8)]);
    let bearer = Grant {
        account: 8,
        generation: 1,
        form: Form::Credential(Scheme::Bearer),
        valid: skein_lib::Duration::from_secs(30),
    };
    prepared.grants = Box::new([
        bearer,
        Grant { account: 9, form: Form::Program(SourceName::new(b"test-source").unwrap()), ..bearer },
        Grant { account: 10, form: Form::Credential(Scheme::Key), ..bearer },
    ]);
    let claim = agent_claim(prepared, Box::new([]), Box::new([]));
    let Assembled::Run { assignment, .. } = crate::assemble::assemble(&mut domain, claim) else {
        panic!("a prepared run")
    };
    let channel = Token::new(8);
    let mut requests = Queue::uncapped();
    requests.push(core::Request::Held(core::engine::Peer::Host(Channel(channel), Down::Assign(assignment))));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    route_requests_for_test(&mut domain, &env, &mut decision, requests);
    accept_step(&mut domain, &env, decision);
    let delivered = step_start_fixture::settle(&mut domain, &env);
    let [crate::Request::Worker(crate::WorkerRequest::Deliver(Delivery::Assigned { channel: to, fitted, .. }))] =
        delivered.as_ref()
    else {
        panic!("one assignment reaches the worker: {delivered:?}")
    };
    assert_eq!(*to, channel);
    let charter = &fitted.charter;
    let numeric = |llm: &smith_domain_run::charter::Llm| (llm.endpoint.0, llm.dialect, llm.account);
    assert_eq!(numeric(&charter.llm), (17, 3, Some(8)));
    assert_eq!(fitted.routes.main(), Some(ContextRoute::OpenAiResponses));
    let expected = [
        ((17, 3, Some(9)), None),
        ((24, 2, Some(9)), Some(ContextRoute::ClaudeCode)),
        ((17, 2, Some(8)), None),
        ((17, 3, Some(10)), None),
        ((17, 3, Some(11)), None),
        ((17, 3, Some(8)), Some(ContextRoute::OpenAiResponses)),
    ];
    assert_eq!(charter.models.len(), expected.len());
    for (index, (llm, expected)) in charter.models.iter().zip(expected).enumerate() {
        assert_eq!((numeric(llm), fitted.routes.carried(index)), expected, "carried model {index}");
        assert_eq!(llm.context_reference, None);
    }
    assert_eq!(fitted.routes.carried_count(), 2);
    assert_eq!(charter.llm.context_reference, None);
}

#[test]
fn a_conversations_prepared_text_ask_reaches_its_assignment() {
    let (mut domain, env) = resume_fixture::root();
    let mut assignment = agent_assignment(1);
    let task = assignment.task;
    let workspace = keep_run_workspace(&mut domain, task, Token::new(5), Box::new([]));
    assignment.live.text = true;
    assignment.parts = Box::new([jig_domain_link::KeptPart {
        attempt: 1,
        turn: 2,
        thread: 0,
        call: 0,
        kind: jig_domain_link::PartKind::Answer,
        body: b"parts".as_slice().into(),
    }]);
    let claim = agent_claim(assignment, Box::new([workspace]), Box::new([]));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    route_requests_for_test(&mut domain, &env, &mut decision, claim_requests(claim));
    accept_step(&mut domain, &env, decision);
    let assignment = prepared_assignment(&mut domain, &env.limits.journal);
    assert!(assignment.live.text);
    assert!(!assignment.live.reasoning);
    assert!(!assignment.live.input);
    assert_eq!(assignment.parts.len(), 1);
    let fitted = &domain.assignment_parts.get(&task).expect("prepared charter").fitted;
    assert_eq!(domain.held_bytes(), fitted.owned_bytes() + 5, "prepared parts hold transcript room");
}

#[test]
fn a_replacement_assignment_carries_settled_and_unrendered_calls_once() {
    let (mut domain, _) = resume_fixture::root();
    let mut assignment = agent_assignment(2);
    let task = assignment.task;
    let rendered = crate::CallKey { task, attempt: 1, completion: 2, position: 1 };
    let unrendered = crate::CallKey { position: 0, ..rendered };
    let call = core::SettledCall {
        serial: 1,
        tool: b"unavailable".as_slice().into(),
        answer: core::SettledAnswer::Host { error: true, body: b"kept host answer".as_slice().into() },
    };
    let pending = core::CallPart::Sent { message: 7, deferred: false, passed: None, subject: None };
    let core = test_access::core_mut(&mut domain.engine);
    core.calls.seed_decision(rendered, core::CallPart::Unavailable);
    core.calls.seed_decision(unrendered, pending.clone());
    core.calls.seed_settled(rendered, call.clone());
    assignment.answered = core.settled_calls(task, assignment.attempt);
    let mut claim = agent_claim(assignment, Box::new([]), Box::new([(unrendered, pending)]));
    let core::ClaimedRun::Agent { settled_parts, .. } = &mut claim.run else { panic!("agent claim") };
    *settled_parts = Box::new([(rendered, core::CallPart::Unavailable)]);
    let core::engine::host::Assembled::Run { assignment, .. } = crate::assemble::assemble(&mut domain, claim) else {
        panic!("the replacement agent starts");
    };
    let (assignment, _) = crate::link::assignment(&mut domain, *assignment);
    assert_eq!(
        assignment.answered.as_ref(),
        &[
            crate::CallRecord {
                key: unrendered,
                answer: crate::CallAnswer::Sent { message: 7, deferred: false, passed: None, subject: None },
                settled: None
            },
            crate::CallRecord { key: rendered, answer: crate::CallAnswer::Unavailable, settled: Some(call.clone()) },
        ]
    );
    assert_eq!(assignment.settled.as_ref(), &[core::Settled { key: rendered, call }]);
}

#[test]
fn a_refused_settlement_returns_a_busy_error_to_its_host() {
    use core::engine::host::{Channel, Down, Hosting};
    use skein_lib::ReplyTo;
    let (mut domain, env) = resume_fixture::root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let to = Token::new(11);
    let address = b"returned opaque address".as_slice();
    let mut requests = Queue::uncapped();
    requests.push(core::Request::Now(core::engine::Peer::Hosting(core::engine::host::Assemble::Refused {
        to: ReplyTo::new(to),
        key: core::CallKey { task: 3, attempt: 9, completion: 1, position: 0 },
        name: address.into(),
        tool: b"read".as_slice().into(),
        admission: None,
    })));
    route_requests_for_test(&mut domain, &env, &mut decision, requests);
    accept_step(&mut domain, &env, decision);
    let mut out = Queue::uncapped();
    crate::decision::resume(&mut domain.journal, &mut out);
    let Some(Output::Deliver(Delivery::Hosting(hosting))) = out.pop() else { panic!("a held retryable answer") };
    let Hosting::Answered { to: right, answer } = *hosting else { panic!("refusal reply") };
    assert_eq!(right.into_token(), to);
    let delivery = crate::link::delivery(
        &mut domain,
        &env,
        Channel(Token::new(7)),
        Down::Relayed {
            run: Token::new(3),
            attempt: Token::new(9),
            call: address.into(),
            answer,
            source: core::engine::host::RelaySource::Owned { revision: None },
        },
    );
    assert_eq!(
        delivery,
        Delivery::Host(Box::new(crate::HostDelivery::Answer {
            channel: Token::new(7),
            task: 3,
            attempt: 9,
            name: address.into(),
            call: jig_domain_core::SettledCall {
                serial: 0,
                tool: b"read".as_slice().into(),
                answer: jig_domain_core::SettledAnswer::Host { error: true, body: b"busy".as_slice().into() },
            },
        }))
    );
}

#[test]
fn zero_watermark_refuses_startup_and_the_default_saturates() {
    let mut limits = resume_fixture::limits();
    limits.watermark = 0;
    assert!(!crate::valid(&limits));
    let journal = crate::JournalLimits { commits: u32::MAX, ..limits.journal };
    assert_eq!(crate::default_watermark(&journal), u32::MAX);
}

/// A figure the root cannot start with is refused by `valid`, never by a panic: a transcript budget of no bytes,
/// and child limits whose products overflow.
#[test]
fn limits_the_root_cannot_start_with_are_refused_and_their_edge_is_valid() {
    type Change = fn(&mut crate::Limits);
    let rows: [(&str, Change, bool); 5] = [
        ("no transcript bytes", |limits| limits.transcript_memory = 0, false),
        ("one transcript byte", |limits| limits.transcript_memory = 1, true),
        ("tasks at the largest count", |limits| limits.tasks.tasks = u32::MAX, false),
        (
            "workers and slots at the largest count",
            |limits| {
                limits.fleet.workers = u32::MAX;
                limits.fleet.slots = u32::MAX;
            },
            false,
        ),
        ("the fixture's own limits", |_| {}, true),
    ];
    for (name, change, valid) in rows {
        let mut limits = resume_fixture::limits();
        change(&mut limits);
        assert_eq!(crate::valid(&limits), valid, "{name}");
    }
}

#[test]
fn bulk_task_drops_cross_the_journal_without_replacing_record_erases() {
    use jig_domain_core as core;
    let (mut domain, env) = resume_fixture::root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let erased = [
        core::Key::Tasks(jig_domain_tasks::Key::Ended(7)),
        core::Key::Core(core::CoreKey::EscalationDecision { task: 7, revision: 2 }),
        core::Key::Core(core::CoreKey::ProposalDecision {
            proposer: jig_domain_people::Proposer::Party(3),
            proposal: 9,
        }),
    ];
    let mut requests = Queue::uncapped();
    requests.push(core::Request::Write(core::Write::DropTranscript { task: 7 }));
    requests.push(core::Request::Write(core::Write::DropHistory { task: 7 }));
    for key in &erased {
        requests.push(core::Request::Write(core::Write::Erase(key.clone())));
    }
    route_requests_for_test(&mut domain, &env, &mut decision, requests);
    accept_test_decision(&mut domain, &env.limits.journal, decision, true);
    let Some(Output::Commit { writes, .. }) = crate::decision::commit(&mut domain.journal, &env.limits.journal) else {
        panic!("the erasure reaches the store through its journal commit");
    };
    assert!(writes.contains(&Write::DropTranscript { task: 7 }));
    assert!(writes.contains(&Write::DropHistory { task: 7 }));
    assert_eq!(crate::store::owned_bytes(&Write::DropHistory { task: 7 }), Some(8));
    assert_eq!(crate::store::owned_bytes(&Write::DropTranscript { task: 7 }), Some(8));
    for key in erased {
        assert!(writes.contains(&Write::Erase(Key::Core(key))));
    }
    assert_ne!(
        Write::DropTranscript { task: 7 }.key(),
        Key::Core(core::Key::Core(core::CoreKey::Turn { task: 7, attempt: 1, turn: 1 }))
    );
}

pub(crate) mod room_checks;

mod see;

mod worker_pause;

/// Make a child event for tests that are exercising the root after its release barrier.
fn released(delivery: Delivery) -> crate::Released {
    let crate::Request::ToChild(released) = crate::boundary::delivery_output(delivery) else {
        panic!("child continuation");
    };
    released
}

pub(super) fn worker_hello(hosting: Box<[jig_domain_link::Hosting]>) -> jig_domain_link::Hello {
    jig_domain_link::Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        jobs: Box::new([]),
        bounds: jig_test_profile::fixtures::bounds(),
        stop_bound: skein_lib::Duration::ZERO,
        slots: 1,
        workstreams: Box::new([]),
        hosting,
    }
}

// The journal holds the assembled claim until commit; these assembly tests
// stop at the hand-off, without a worker to place it on.
fn prepared_assignment(domain: &mut Domain, limits: &crate::JournalLimits) -> Box<core::Assignment> {
    while let Some(Output::Commit { number, .. }) = crate::decision::commit(&mut domain.journal, limits) {
        crate::decision::committed(&mut domain.journal, number);
    }
    let mut out = Queue::uncapped();
    loop {
        crate::decision::resume(&mut domain.journal, &mut out);
        let item = out.pop().expect("a prepared assignment in the journal");
        if let Output::Deliver(Delivery::Hosting(hosting)) = item
            && let core::engine::host::Hosting::Assembled(core::engine::host::Assembled::Run { assignment, .. }) =
                *hosting
        {
            return assignment;
        }
    }
}

/// Restore a replacement people child; with no output queue, discard each row's requests.
pub(crate) fn restore_people(
    domain: &mut Domain,
    env: &Env<crate::Limits>,
    records: impl IntoIterator<Item = jig_domain_people::Stored>,
    mut out: Option<&mut Queue<jig_domain_people::Request>>,
) {
    use jig_domain_people as people;
    let env = env.with(env.limits.people);
    let child = &mut test_access::core_mut(&mut domain.engine).people;
    *child = people::Domain::new(&env.limits, Box::new([]), 1, Box::new([]));
    child.start_restore(env.wall);
    for record in records {
        let event = people::Event::Restore { record };
        if let Some(out) = out.as_deref_mut() {
            people::step(child, &env, event, out);
        } else {
            people::step(child, &env, event, &mut Queue::uncapped());
        }
    }
    assert!(child.start_link());
    child.start_sweep();
    assert!(child.start_complete(&env));
}

pub(crate) fn place_run_proof(domain: &mut Domain, task: u64, worker: Option<u32>, attempt: u64, placement: Token) {
    if let Some(row) = test_access::core(&domain.engine).tasks.task(task) {
        let facts = crate::link::Run {
            channel: None,
            attempt,
            project: row.project,
            requester: row.requester,
            executor: row.executor(),
            contract: row.contract.clone(),
        };
        crate::link::keep_run(domain, task, facts);
    }
    place_core_run_proof(domain, task, worker, attempt, placement);
}

/// Place only the engine's proof when the root receives its facts through the host port.
pub(crate) fn place_core_run_proof(
    domain: &mut Domain,
    task: u64,
    worker: Option<u32>,
    attempt: u64,
    placement: Token,
) {
    let proof = core::RunProof {
        kept_part: 0,
        output: None,
        worker,
        charter: None,
        task,
        attempt,
        conversation: 1,
        endpoint: None,
        credentials: Box::new([]),
        accounts: Box::new([]),
        placement: Some(placement),
        account_failure: None,
        account_terminal: false,
        window: None,
        crossed: false,
        host: jig_domain_fleet::HostKind::Worker,
        offered: None,
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        turn: None,
        terminal: None,
    };
    test_access::core_mut(&mut domain.engine).runs.seed_proof(task, proof);
}

/// A fixture that writes directly to the tasks child bypasses the connector port.
/// Supply the live procedure facts (and the fences of callbacks it will invoke).
pub(crate) fn fixture_procedures(domain: &mut Domain) {
    for row in test_access::core(&domain.engine).tasks.view_tasks() {
        fixture_procedure(domain, row.number);
    }
}

pub(crate) fn fixture_procedure(domain: &mut Domain, task: u64) {
    temper_engine_step_kit::task_rows::tell_procedure(
        &mut domain.forge,
        &test_access::core(&domain.engine).tasks,
        domain.config.forge_connector,
        task,
    );
}

mod internal_drive {
    use jig_domain_core::{
        self as core, Engine, Limits,
        test_access::{self, CoreEvent},
    };
    use skein_lib::{Env, Queue};

    pub(super) fn task(engine: &mut Engine, env: &Env<Limits>, event: jig_domain_tasks::Event) -> Queue<core::Request> {
        let mut out = Queue::uncapped();
        test_access::step_core(engine, env, CoreEvent::Tasks(event), &mut out);
        out
    }

    pub(super) fn fleet(
        engine: &mut Engine,
        env: &Env<Limits>,
        event: jig_domain_fleet::Event,
    ) -> Queue<core::Request> {
        let mut out = Queue::uncapped();
        test_access::step_core(engine, env, CoreEvent::Fleet(event), &mut out);
        out
    }
}

/// Adapt a synthetic task operation to the connector port when it carries that operation.
#[expect(clippy::wildcard_enum_match_arm, reason = "only fixture inputs with a named drive are accepted")]
pub(crate) fn drive_task(
    domain: &mut Domain,
    env: &Env<crate::Limits>,
    event: jig_domain_tasks::Event,
) -> Queue<core::Request> {
    use jig_domain_contract::{Connector, Up, procedures, resources};
    use jig_domain_tasks::Event;
    let up = match event {
        Event::HoldTask { task, why } => Up::Resources(resources::Up::Hold { fence: None, task, why, source: None }),
        Event::HoldFrom { task, why, source } => {
            Up::Resources(resources::Up::Hold { fence: None, task, why, source: Some(source) })
        }
        Event::Release { reply_to, by, operation } => Up::Procedures(procedures::Up::Control {
            reply: reply_to,
            by,
            control: procedures::Control::Release(operation),
        }),
        Event::Cancel { reply_to, by, operation } => Up::Procedures(procedures::Up::Control {
            reply: reply_to,
            by,
            control: procedures::Control::Cancel(operation),
        }),
        Event::Make { reads_project, maker, places, reply_to, creator, batch } => {
            Up::Procedures(procedures::Up::Make { reply: Some(reply_to), reads_project, maker, places, creator, batch })
        }
        internal @ (Event::PreparationWaiting { .. }
        | Event::EffectsSettled { .. }
        | Event::Settled { .. }
        | Event::Procedure { .. }
        | Event::Amend { .. }) => {
            return internal_drive::task(&mut domain.engine, &crate::limits::environment_core(env), internal);
        }
        unsupported => panic!("no test drive for {unsupported:?}"),
    };
    crate::engine::step(&mut domain.engine, env, core::Event::Connector(Connector(domain.config.forge_connector), up))
}

pub(crate) fn queue_task(domain: &mut Domain, event: jig_domain_tasks::Event) {
    let slot = domain.fixture_tasks.insert(Some(event)).expect("fixture task slot");
    domain.work.push(crate::Work::FixtureTask(slot.token()));
}

pub(crate) fn take_task(domain: &mut Domain, slot: Token) -> jig_domain_tasks::Event {
    let id = skein_lib::Id::from_token(slot);
    let event = domain.fixture_tasks.get_mut(id).expect("queued fixture slot").take().expect("queued fixture event");
    domain.fixture_tasks.retire(id);
    event
}

pub(crate) fn step_tasks_for_test(
    domain: &mut Domain,
    env: &Env<crate::Limits>,
    event: jig_domain_tasks::Event,
) -> Queue<core::Request> {
    let makings = crate::route::forge_route::waiting_makings(domain, env);
    let out = drive_task(domain, env, event);
    crate::route::forge_route::retry_makings(domain, makings);
    out
}

fn drive_fleet(domain: &mut Domain, env: &Env<crate::Limits>, event: jig_domain_fleet::Event) -> Queue<core::Request> {
    internal_drive::fleet(&mut domain.engine, &crate::limits::environment_core(env), event)
}

enum HostCallbacks {
    Turn,
    Terminal,
    TurnAndTerminal,
}

/// Release the host port's continuations after their fixture decision is durable.
/// Use a separate journal so a callback can already be in the door while the
/// root's admission checks run against their own backlog.
fn released_fleet_callbacks(
    domain: &mut Domain,
    env: &Env<crate::Limits>,
    callbacks: HostCallbacks,
) -> Queue<crate::Event> {
    let outputs = budget::host_callbacks(domain, env, callbacks);
    let mut journal = skein_lib::Journal::uncapped(1, 0);
    let mut decision = journal.decide();
    decision.push_write(turn(1, 1));
    let count = outputs.len();
    let mut expected = Queue::with_capacity(count);
    for resume in outputs.into_boxed() {
        expected.push(resume);
        decision.push_held(Delivery::Resume(crate::StartResume::Core(resume)));
    }
    journal.accept(decision);
    let commit = journal.commit().expect("callback decision issues one commit");
    let mut durable = Queue::with_capacity(1);
    assert_eq!(journal.release(&mut durable), skein_lib::Released::None, "no callback before durability");
    assert!(durable.is_empty());
    journal.committed(commit.number);
    let mut events = Queue::with_capacity(count);
    for expected in expected.into_boxed() {
        assert_eq!(journal.release(&mut durable), skein_lib::Released::Some);
        let delivery = durable.pop().expect("one durable fleet callback");
        let Delivery::Resume(crate::StartResume::Core(resume)) = delivery else { panic!("a core continuation") };
        assert_eq!(resume, expected, "the callback keeps its place");
        events.push(crate::Event::Released(released(Delivery::Resume(crate::StartResume::Core(resume)))));
    }
    assert_eq!(journal.release(&mut durable), skein_lib::Released::None, "callbacks release once");
    events
}

pub(crate) use crate::route::route_engine_requests as route_requests_for_test;
