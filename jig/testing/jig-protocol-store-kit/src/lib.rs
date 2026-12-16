//! Domain fixtures shared by the store and records tests (protocol/store/crates.md, 4.2).
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::boxed::Box;
use jig_domain_contract::ops::{Amending, Batch, MessageKind, Op, Proposed};
use jig_domain_core_vocabulary as core;
use jig_domain_people as people;

pub const KEY_LIMIT: u32 = 1024;
/// Small notes bounds shared by codec round trips.
pub const NOTES_LIMITS: jig_domain_notes::Limits = jig_domain_notes::Limits {
    scopes: 2,
    entries_per_scope: 2,
    party_entries: 2,
    party_bytes: 32,
    pattern_bytes: 16,
    description_bytes: 32,
    body_bytes: 64,
    references: 2,
    load_rows: 2,
    lines: 2,
    recalled: 2,
};
#[must_use]
pub fn note_entry() -> jig_domain_notes::Entry {
    let mut references = skein_lib::List::with_capacity(NOTES_LIMITS.references);
    references.push(21).expect("two references fit");
    references.push(34).expect("two references fit");
    jig_domain_notes::Entry {
        name: 17,
        scope: jig_domain_notes::Scope::Goal { project: 3, goal: 21 },
        description: Box::from(b"an entry".as_slice()),
        body: Box::from(b"its body".as_slice()),
        references,
        author: jig_domain_notes::Author::Task { task: 21, attempt: 2 },
        revision: 4,
        changed: skein_lib::Wall::from_nanos(u64::MAX),
    }
}
#[must_use]
pub fn note_line() -> jig_domain_notes::Line {
    use jig_domain_notes::{Last, Pattern, Scope};
    jig_domain_notes::Line {
        scope: Scope::Resources {
            project: 3,
            connector: 2,
            pattern: Pattern {
                segments: Box::new([Box::from(b"a".as_slice()), Box::from(b"\0b".as_slice())]),
                last: Last::Open(Box::from(b"c".as_slice())),
            },
        },
        name: 17,
        description: Box::from(b"a resource".as_slice()),
        revision: 4,
    }
}

pub const TASKS_LIMITS: jig_domain_tasks::Limits = jig_domain_tasks::Limits {
    charter_parts: 8,
    placed_holds: 1,
    project_placed_holds: 1,
    party_placed_holds: 1,
    exemptions: 1,
    circle: 8,
    tasks: 2,
    funders: 2,
    project_tasks: 2,
    project_goals: 8,
    tree_tasks: 2,
    depth: 2,
    delegates: 2,
    references: 2,
    subscriptions: 2,
    batch: 2,
    batch_bytes: 131_072,
    dependencies: 2,
    holdings: 2,
    hold_kinds: 2,
    resource_reports: 2,
    pools: 2,
    hold_segments: 2,
    hold_bytes: 16,
    grace: skein_lib::Duration::from_secs(600),
    hold_wait: skein_lib::Duration::from_nanos(1),
    hold_waiters: 2,
    inputs: 2,
    spec_bytes: 32,
    parameters: 3,
    result_bytes: 32,
    run_inbox: 2,
    inbox_messages: 2,
    inbox_bytes: 32,
    message_bytes: 16,
    person_stall: skein_lib::Duration::from_nanos(1),
    proposal_stall: skein_lib::Duration::from_nanos(1),
    escalation_stall: skein_lib::Duration::from_nanos(1),
    saved_resources: 2,
    contract_choices: 2,
    charters: 2,
    charter_documents: 2,
    authority_grants: 2,
    authority_segments: 2,
    authority_bytes: 32,
    executor_kinds: 3,
    retries: jig_domain_tasks::Retries {
        transient: TASK_RETRY,
        permanent: TASK_RETRY,
        run: TASK_RETRY,
        agent: TASK_RETRY,
        lost: TASK_RETRY,
        invalid: TASK_RETRY,
        infrastructure: TASK_RETRY,
    },
    facts: 2,
    room_refusals: 2,
};
const TASK_RETRY: jig_domain_tasks::Retry = jig_domain_tasks::Retry {
    retries: 1,
    base: skein_lib::Duration::from_nanos(1),
    max: skein_lib::Duration::from_nanos(2),
};
#[must_use]
pub fn task_funding() -> jig_domain_tasks::FundingRecord {
    use jig_domain_tasks::{Funder, FundingRecord, Numbers, PeriodTimes};
    FundingRecord {
        period: Some(PeriodTimes {
            began: skein_lib::Wall::from_nanos(11),
            next: Some(skein_lib::Wall::from_nanos(29)),
        }),
        funder: Funder::Period { project: 3, period: 5 },
        parent: None,
        numbers: Numbers { budget: 100, spent: 7, spent_below: 13, reserved: 20 },
        made: 6,
        closed: false,
    }
}
#[must_use]
pub fn task_name() -> jig_domain_tasks::Name {
    jig_domain_tasks::Name { connector: 2, path: Box::new([Box::from(b"a\0".as_slice()), Box::from(b"b".as_slice())]) }
}
#[must_use]
pub fn task_writer() -> jig_domain_tasks::WriterSlot {
    jig_domain_tasks::WriterSlot {
        number: 9,
        resource: task_name(),
        writer: jig_domain_tasks::Writer::Run { task: 17, attempt: 3 },
        lost: true,
    }
}
#[must_use]
pub fn task_authority() -> jig_domain_tasks::Authority {
    use jig_domain_tasks::{
        Authority, AuthorityExecutor, Budget, Delegation, Grant, Last, Models, Pattern, Scopes, Tools,
    };
    Authority {
        tools: Tools(u64::MAX),
        models: Models::ALL,
        grants: Box::new([
            Grant {
                connector: 2,
                kind: 3,
                pattern: Pattern {
                    segments: Box::new([Box::from(b"a".as_slice())]),
                    last: Last::Exact(Box::from(b"b".as_slice())),
                },
            },
            Grant {
                connector: 4,
                kind: 5,
                pattern: Pattern { segments: Box::new([]), last: Last::Open(Box::from(b"c".as_slice())) },
            },
        ]),
        delegation: Delegation {
            kinds: Box::new([
                AuthorityExecutor::Charter(11),
                AuthorityExecutor::Procedure(13),
                AuthorityExecutor::Role(17),
            ]),
            tasks: 19,
            depth: 23,
        },
        budget: Budget { spend: 29, deadline: Some(skein_lib::Wall::from_nanos(u64::MAX)) },
        notes: Scopes(7),
        note_resources: Box::new([]),
    }
}
#[must_use]
pub fn task_spec() -> jig_domain_tasks::Spec {
    use jig_domain_tasks::{Parameter, Spec};
    Spec {
        job: None,
        asks: false,
        words: Box::from(b"spec".as_slice()),
        parameters: Box::new([
            Parameter::Number { name: 1, value: u64::MAX },
            Parameter::Bytes { name: 2, value: Box::from(b"\0value".as_slice()) },
            Parameter::Resource { name: 3, connector: u16::MAX, resource: 5 },
        ]),
        inputs: Box::new([0, u64::MAX]),
    }
}
#[must_use]
pub fn task_contract() -> jig_domain_tasks::Contract {
    use jig_domain_tasks::{Contract, FieldRule, Verdict};
    Contract::Verdict {
        choices: Box::new([Verdict {
            code: 7,
            words: 16,
            followups: 3,
            fields: Box::new([FieldRule { name: Box::from(b"field".as_slice()), max: 11 }]),
        }]),
    }
}

#[must_use]
pub fn creation_spec() -> jig_domain_tasks::Spec {
    let mut spec = task_spec();
    spec.inputs = Box::new([]);
    spec
}
/// A full LLM choice: a main model with an effort, and sub-agents with and without one.
#[must_use]
pub fn task_llm() -> jig_domain_tasks::LlmChoice {
    use jig_domain_tasks::ModelEffort;
    jig_domain_tasks::LlmChoice {
        later: None,
        account: Some(u32::MAX),
        main: Some(ModelEffort { model: 63, effort: Some(u8::MAX), speed: None }),
        subagents: Some(Box::new([
            ModelEffort { model: 0, effort: None, speed: None },
            ModelEffort { model: 7, effort: Some(1), speed: None },
        ])),
    }
}
#[must_use]
pub fn task_creation(number: u64) -> jig_domain_tasks::New {
    use jig_domain_tasks::{Executor, Funder, Holding, New, Numbers};
    New {
        wake_mark: false,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        cadence: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        deadline: jig_domain_tasks::Deadline::Named,
        label: 7,
        flags: jig_domain_tasks::Flags::PLAIN,
        number,
        project: 3,
        executor: Executor::Agent { charter: 11 },
        llm: Some(task_llm()),
        spec: creation_spec(),
        contract: jig_domain_tasks::Contract::Report { words: TASKS_LIMITS.result_bytes },
        authority: task_authority(),
        numbers: Numbers { budget: 29, spent: 0, spent_below: 0, reserved: 0 },
        funder: Funder::Period { project: 3, period: 5 },
        dependencies: Box::new([17]),
        holdings: Box::new([
            Holding::Write { resource: task_name(), kind: 2, idle_bound: None },
            Holding::Slot { pool: task_name(), kind: 3 },
        ]),
        wake: task_wake(),
        recurring: None,
        tracked: Some(1),
    }
}
#[must_use]
pub fn task_template() -> jig_domain_tasks::RecurringTemplate {
    let mut first = task_creation(1);
    first.dependencies = Box::new([]);
    jig_domain_tasks::RecurringTemplate {
        key: 41,
        batch: Box::new([first]),
        overlap: jig_domain_tasks::RecurringOverlap::Wait,
    }
}
#[must_use]
pub fn task_phase() -> jig_domain_tasks::Phase {
    use jig_domain_tasks::{Active, Hold, HoldSource, Phase, Was};
    Phase::Held {
        was: Was::Active(Active::Running { attempt: 3 }),
        why: Hold::Uncertain { entry: 11 },
        source: Some(Box::new(HoldSource::Resource(task_name()))),
    }
}
#[must_use]
pub fn task_settings() -> jig_domain_tasks::Settings {
    jig_domain_tasks::Settings {
        wake_mark: false,
        name: None,
        tracked: Some(7),
        addressed: Some(jig_domain_tasks::PersonAddress::Role(19)),
        taken_by: Some(31),
        instructions: Some(Box::from(b"override".as_slice())),
        spec: creation_spec(),
        wake: task_wake(),
        dependencies: Box::new([17]),
        authority: task_authority(),
        llm: Some(task_llm()),
        effort_names: None,
    }
}
#[must_use]
pub fn task_amendment() -> jig_domain_tasks::Amendment {
    jig_domain_tasks::Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: Some(jig_domain_tasks::Tracking::Tracked { priority: 7 }),
        addressed: Some(jig_domain_tasks::AddressChange {
            revision: 7,
            address: jig_domain_tasks::PersonAddress::Person(31),
        }),
        instructions: Some(Box::from(b"new override".as_slice())),
        release: Some(11),
        spec: Some(creation_spec()),
        wake: Some(task_wake()),
        dependencies: Some(Box::new([17])),
        authority: Some(task_authority()),
        llm: Some(task_llm()),
        reason: Box::from(b"amend".as_slice()),
    }
}
#[must_use]
pub fn task_proposal() -> jig_domain_tasks::Proposal {
    use jig_domain_tasks::{Proposal, ProposalAction, ProposalHolder, ProposalKind, ProposalState};
    Proposal {
        number: 43,
        proposer: 17,
        project: 3,
        action: ProposalAction::Release { task: 17 },
        reason: Box::from(b"proposal".as_slice()),
        as_holder: true,
        state: ProposalState::Pending {
            holder: ProposalHolder::Policy { project: 3, kind: ProposalKind::Batch },
            since: skein_lib::Wall::from_nanos(47),
            holding: None,
        },
    }
}
#[must_use]
pub fn task_history() -> jig_domain_tasks::History {
    use jig_domain_tasks::{AmendmentHistory, Change, History, Party};
    let before = task_settings();
    let mut after = task_settings();
    after.instructions = Some(Box::from(b"new override".as_slice()));
    after.taken_by = None;
    after.addressed = Some(jig_domain_tasks::PersonAddress::Person(31));
    History {
        task: 17,
        revision: 3,
        by: Party::Deployment { project: 3 },
        change: Change::Amended,
        reason: Box::from(b"amendment".as_slice()),
        proposal: Some(Box::new(task_proposal())),
        at: skein_lib::Wall::from_nanos(53),
        amendment: Some(Box::new(AmendmentHistory { before, after })),
    }
}
#[must_use]
pub fn task_person_proposal() -> jig_domain_tasks::PersonProposal {
    let mut goal = task_creation(23);
    goal.funder = jig_domain_tasks::Funder::Pool { project: 3, person: 31, period: 5 };
    goal.dependencies = Box::new([]);
    jig_domain_tasks::PersonProposal {
        number: 43,
        proposer: 31,
        project: 3,
        action: jig_domain_tasks::PersonAction::Batch(Box::new([goal])),
        reason: Box::from(b"proposed batch".as_slice()),
        state: jig_domain_tasks::PersonProposalState::Pending { since: skein_lib::Wall::from_nanos(47) },
    }
}

#[must_use]
pub fn task_wake() -> jig_domain_tasks::WakePolicy {
    use jig_domain_tasks::{ResultsWake, WakePolicy, WakeRule};
    WakePolicy {
        words: WakeRule::Batch { count: 3, age: skein_lib::Duration::from_nanos(7) },
        notices: WakeRule::Immediate,
        news: WakeRule::Paced { span: skein_lib::Duration::from_nanos(11) },
        results: ResultsWake::Each,
        questions: true,
        answers: false,
        timers: true,
    }
}

pub const PEOPLE_LIMITS: people::Limits = people::Limits {
    operations: 2,
    batch: 2,
    people: 2,
    inbox_entries: 2,
    inbox_tasks: 2,
    inbox_recipients: 2,
    sign_ins: 2,
    projects: 2,
    holdings: 2,
    initial_owners: 2,
    requests: 2,
    room_refusals: 2,
    pending: 2,
    waiters: 2,
    program_hosts: 65,
    program_host_name_bytes: 32,
    act_grants: 2,
    identity_bytes: 32,
    words: 32,
    spec_bytes: 32,
    amendment_bytes: 512,
    sign_in_lifetime: skein_lib::Duration::from_nanos(1_000),
    request_retention: skein_lib::Duration::from_nanos(1_000),
    facts: 2,
};

#[must_use]
pub fn identity() -> people::Identity {
    people::Identity {
        key: people::IdentityKey { provider: 3, subject: Box::from(b"subject".as_slice()) },
        login: Box::from(b"login".as_slice()),
        name: Box::from(b"name".as_slice()),
    }
}

#[must_use]
pub fn people_pattern() -> people::Pattern {
    people::Pattern { segments: Box::new([Box::from(b"a".as_slice())]), last: people::Last::Open(Box::new([0, 255])) }
}

#[must_use]
pub fn people_authority() -> people::Authority {
    people::Authority {
        tools: 9,
        models: None,
        grants: Box::new([people::Grant { connector: 1, kind: 2, pattern: people_pattern() }]),
        delegation: people::Delegation {
            kinds: Box::new([people::Executor::Charter(3), people::Executor::Procedure(4), people::Executor::Role(5)]),
            tasks: 2,
            depth: 3,
        },
        spend: 17,
        deadline: Some(skein_lib::Wall::from_nanos(u64::MAX)),
        notes: 3,
        note_resources: Box::new([people::ResourceScope { connector: 1, pattern: people_pattern() }]),
    }
}

/// Configured models' names, in the configuration's order.
#[must_use]
pub fn model_names(names: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let mut result = skein_lib::List::with_capacity(u64::BITS);
    for name in names {
        result.push(Box::from(*name)).expect("at most one name per model bit");
    }
    result.into_boxed()
}

#[must_use]
pub fn configured_model_names(names: &[&[u8]]) -> Box<[jig_domain_core_vocabulary::settings::ModelName]> {
    let mut result = skein_lib::List::with_capacity(u64::BITS);
    for name in names {
        result
            .push(jig_domain_core_vocabulary::settings::ModelName { name: Box::from(*name), efforts: Box::new([]) })
            .expect("at most one name per model bit");
    }
    result.into_boxed()
}

#[must_use]
pub fn people_policy() -> people::PolicyValue {
    people::PolicyValue {
        ceiling: people_authority(),
        escalation_role: Some(0),
        templates: Box::new([
            people::TemplateOverride {
                template: 1,
                executor: Some(people::TemplateExecutor::Charter(1)),
                budget: Some(people::TemplateBudget::Amount(21)),
                deadline: Some(people::TemplateDeadline::None),
                priority: Some(5),
            },
            people::TemplateOverride {
                template: 2,
                executor: Some(people::TemplateExecutor::Chosen),
                budget: Some(people::TemplateBudget::AsAllowed { cap: Some(34) }),
                deadline: Some(people::TemplateDeadline::Span(skein_lib::Duration::from_secs(55))),
                priority: None,
            },
            people::TemplateOverride {
                template: 3,
                executor: None,
                budget: Some(people::TemplateBudget::Given),
                deadline: Some(people::TemplateDeadline::Given),
                priority: None,
            },
        ]),
        period_spend: 99,
        projections: Box::new([]),
        roles: Box::new([people::PolicyRole {
            number: 4,
            authority: people_authority(),
            period_spend: 33,
            requests: 2,
            decides: 3,
        }]),
        requirements: Box::new([people::Requirement {
            connector: 1,
            kind: 2,
            pattern: people_pattern(),
            judge: people::Judge { connector: 2, requirement: 3, parameters: 4 },
            guard: people::Guard::Observed { freshness: skein_lib::Duration::from_nanos(91) },
            must_be_guarded: true,
        }]),
        permissions: Box::new([people::PermissionRole { connector: 1, permission: 2, role: 4 }]),
    }
}

#[must_use]
pub fn people_amendment() -> people::Amendment {
    people::Amendment {
        tracked: Some(people::Tracking::Tracked { priority: 7 }),
        addressed: Some(people::AddressChange { revision: 7, address: people::PersonAddress::Role(4) }),
        instructions: Some(Box::new([0, 255])),
        spec: Some(people::Spec {
            asks: false,
            words: Box::new([1]),
            parameters: Box::new([
                people::Parameter::Number { name: 3, value: 8 },
                people::Parameter::Bytes { name: 4, value: Box::new([0]) },
                people::Parameter::Resource { name: 5, connector: 1, resource: 6 },
            ]),
            inputs: Box::new([8]),
        }),
        wake: Some(people::WakePolicy {
            words: people::WakeRule::Paced { span: skein_lib::Duration::from_nanos(101) },
            notices: people::WakeRule::Immediate,
            news: people::WakeRule::Batch { count: 2, age: skein_lib::Duration::from_nanos(99) },
            results: people::ResultsWake::LastOrFailure,
            questions: true,
            answers: false,
            timers: true,
        }),
        dependencies: Some(Box::new([9])),
        authority: Some(people_authority()),
        ..person_unchanged(&[2])
    }
}

#[must_use]
pub fn people_member() -> people::Member {
    people::Member {
        cadence: None,
        charter: None,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        llm: None,
        deadline: jig_domain_people::Deadline::Named,
        executor: people::TaskExecutor::Agent { charter: 3 },
        words: b"a task".as_slice().into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
        budget: people::Budget::Named,
        named: Box::new([]),
        contract: people::Contract::Report { words: 17 },
        authority: people_authority(),
        wake: Some(people::WakePolicy {
            words: people::WakeRule::Never,
            notices: people::WakeRule::Never,
            news: people::WakeRule::Never,
            results: people::ResultsWake::Never,
            questions: false,
            answers: false,
            timers: false,
        }),
        dependencies: Box::new([]),
        tracked: Some(3),
        label: 41,
        flags: people::Flags::PLAIN,
    }
}
fn people_propose() -> people::PartyIntent {
    jig_domain_people::PartyIntent::one(
        jig_domain_people::ApplicationScope::Project(1),
        Op::Propose {
            reason: Box::from(b"please fund it".as_slice()),
            proposed: Proposed::Batch(Batch::People(Box::new([people_member()]))),
            as_holder: false,
        },
    )
}

fn people_amend_proposal() -> people::PartyIntent {
    jig_domain_people::PartyIntent::one(
        jig_domain_people::ApplicationScope::Project(1),
        Op::Propose {
            reason: b"please amend".as_slice().into(),
            proposed: Proposed::Amend { task: 2, revision: 3, amendment: Box::new(people_amendment()) },
            as_holder: false,
        },
    )
}

#[expect(
    clippy::assigning_clones,
    clippy::too_many_lines,
    reason = "one fixture covers the retained operation layouts"
)]
#[must_use]
pub fn people_intents() -> Box<[people::PartyIntent]> {
    use people::Proposer;
    let [cancel_move, amend_release, message_stop] = people_compounds();
    let mut procedure = people_member();
    procedure.executor = people::TaskExecutor::Procedure { connector: 1, code: 1 };
    procedure.contract = people::Contract::Change { connector: 1, kind: 5, words: 17 };
    procedure.inputs = Box::new([2]);
    procedure.budget = people::Budget::AsAllowed { cap: Some(30) };
    procedure.dependencies = Box::new([people::Dependency::Batch(0), people::Dependency::Existing(2)]);
    procedure.named = procedure.authority.grants.clone();
    let mut person = people_member();
    person.executor = people::TaskExecutor::Person(people::PersonAddress::Role(2));
    Box::new([
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Create { batch: Batch::People(Box::new([people_member(), procedure])) },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Create { batch: Batch::People(Box::new([person])) },
        ),
        cancel_move,
        amend_release,
        message_stop,
        people_propose(),
        people_amend_proposal(),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Withdraw { proposal: 43 },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Own,
            Op::Seen { seen: people::Seen::Conversation { task: 2, through: 3 } },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Application { connector: 2, digest: [3; 32] },
        ),
        holds::edit_note(),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::MakeService { name: Box::new([2]), role: people::Role::Maintainer },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Own,
            Op::AccountSignIn { holder: people::AccountHolder::Own, provider: 2 },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Own,
            Op::AccountSignOut { holder: people::AccountHolder::Deployment, source: 3 },
        ),
        holds::adopt(),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Stop { task: 2, reason: b"Parking the task".as_slice().into() },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Cancel { task: 2, reason: Box::new([3]), grace: Some(skein_lib::Duration::from_secs(5)) },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Release { task: 2, revision: 3, again: Some(true) },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::TakePerson { task: 2 },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::HandBackPerson { task: 2 },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::AnswerPerson {
                task: 2,
                revision: 3,
                result: people::PersonResult::Approved { state: Box::new([2]), words: Some(Box::new([3])) },
            },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Move { task: 2, reason: Box::new([3]) },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::DecideProposal {
                proposer: Proposer::Party(2),
                proposal: 3,
                decision: people::ProposalDecision::Reject { reason: Box::new([4]) },
                running: None,
            },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Message { task: 2, words: Box::new([3]), kind: MessageKind::Words },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Message { task: 2, words: Box::new([4]), kind: MessageKind::Answer { question: 3 } },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::Amend {
                task: 2,
                revision: 3,
                change: Amending::People { amendment: Box::new(people_amendment()), release: Some(4) },
            },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::SetRoles {
                holdings: Box::new([people::Holding { person: 2, role: people::Role::Policy { role: 4 } }]),
            },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::ChangePolicy {
                change: people::PolicyChange::Role(people::PolicyRole {
                    number: 4,
                    authority: people_authority(),
                    period_spend: 5,
                    requests: 2,
                    decides: 3,
                }),
            },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::SetPool { person: 2, budget: 3 },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Project(1),
            Op::DecideEscalation {
                task: 2,
                revision: 3,
                decision: people::EscalationDecision::Reject { reason: Box::new([4]) },
            },
        ),
    ])
}

pub const CORE_LIMITS: core::Limits = core::Limits {
    retention: core::RetentionLimits {
        turns: skein_lib::Duration::from_secs(14 * 86_400),
        records: skein_lib::Duration::from_secs(30 * 86_400),
        summaries: skein_lib::Duration::from_secs(365 * 86_400),
    },
    waits: core::Figures {
        question: skein_lib::Duration::from_secs(2 * 3600),
        party: skein_lib::Duration::from_secs(8 * 3600),
        news: skein_lib::Duration::from_secs(24 * 3600),
        host: skein_lib::Duration::from_secs(2 * 3600),
        account: skein_lib::Duration::from_secs(2 * 3600),
        step: skein_lib::Duration::from_secs(30 * 60),
        room: skein_lib::Duration::from_secs(30 * 60),
        sign_off: skein_lib::Duration::from_secs(24 * 3600),
    },
    public: jig_domain_core_vocabulary::PublicIndexLimits::OFF,
    routes: 20_783,
    settings: core::settings::Limits {
        revisions: 4,
        versions: 8,
        history: 64,
        proposals: 4,
        alternatives: 16,
        permissions: 32,
    },
    templates: 8,
    fill_mark: 1000,
    documents: core::documents::DocumentLimits {
        grants: 2,
        executors: 3,
        implications: 0,
        roles: 2,
        segments: 2,
        rows: 32,
        card_bytes: 65_536,
        inbox_bytes: 1_048_576,
        text_bytes: 256,
        chips: 32,
        lines: 32,
        versions: core::documents::Versions { minimum: 1, maximum: 1 },
    },
    connectors: 2,
    resume_bytes: 256,
    run_bytes: 256,
    policy_bytes: 8192,
    escalation_reason_bytes: 128,
    load_slots: 2,
    load_bytes: 65_536,
    call_records: 2,
    call_answer_bytes: 256,
    tasks: TASKS_LIMITS,
    authority: core_authority_limits(),
    people: PEOPLE_LIMITS,
    fleet: core_fleet_limits(),
    brief: jig_domain_brief::Limits {
        briefs: 2,
        sections: 3,
        read_bytes: 256,
        brief_bytes: 384,
        gather: skein_lib::Duration::from_secs(30),
    },
    brief_parts: 2,
    brief_core_budgets: core::CoreBriefBudgets {
        tail: 128,
        task: 128,
        dependencies: 128,
        attempts: 128,
        plan: 128,
        notes: 64,
        preferences: 64,
        now: 64,
        holdings: 128,
    },
    accounts: jig_domain_accounts::Limits {
        accounts: 1,
        holder_accounts: 1,
        program_names: 12,
        program_hosts: 65,
        sources: 3,
        sign_ins: 1,
        credentials: 2,
        backoff_base: skein_lib::Duration::from_nanos(2_000_000_000),
        backoff_max: skein_lib::Duration::from_nanos(8_000_000_000),
        retry: skein_lib::Duration::from_nanos(30_000_000_000),
        move_deadline: skein_lib::Duration::from_secs(60),
        spent_attention: skein_lib::Duration::from_nanos(1_000_000_000),
        facts: 2,
    },
    views: jig_domain_views::Limits {
        runs: 2,
        watchers: 4,
        watchers_per_party: 8,
        subjects_per_change: 64,
        text_bytes: 64,
        facts: 8,
    },
    notes: NOTES_LIMITS,
};
const fn core_authority_limits() -> jig_domain_authority::Limits {
    jig_domain_authority::Limits {
        projects: 1,
        roles: 2,
        requirements: 1,
        facts: 2,
        grants: 1,
        executors: 2,
        segments: 1,
        segment_bytes: 32,
        implications: 0,
        batch: 1,
        accounts: 1,
        writes: 1,
    }
}

const fn core_fleet_limits() -> jig_domain_fleet::Limits {
    jig_domain_fleet::Limits {
        reads: 1,
        configured_workers: 64,
        worker_name_bytes: 32,
        workers: 1,
        program_sources: 12,
        source_detail_bytes: 4096,
        needs_bytes: 4096,
        engine_slots: 0,
        slots: 1,
        workstreams: 1,
        attempts: 2,
        grants: 8,
        calls: 1,
        call_name_bytes: 64,
        progress_bytes: 64,
        turns: 2,
        grace: skein_lib::Duration::from_nanos(5_000_000_000),
        restart_wait: skein_lib::Duration::from_millis(1_200_000),
        facts: 2,
        history: 2,
    }
}

mod record;
pub use record::{person_task_record, recurring_task_record, task_record, task_record_with_part, task_word};
pub mod calls;
pub mod holds;

pub mod core_rows;

pub mod people_outcomes;
pub const DEPLOYMENT: [u8; 16] = [7; 16];
/// The installation's identifier the fixtures' opens draw.
pub const INSTALLATION: [u8; 16] = [5; 16];

mod reads;
mod store;
pub use reads::{
    CHILD, GOAL, GRANDCHILD, activity_line, answer_line, attempt_row, delegate, ended_delegate, ended_of,
    escalation_decision, history_with_proposal, hold_row, ledger_period, notes_entry_in, notified_line,
    person_proposal, proposal_decision, question_line, read, terminal, update, with_hold, with_links,
    with_proposal_rows, with_question_lines,
};
/// An amendment retaining every field, with the supplied explanation.
#[must_use]
pub fn person_unchanged(reason: &[u8]) -> jig_domain_people::Amendment {
    jig_domain_people::Amendment {
        cadence: None,
        name: None,
        llm: None,
        tracked: None,
        addressed: None,
        instructions: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        reason: reason.into(),
    }
}

fn people_compound(values: [Op; 2]) -> people::PartyIntent {
    let mut operations = skein_lib::List::with_capacity(2);
    for operation in values {
        operations.push(operation).expect("two operation fixtures");
    }
    jig_domain_people::PartyIntent {
        scope: jig_domain_people::ApplicationScope::Project(1),
        ops: operations,
        compound: true,
    }
}

fn people_compounds() -> [people::PartyIntent; 3] {
    [
        people_compound([
            Op::Cancel { task: 2, reason: Box::new([3]), grace: Some(skein_lib::Duration::from_secs(5)) },
            Op::Move { task: 2, reason: Box::new([3]) },
        ]),
        people_compound([
            Op::Amend {
                task: 2,
                revision: 3,
                change: Amending::People { amendment: Box::new(people_amendment()), release: Some(4) },
            },
            Op::Release { task: 2, revision: 3, again: Some(false) },
        ]),
        people_compound([
            Op::Message { task: 2, words: Box::new([3]), kind: MessageKind::Words },
            Op::Stop { task: 2, reason: b"Parking the task".as_slice().into() },
        ]),
    ]
}

// A finite wall distinct from the row timestamps.
pub const DEADLINE: skein_lib::Wall = skein_lib::Wall::from_nanos(101);

/// The fixture sets' families, in their supplied order, on a first start.
pub const FIRST_MANIFEST_COUNTS: &[(&str, u64, u64)] =
    &[("fixture-label", 0, 0), ("fixture-shelf", 0, 0), ("fixture-token", 0, 0), ("fixture-note", 0, 0)];

/// The kept turn schemas' said, replay and token fields.
#[must_use]
pub fn fixture_turn(version: u16, said: &[u8], replay: &[u8], tokens: u32) -> Box<[u8]> {
    let replay_bytes = if version == 1 { replay.len() } else { 0 };
    let length = said
        .len()
        .checked_add(replay_bytes)
        .expect("fixture text length")
        .checked_add(10)
        .expect("fixture turn length");
    let mut out = skein_lib::Writer::new(length);
    out.put(&version.to_be_bytes()).expect("fixture version");
    out.put(&u32::try_from(said.len()).expect("fixture text length").to_be_bytes()).expect("fixture text length");
    out.put(said).expect("fixture text");
    if version == 1 {
        out.put(&u32::try_from(replay.len()).expect("fixture replay length").to_be_bytes())
            .expect("fixture replay length");
        out.put(replay).expect("fixture replay");
    } else {
        out.put(&tokens.to_be_bytes()).expect("fixture tokens");
    }
    out.finish()
}

mod keys;
pub use keys::{accounts_key, core_key, key, notes_key, number, pattern, pattern_key, people_key, tasks_key, within};
pub use store::{
    ALICE, ENDED, LIVE, OTHER_DEPLOYMENT, PROJECT, call, cold_task, ended_task, header_record, history, live_task,
    notes_entry, notes_line, person, result_index, run_proof, turn, window_turn,
};
pub use store::{deployment_record, kv_limits};
