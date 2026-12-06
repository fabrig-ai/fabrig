//! A standing role's gathering belongs to the person who accepts it (domain/ways/README.md, 10).
use super::*;
use jig_domain_core::test_access;
use jig_domain_core::{documents, reads};

const GRANT: &[u8] = b"Watch\n\nWays: milestone\n";
const TITLE: &[u8] = b"Ship v2";
const WORDS: &[u8] = b"Ship v2\nDecide which goals to add.\n";
const FROM_POOL: &[u8] = b", funded as allowed from your pool";
const GOAL: &[u8] = b"goal";

fn role_in(mut world: World, grant: &[u8]) -> (World, engine::Assignment) {
    worker(&mut world);
    let run = role_with(&mut world, 151, 190_000, grant);
    (world, run)
}

fn own_milestone() -> (World, engine::Assignment, String) {
    let world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['milestone']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/milestone.toml", super::super::GATHER),
        ],
    );
    let row = world.root.project_temper_revision(PROJECT).expect("adopted method");
    let commit = row.commit.expect("home commit");
    let mut short = String::new();
    // Six bytes give the source's twelve hex digits (ways/README.md, 4).
    for digit in &commit[..6] {
        write!(short, "{digit:02x}").expect("format the home commit prefix");
    }
    let prefix = format!("Start `milestone` (org/repo at {short}, revision {}) for ", row.number);
    let (world, role) = role_in(world, GRANT);
    (world, role, prefix)
}

fn milestone_start(words: &[u8], work: RoleWork) -> Tool {
    Tool::Start {
        batch: Box::new([engine::StartCall {
            wake_mark: false,
            call: ChangeCall { work, ..ChangeCall::words(words.into(), None) },
            advisor: None,
            agree: None,
        }]),
    }
}

fn person(world: &World, role: u64) -> u64 {
    let tasks::Party::Person(person) = live_task(world, role).requester else { panic!("role's person") };
    person
}

fn propose(world: &mut World, role: &engine::Assignment, words: &[u8]) -> (u64, tasks::ProposalHolder) {
    let answer = world.scripted_call(role, 91, milestone_start(words, named_way(GATHER)));
    let engine::CallAnswer::Proposed { proposal, holder } = answer else { panic!("proposal: {answer:?}") };
    (proposal, holder)
}

fn decide(world: &mut World, role: u64, proposal: u64, decision: people::ProposalDecision) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::DecideProposal {
                    proposer: people::Proposer::Task(role),
                    proposal,
                    decision,
                    running: None,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(152)),
                    sign_in: world.signed_in.expect("role's person signed in"),
                    key: [152; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
}

#[test]
fn a_roles_start_proposes_its_first_granted_gathering_to_its_person() {
    let (mut world, role, prefix) = own_milestone();
    let tool = milestone_start(WORDS, RoleWork::default());
    let answer = world.scripted_call(&role, 91, tool);
    let engine::CallAnswer::Proposed { proposal, holder } = answer else { panic!("proposal: {answer:?}") };
    let reads::Answer::Page(page) = world.party_read(reads::Read::Inbox {
        group: reads::Group::Proposals,
        filter: reads::Filter { project: Some(PROJECT), goal: None },
        from: None,
    }) else {
        panic!("proposal inbox")
    };
    let only_proposal =
        [documents::InboxObject::Proposal { proposer: people::Proposer::Task(role.task), number: proposal }];
    let entries: Vec<_> = page
        .rows
        .iter()
        .filter_map(|row| if let reads::PageRow::Inbox(entry) = row { Some(entry.object) } else { None })
        .collect();
    assert_eq!(entries, only_proposal);
    assert_eq!(holder, tasks::ProposalHolder::Person(person(&world, role.task)));
    let pending = live_task(&world, role.task).proposal.as_ref().expect("one pending proposal");
    assert_eq!(pending.number, proposal);
    assert!(pending.as_holder);
    assert_eq!(pending.reason.as_ref(), [prefix.as_bytes(), TITLE, FROM_POOL].concat());
    let tasks::ProposalAction::Batch(batch) = &pending.action else { panic!("batch") };
    let [member] = batch.as_ref() else { panic!("one gathering") };
    assert_eq!(member.spec.words.as_ref(), WORDS);
    assert_eq!(member.recipe.as_deref(), Some(GATHER));
    assert_eq!(member.recipes.as_ref().expect("work's recipes").name.as_ref(), GATHER);
    assert!(test_access::core(world.root.test_engine()).tasks.task(member.number).is_none(), "only proposed");
    world.oracle_settle();
}

#[test]
fn accepting_a_roles_milestone_makes_work_from_its_recipes() {
    let (mut world, role, _) = own_milestone();
    let (proposal, _) = propose(&mut world, &role, WORDS);
    let person = person(&world, role.task);
    let engine_core = test_access::core(world.root.test_engine());
    let (funder, pool) = engine_core.person_pool(PROJECT, person);
    let held = engine_core.people.role(person, PROJECT).expect("project role");
    let ceiling = engine_core.authority.role(PROJECT, held.number()).expect("role policy").authority.budget.spend;
    let expected = (pool.budget - pool.spent - pool.spent_below - pool.reserved).min(ceiling);
    decide(&mut world, role.task, proposal, people::ProposalDecision::Accept);
    let answer = world.web_replies.last().expect("acceptance answer");
    let people::Reply::Outcome(people::Outcome::Created { first: milestone, last, given: Some(given) }) = answer else {
        panic!("acceptance did not name its funding: {answer:?}")
    };
    let milestone = *milestone;
    assert_eq!((*last, given.task, given.amount), (milestone, milestone, expected));
    let row = live_task(&world, milestone);
    assert_eq!((row.requester, row.funder, row.numbers.budget), (tasks::Party::Person(person), funder, expected));
    assert_eq!(row.executor(), tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING });
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task: milestone }) else {
        panic!("milestone read")
    };
    let documents::Document::Task(task) = document.as_ref() else { panic!("milestone document") };
    assert_eq!((task.work, task.recipe.as_deref()), (milestone, Some(GATHER)));
    assert_eq!(task.recipes.as_ref().expect("reads the root's way").name.as_ref(), GATHER);
    let mut request = call(None);
    request.into = Some(milestone);
    let (goal, _, _) = started(start(&mut world, 153, request), GATHER);
    let row = live_task(&world, goal);
    assert_eq!(
        (row.requester, row.work, row.recipe.as_deref()),
        (tasks::Party::Task(milestone), milestone, Some(GOAL))
    );
    world.oracle_settle();
}

#[test]
fn rejecting_a_roles_milestone_tells_it_and_makes_nothing() {
    let (mut world, role, _) = own_milestone();
    let (proposal, _) = propose(&mut world, &role, WORDS);
    let pending = live_task(&world, role.task).proposal.as_ref().expect("pending batch");
    let tasks::ProposalAction::Batch(batch) = &pending.action else { panic!("batch") };
    let milestone = batch[0].number;
    let reason = b"Out of scope for this release";
    decide(&mut world, role.task, proposal, people::ProposalDecision::Reject { reason: reason.as_slice().into() });
    let row = live_task(&world, role.task);
    assert!(row.proposal.is_none());
    assert!(row.inbox.iter().any(|word| {
        word.kind == tasks::MessageKind::ProposalDecision { proposal, accepted: false } && word.words.as_ref() == reason
    }));
    assert!(test_access::core(world.root.test_engine()).tasks.task(milestone).is_none());
    world.oracle_settle();
}

#[test]
fn a_stock_milestone_proposal_trims_only_the_title() {
    let (mut world, role) = role_in(world(), GRANT);
    let prefix = concat!("Start `milestone` (stock at temper-engine ", env!("CARGO_PKG_VERSION"), ", revision 0) for ");
    let bound = usize::try_from(world.env.limits.tasks.message_bytes).expect("reason bound");
    let room = bound - prefix.len() - FROM_POOL.len();
    let title = "é".repeat(room / 'é'.len_utf8());
    let long_title = format!("{title}échangelog\nOther details");
    let _ = propose(&mut world, &role, long_title.as_bytes());
    let pending = live_task(&world, role.task).proposal.as_ref().expect("stock proposal");
    let fitted = pending.reason.strip_prefix(prefix.as_bytes()).expect("stock identity kept whole");
    let fitted = fitted.strip_suffix(FROM_POOL).expect("funding words kept whole");
    assert!(fitted == title.as_bytes(), "the title fills the remaining room at a character boundary");
    let tasks::ProposalAction::Batch(batch) = &pending.action else { panic!("batch") };
    let recipes = batch[0].recipes.as_ref().expect("stock recipes");
    assert_eq!(recipes.source.as_ref(), concat!("stock at temper-engine ", env!("CARGO_PKG_VERSION")).as_bytes());
    assert_eq!(recipes.revision, 0);
    world.oracle_settle();
}

#[test]
fn a_role_checks_granted_values_before_proposing_a_milestone() {
    let (mut world, role) = role_in(world(), b"Watch\n\nWays: milestone\nMay tighten: ci\n");
    for (number, work, why) in [
        (
            91,
            RoleWork { up_to_date: Some(true), ..named_way(GATHER) },
            b"up_to_date: the grant does not give this value".as_slice(),
        ),
        (
            92,
            RoleWork { ci: Some(false), ..named_way(GATHER) },
            b"ci: false would loosen true for base landing of recipe `goal`",
        ),
    ] {
        role_refused(&mut world, &role, number, milestone_start(WORDS, work), why);
        assert!(live_task(&world, role.task).proposal.is_none());
    }
    world.oracle_settle();
}
