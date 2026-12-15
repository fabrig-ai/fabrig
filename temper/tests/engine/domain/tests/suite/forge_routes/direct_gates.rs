//! A branch-only change waits for its gates at its own head (temper/docs/design/domain/forge/change/direct.md, 5).
use super::direct_change as direct;
use super::goal_landing::{finish_run, row};
use super::owner_ask::{act, person, person_form, set_roles};
use super::*;
use jig_domain_contract::ops::Op;
use jig_domain_core::{documents, reads};
use skein_forge::api::{Change as ForgeChange, Commit};
use temper_engine_domain_forge_change::{Cause, Delegate, GateKind, Repair, State, Status, Way};

const PROJECT: u32 = 1;
const STEPS: u32 = 1000;
const RULE_GATE: &str = r#"[{ number = 1, blocking = true, freshness = "clean" }]"#;
const TWO_SIGNERS: &str = r#"[{ role = 1, people = 2, freshness = "clean" }]"#;
const CI_FILE: &[u8] = b".temper/ci.toml";
const EDIT: &[u8] = b"format = 1\n# Keep the gates.\n";

fn project(way: Way, gates: &str, approvals: &str, check: bool) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            turn: way == Way::Turn,
            collaborator_roles: true,
            person_executor: true,
            person_roles: &[1],
            party_requests: Some(32),
            sign_ins: Some(4),
            ..StoryLimits::default()
        }),
    )
    .with_landing_deployment(Box::new([]))
    .with_sign_in_lifetime(Duration::from_secs(3600));
    world.configure_home_landing_file(PROJECT, direct::rule_file(way, gates, approvals, false).as_bytes());
    let mut world = if check { goal_branch::method_with_check(world) } else { goal_branch::method(world) };
    goal_landing::project_plan(&mut world);
    world
}

fn at_head(world: &mut World, task: u64, producer: &engine::Assignment) -> u64 {
    let head = direct::push(world, task, producer);
    early_start::finish(world, producer, b"Add a file");
    direct::gated(world, task, head);
    head
}

fn ready(world: &mut World, task: u64, head: u64) {
    let ready = direct::state(world, task, |state| matches!(state, State::Ready { .. }));
    assert_eq!(ready.pinned_head(), Some(translate::commit(head)));
    direct::no_pull_traffic(world, head);
}

fn short(head: &Commit) -> String {
    let hex = forge_top::commit_text(head);
    String::from_utf8(hex[..12].to_vec()).expect("hexadecimal")
}

fn assert_review_words(world: &World, change: u64, gate: u64, base: u64, head: u64) {
    let row = row(world, change);
    let branch = String::from_utf8_lossy(&row.branch);
    let base_digits = forge_top::commit_text(&translate::commit(base));
    let base = String::from_utf8_lossy(&base_digits);
    let head_digits = forge_top::commit_text(&translate::commit(head));
    let head = String::from_utf8_lossy(&head_digits);
    let task = live_task(world, gate);
    let opening = format!("Review this change at the named head\nBranch: {branch}\nBase: {base}\nHead: {head}\n");
    assert!(
        task.spec.words.starts_with(opening.as_bytes()),
        "gate words: {}",
        String::from_utf8_lossy(&task.spec.words)
    );
}

#[test]
fn a_direct_review_passes_or_repairs_at_its_named_head() {
    const REMARK: &[u8] = b"Cover the edge of the added file.";
    for approve in [true, false] {
        let (mut world, goal) = direct::start_project(project(Way::Turn, RULE_GATE, "[]", false), Way::Turn);
        let (change, producer) = direct::goal_change(&mut world, &goal);
        let branch = row(&world, change).base;
        let base = goal_branch::branch_tip(&mut world, &branch);
        let head = at_head(&mut world, change, &producer);
        let review = reviews::next_assignment(&mut world, 2);
        assert_review_words(&world, change, review.task, base, head);
        assert!(matches!(row(&world, change).change.state, State::Gating { .. }));
        if approve {
            ways::approve(&mut world, &review);
            ready(&mut world, change, head);
            assert_eq!(direct::panel(&world, change).gates[0].verdict, Status::Passed);
        } else {
            finish_run(
                &mut world,
                &review,
                tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 2,
                    fields: Box::new([]),
                    words: REMARK.into(),
                },
            );
            let repair = reviews::next_assignment(&mut world, 3);
            let row = row(&world, change);
            assert_eq!(row.delegate, Some((repair.task, Delegate::Repair(Repair::Gate(1)))));
            assert_eq!(row.verdicts[0].status, Status::Failed);
            let remark = repair
                .sections
                .iter()
                .find(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Reviews))
                .expect("repair's review section");
            let engine::BriefBody::Text(words) = &remark.body else { panic!("kept gate remarks: {remark:?}") };
            assert!(words.windows(REMARK.len()).any(|part| part == REMARK));
            direct::no_pull_traffic(&world, head);
            finish_run(
                &mut world,
                &repair,
                tasks::TaskResult::Failure { reason: b"No repair supplied".as_slice().into() },
            );
        }
        cancel_task(&mut world, change);
        world.close();
    }
}

#[test]
fn a_direct_check_runs_without_forge_ci() {
    let (mut world, goal) = direct::start_project(project(Way::Turn, RULE_GATE, "[]", true), Way::Turn);
    let (change, producer) = direct::goal_change(&mut world, &goal);
    let head = at_head(&mut world, change, &producer);
    let check = reviews::next_assignment(&mut world, 2);
    let row = row(&world, change);
    let repo = world.root.forge().repository(row.repository).expect("adopted repository");
    assert!(!repo.ci);
    assert_eq!(repo.checks.as_ref(), [1]);
    assert_eq!(check.charter, producer.charter);
    assert_eq!(direct::panel(&world, change).gates[0].kind, GateKind::Check);
    assert!(matches!(row.change.state, State::Gating { .. }));
    ways::approve(&mut world, &check);
    ready(&mut world, change, head);
    assert_eq!(direct::panel(&world, change).gates[0].verdict, Status::Passed);
    cancel_task(&mut world, change);
    world.close();
}

fn sign_in(world: &mut World, subject: &[u8], reply: u64) -> u64 {
    let owner = world.signed_in.take().expect("adopting owner");
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(reply)),
        identity: people::Identity {
            key: people::IdentityKey { provider: 3, subject: subject.into() },
            login: subject.into(),
            name: subject.into(),
        },
    }));
    let replies = world.web_replies.len();
    for _ in 0..STEPS {
        world.tick();
        if let Some(session) = world.signed_in.take() {
            world.signed_in = Some(owner);
            return session;
        }
        assert_eq!(world.web_replies.get(replies), None, "new person's sign-in");
    }
    panic!("the new person did not sign in")
}

fn maintainers(world: &mut World) -> [u64; 2] {
    let owner = world.signed_in.expect("adopting owner");
    let ana = sign_in(world, b"ana", 103);
    let sam = sign_in(world, b"sam", 104);
    let holdings = Box::new([
        people::Holding { person: person(world, owner), role: people::Role::Owner },
        people::Holding { person: person(world, ana), role: people::Role::Maintainer },
        people::Holding { person: person(world, sam), role: people::Role::Maintainer },
    ]);
    set_roles(world, owner, 105, holdings);
    [ana, sam]
}

fn form_as(world: &mut World, party: u64, task: u64) -> Box<documents::PersonTask> {
    let before = world.signed_in.replace(party);
    let form = person_form(world, task);
    world.signed_in = before;
    form
}

fn take(world: &mut World, party: u64, task: u64, key: u8) -> Box<documents::PersonTask> {
    assert_eq!(act(world, party, key, Op::TakePerson { task }), people::Outcome::PersonTaken { task });
    let form = form_as(world, party, task);
    assert_eq!(form.taken_by, Some(person(world, party)));
    form
}

fn answer(world: &mut World, party: u64, key: u8, form: &documents::PersonTask, result: people::PersonResult) {
    let task = form.task.number;
    let op = Op::AnswerPerson { task, revision: form.revision, result };
    assert_eq!(act(world, party, key, op), people::Outcome::PersonAnswered { task });
}

#[test]
fn a_direct_person_gate_passes_or_holds_on_its_answer() {
    for approve in [true, false] {
        let mut world = project(Way::Turn, RULE_GATE, "[]", false);
        let [maintainer, _] = maintainers(&mut world);
        let (mut world, goal) = direct::start_project(world, Way::Turn);
        let (change, producer) = direct::goal_change(&mut world, &goal);
        let mut saved = row(&world, change);
        saved.way_policy = None;
        saved.change.gates[0].kind = GateKind::Person;
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Restore {
            record: forge_top::Stored::Change(Box::new(saved)),
        })));
        let branch = row(&world, change).base;
        let base = goal_branch::branch_tip(&mut world, &branch);
        let head = at_head(&mut world, change, &producer);
        let mut gate = None;
        for _ in 0..STEPS {
            if let Some((task, Delegate::Gate { .. })) = row(&world, change).delegate {
                gate = Some(task);
                break;
            }
            world.tick();
        }
        let gate = gate.expect("person gate requested");
        assert_review_words(&world, change, gate, base, head);
        let form = take(&mut world, maintainer, gate, 106);
        assert_eq!(form.address, tasks::PersonAddress::Role(1));
        answer(
            &mut world,
            maintainer,
            107,
            &form,
            people::PersonResult::Verdict {
                code: if approve { 1 } else { 2 },
                words: b"Reviewed the change".as_slice().into(),
            },
        );
        if approve {
            ready(&mut world, change, head);
        } else {
            direct::held(&mut world, change, Cause::Rejected);
            assert_eq!(direct::panel(&world, change).gates[0].verdict, Status::Failed);
            direct::no_pull_traffic(&world, head);
        }
        cancel_task(&mut world, change);
        world.close();
    }
}

fn approval_world(way: Way) -> (World, engine::Assignment, [u64; 2]) {
    let mut world = project(way, "[]", TWO_SIGNERS, false);
    let parties = maintainers(&mut world);
    let (world, goal) = direct::start_project(world, way);
    (world, goal, parties)
}

fn rule_ask(world: &mut World, change: u64, after: u64, head: u64) -> forge_top::OwnerAsk {
    let head = translate::commit(head);
    for _ in 0..STEPS {
        let row = row(world, change);
        if let Some(approvals) = row.direct_approvals
            && let [entry] = approvals.asks.as_ref()
            && entry.ask.task > after
            && entry.ask.head == head
        {
            assert_eq!(entry.key.role, 1);
            assert!(!row.change.owns_turn);
            assert!(!matches!(row.change.state, State::Ready { .. } | State::First { .. }));
            assert_eq!(world.root.forge().landing_of(change), None);
            return entry.ask;
        }
        world.tick();
    }
    let row = row(world, change);
    panic!("rule approval at {head:?} after {after}: {:?}, {:?}", row.change.state, row.direct_approvals);
}

fn approval_words(world: &World, change: u64, form: &documents::PersonTask, head: Commit) {
    let row = row(world, change);
    let branch = String::from_utf8_lossy(&row.branch);
    let title = String::from_utf8_lossy(&row.title);
    assert_eq!(form.requester, tasks::Party::Task(change));
    assert_eq!(form.address, tasks::PersonAddress::Role(1));
    assert!(matches!(&form.contract, documents::ContractLine::Approval { .. }));
    assert_eq!(form.spec.words.bytes.as_ref(), format!(
        "Approve this change's landing as maintainer?\n\n\"{title}\" asks for 2 approvals by people holding maintainer. Its head is {}, on {branch}.", short(&head),
    ).as_bytes());
}

fn in_needs_you(world: &mut World, party: u64, task: u64) {
    let before = world.signed_in.replace(party);
    let read = world.party_read(reads::Read::Inbox {
        group: reads::Group::PersonTasks,
        filter: reads::Filter { project: Some(PROJECT), goal: None },
        from: None,
    });
    world.signed_in = before;
    let reads::Answer::Page(page) = read else { panic!("Needs you: {read:?}") };
    assert_eq!(
        page.rows
            .iter()
            .filter(|row| matches!(row, reads::PageRow::Inbox(entry)
        if entry.object == documents::InboxObject::PersonTask
        && matches!(&entry.task, documents::TaskLink::Live(chip) if chip.number == task)))
            .count(),
        1
    );
    assert!(world.root.forge().approval_waits(world.env.wall, &world.env.limits.forge).is_empty());
}

fn approve(world: &mut World, party: u64, task: u64, key: u8) {
    let form = take(world, party, task, key);
    let op = owner_ask::approval(&form);
    assert_eq!(act(world, party, key + 1, op), people::Outcome::PersonAnswered { task });
}

#[test]
fn a_direct_rule_asks_two_distinct_people_before_ready() {
    let (mut world, goal, [first, second]) = approval_world(Way::Turn);
    let (change, producer) = direct::goal_change(&mut world, &goal);
    let head = at_head(&mut world, change, &producer);
    let ask = rule_ask(&mut world, change, 0, head);
    let form = form_as(&mut world, first, ask.task);
    approval_words(&world, change, &form, ask.head);
    in_needs_you(&mut world, first, ask.task);
    let owner = world.signed_in.expect("owner sign-in");
    assert_eq!(
        act(&mut world, owner, 106, Op::TakePerson { task: ask.task }),
        people::Outcome::refused(people::Refusal::Unknown)
    );
    let form = take(&mut world, first, ask.task, 107);
    let wrong = Op::AnswerPerson {
        task: ask.task,
        revision: form.revision,
        result: people::PersonResult::Approved { state: b"another head".as_slice().into(), words: None },
    };
    assert_ne!(act(&mut world, first, 108, wrong), people::Outcome::PersonAnswered { task: ask.task });
    assert_eq!(form_as(&mut world, first, ask.task).revision, form.revision);
    assert_eq!(
        act(&mut world, first, 109, owner_ask::approval(&form)),
        people::Outcome::PersonAnswered { task: ask.task }
    );
    let next = rule_ask(&mut world, change, ask.task, head);
    let panel = direct::panel(&world, change);
    assert_eq!(panel.approvals[0].remaining, Some(1));
    assert_eq!(panel.signed[0].person, person(&world, first));
    let refusal = people::Outcome::refused(people::Refusal::Recipe {
        words: b"you have approved this head already".as_slice().into(),
    });
    let form = form_as(&mut world, first, next.task);
    assert_eq!(act(&mut world, first, 110, Op::TakePerson { task: next.task }), refusal);
    assert_eq!(act(&mut world, first, 111, owner_ask::approval(&form)), refusal);
    approve(&mut world, second, next.task, 112);
    ready(&mut world, change, head);
    let panel = direct::panel(&world, change);
    assert_eq!(panel.approvals[0].remaining, Some(0));
    let signers = panel.signed.iter().map(|signed| (signed.person, signed.head)).collect::<Vec<_>>();
    assert_eq!(signers, [(person(&world, first), ask.head), (person(&world, second), ask.head)]);
    let saved = row(&world, change);
    assert!(saved.owner_signed.is_none());
    let evidence = forge_top::ChangeEvidence {
        behind: None,
        readback_owed: false,
        nearest_write: None,
        touched: forge_top::Touched::UNKNOWN,
        temper_dir: forge_top::TemperDirEvidence::UNCOVERED,
        prior: saved.change,
        head: Some(ask.head),
        base_tip: ask.head,
        contains_base: Status::Passed,
        ci: Status::Passed,
        gates: saved.verdicts,
        reviews: Box::new([]),
        reviews_complete: false,
        size: None,
    };
    let forge_review = forge_top::Reviewer {
        at: world.env.wall,
        person: person(&world, owner),
        role: 1,
        head: ask.head,
        verdict: skein_forge::api::Verdict::Approve,
    };
    let kept = world.root.forge().landing_sign_offs(change, ask.head, &evidence, (&[forge_review], None));
    assert_eq!(kept.iter().map(|signed| (signed.person, signed.head)).collect::<Vec<_>>(), signers);
    cancel_task(&mut world, change);
    world.close();
}

#[test]
fn a_direct_rule_declined_in_temper_repairs_with_the_words() {
    const WORDS: &[u8] = b"Keep the old input supported.";
    let (mut world, goal, [first, _]) = approval_world(Way::Turn);
    let (change, producer) = direct::goal_change(&mut world, &goal);
    let head = at_head(&mut world, change, &producer);
    let ask = rule_ask(&mut world, change, 0, head);
    let form = take(&mut world, first, ask.task, 106);
    answer(&mut world, first, 107, &form, people::PersonResult::Failure { reason: WORDS.into() });
    let repair = reviews::next_assignment(&mut world, 2);
    let row = row(&world, change);
    assert_eq!(row.delegate, Some((repair.task, Delegate::Repair(Repair::Approval { head: ask.head }))));
    let approvals = row.direct_approvals.expect("kept approval evidence");
    assert!(approvals.asks.is_empty());
    assert_eq!(approvals.decline.expect("kept decline").words.as_ref(), WORDS);
    let brief = repair
        .sections
        .iter()
        .find(|section| section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Task))
        .expect("repair's task brief");
    let engine::BriefBody::Text(brief) = &brief.body else { panic!("repair brief: {brief:?}") };
    let opening = format!(
        "A person holding maintainer asked for changes to this landing in temper, at {}:\n{}",
        short(&ask.head),
        String::from_utf8_lossy(WORDS)
    );
    assert!(brief.starts_with(opening.as_bytes()), "{}", String::from_utf8_lossy(brief));
    direct::no_pull_traffic(&world, head);
    finish_run(&mut world, &repair, tasks::TaskResult::Failure { reason: b"No repair supplied".as_slice().into() });
    cancel_task(&mut world, change);
    world.close();
}

#[test]
fn a_direct_queue_waits_outside_and_a_new_head_asks_again() {
    let (mut world, goal, [first, second]) = approval_world(Way::Queue);
    let (change, producer) = direct::goal_change(&mut world, &goal);
    let head = at_head(&mut world, change, &producer);
    let ask = rule_ask(&mut world, change, 0, head);
    approve(&mut world, first, ask.task, 106);
    let old = rule_ask(&mut world, change, ask.task, head);
    let form = form_as(&mut world, second, old.task);
    let branch = row(&world, change).branch;
    let new = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"added", b"revised", 1)
        .expect("new head");
    direct::hint(&mut world, ForgeChange::Branch(branch));
    direct::held(&mut world, change, Cause::BranchMoved);
    direct::release(&mut world, &goal, change);
    let fresh = rule_ask(&mut world, change, old.task, new);
    let owner = world.signed_in.replace(second);
    owner_ask::assert_withdrawn(&mut world, change, &form, &short(&fresh.head));
    world.signed_in = owner;
    assert!(direct::panel(&world, change).signed.is_empty());
    assert_eq!(direct::panel(&world, change).approvals[0].remaining, Some(2));
    approve(&mut world, first, fresh.task, 108);
    let next = rule_ask(&mut world, change, fresh.task, new);
    world.root.hold_landings(true);
    approve(&mut world, second, next.task, 110);
    direct::queued_first(&mut world, change, new);
    direct::no_pull_traffic(&world, new);
    cancel_task(&mut world, change);
    world.root.hold_landings(false);
    world.close();
}

#[test]
fn a_direct_temper_edit_counts_the_owners_ask_alone() {
    let (mut world, goal) = direct::start_project(project(Way::Turn, "[]", "[]", false), Way::Turn);
    let (change, producer) = direct::goal_change(&mut world, &goal);
    let row = row(&world, change);
    let base = goal_branch::branch_tip(&mut world, &row.base);
    let head = world.worker_commit(base, CI_FILE, EDIT);
    world.run_push(&producer, &row.branch, head, 2);
    early_start::finish(&mut world, &producer, b"Keep the gates");
    let mut ask = None;
    for _ in 0..STEPS {
        if let Some(link) = goal_landing::row(&world, change).owner_ask {
            ask = Some(link);
            break;
        }
        world.tick();
    }
    let ask = ask.unwrap_or_else(|| {
        panic!("owner's ask at the direct head: {:?}", goal_landing::row(&world, change).change.state)
    });
    assert_eq!(ask.head, translate::commit(head));
    assert_eq!(world.root.forge().landing_of(change), None);
    let owner = world.signed_in.expect("owner sign-in");
    in_needs_you(&mut world, owner, ask.task);
    let form = person_form(&mut world, ask.task);
    assert_eq!(form.address, tasks::PersonAddress::Role(0));
    let branch = String::from_utf8_lossy(&row.branch);
    let expected = format!("Its head is {}, on {branch}.", short(&ask.head));
    assert!(form.spec.words.bytes.ends_with(expected.as_bytes()));
    owner_ask::approve(&mut world, ask.task);
    ready(&mut world, change, head);
    let panel = direct::panel(&world, change);
    assert_eq!(panel.signed[0].person, person(&world, owner));
    assert_eq!(panel.signed[0].head, ask.head);
    assert!(goal_landing::row(&world, change).direct_approvals.is_none());
    cancel_task(&mut world, change);
    world.close();
}

#[test]
fn a_direct_kind_one_rule_counts_people_on_the_playground_without_forge_accounts() {
    use forge_top::settings::{SizedValue, Value};
    use jig_domain_contract::settings::{Member, PartyKind, Roster};
    use temper_engine_domain_settings::kinds::call_approval_refusal;

    let mut world =
        approval_identity::approval_identity_world(approval_identity::box_world(), false, false, false, true);
    assert!(temper_engine_domain_settings::kinds::fake_forge(world.root.forge(), forge_world::REPO.forge));
    let owner = person(&world, world.signed_in.expect("adopted by a person"));
    let roster = Roster {
        scope: PROJECT,
        members: Box::new([
            Member {
                number: owner,
                kind: PartyKind::Person,
                role: people::Role::Owner,
                identity: approval_identity::box_owner(),
            },
            Member {
                number: owner + 1,
                kind: PartyKind::Service,
                role: people::Role::Owner,
                identity: forge_top::user_key(1, 2),
            },
        ]),
    };
    let Value::Rule(mut rule) = approval_identity::approval_rule(0, 2) else { panic!("fixture rule") };
    rule.pull_request = false;
    rule.ci = false;
    rule.up_to_date = false;
    let why = |rule| {
        call_approval_refusal(
            world.root.forge(),
            &roster,
            &[engine::KindValue {
                kind: 1,
                scope: 0,
                number: 1,
                value: SizedValue { value: Value::Rule(rule), size: 128 },
            }],
        )
    };
    let refused = why(rule.clone()).expect("the service doesn't count");
    assert!(String::from_utf8_lossy(&refused).contains("requires 2 distinct people in temper; currently 1 eligible"));
    rule.approvals[0].people = 1;
    assert_eq!(why(rule.clone()), None);
    rule.pull_request = true;
    assert!(
        String::from_utf8_lossy(&why(rule).expect("playground has no forge people"))
            .contains("playground's forge has no accounts")
    );
    world.close();
}
