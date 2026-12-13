use super::briefs::{agent_assignment, plan_fixture, prepare, ready_worker, tree_core_with_sections};
use crate::tests::*;

const PARENT: u64 = 1;
const CHILD: u64 = 7;
const CHARTER: u32 = 1;
const ATTEMPT: u64 = 1;
const DELEGATES: [(tasks::Phase, &[u8]); 2] = [
    (
        tasks::Phase::Active(tasks::Active::Running { attempt: ATTEMPT }),
        b"delegate 7: running, spec revision 1\n".as_slice(),
    ),
    (
        tasks::Phase::Held { was: tasks::Was::Waiting, why: tasks::Hold::Budget, source: None },
        b"delegate 7: held, spec revision 1, hold revision 2\n".as_slice(),
    ),
];
#[test]
fn the_briefs_spec_shows_the_contract_only_when_the_result_ends_the_task() {
    let (mut core, _) = make_tree();
    for (ended_by, expected) in [
        (
            tasks::EndedBy::Result,
            b"What does this project hold? Answer in two sentences.\n[Report: at most 32 bytes]\n[This task: 1, in project 1]\n[Requested by person 1, A Person]\n"
                .as_slice(),
        ),
        (
            tasks::EndedBy::Requester,
            b"What does this project hold? Answer in two sentences.\n[This task: 1, in project 1]\n[Requested by person 1, A Person]\n".as_slice(),
        ),
    ] {
        let mut context = settings::charters::context(PARENT, CHARTER);
        context.ended_by = ended_by;
        context.spec.words = b"What does this project hold? Answer in two sentences.".as_slice().into();
        context.contract = tasks::Contract::Report { words: 32 };
        core.preparation.keep_context(PARENT, context);
        let text = read_brief_part(
            &core,
            BriefTextLimits { parts: 2, read_bytes: 256, brief_bytes: 256 },
            PARENT,
            BriefPart::Spec,
        )
        .expect("spec section");
        assert_eq!(text.as_ref(), expected, "task ended by {ended_by:?}");
    }
}

#[test]
fn a_change_brief_lists_its_verdict_choices_only_when_present() {
    let (mut core, _) = make_tree();
    for (choices, expected) in [
        (Box::<[tasks::Verdict]>::from([]), b"task\n[Change connector 1, kind 2, at most 512 bytes]\n[This task: 1, in project 1]\n[Requested by person 1, A Person]\n".as_slice()),
        (Box::<[tasks::Verdict]>::from([tasks::Verdict { code: 12, words: 256, followups: 0, fields: Box::new([]) }]), b"task\n[Change connector 1, kind 2, at most 512 bytes]\n[Verdict choices:\n  12: at most 256 bytes\n]\n[This task: 1, in project 1]\n[Requested by person 1, A Person]\n".as_slice()),
    ] {
        let mut context = settings::charters::context(PARENT, CHARTER);
        context.contract = tasks::Contract::Change { connector: 1, kind: 2, words: 512, choices };
        core.preparation.keep_context(PARENT, context);
        let text = read_brief_part(
            &core,
            BriefTextLimits { parts: 2, read_bytes: 512, brief_bytes: 512 },
            PARENT,
            BriefPart::Spec,
        ).expect("spec section");
        assert_eq!(text.as_ref(), expected);
    }
}

#[test]
fn a_briefs_task_section_names_its_number_and_project() {
    let (mut core, _) = make_tree();
    for contract in [
        tasks::Contract::Job { bytes: 32 },
        tasks::Contract::Approval {
            state: Box::new([]),
            part: Part { connector: 1, kind: PartKind::Resource, key: PartKey::Number(1) },
        },
        tasks::Contract::Report { words: 32 },
        tasks::Contract::Verdict {
            choices: Box::new([tasks::Verdict { code: 1, words: 32, followups: 0, fields: Box::new([]) }]),
        },
        tasks::Contract::Change { connector: 1, kind: 1, words: 32, choices: Box::new([]) },
    ] {
        for (requester, label) in [
            (tasks::Party::Person(19), b"[Requested by person 19]\n".as_slice()),
            (tasks::Party::Task(23), b"[Requested by task 23]\n".as_slice()),
            (tasks::Party::Deployment { project: 29 }, b"[Requested by deployment for project 29]\n".as_slice()),
        ] {
            for ended_by in [tasks::EndedBy::Result, tasks::EndedBy::Requester] {
                for (task, project, line) in [
                    (12, 3, b"[This task: 12, in project 3]\n".as_slice()),
                    (u64::MAX, u32::MAX, b"[This task: 18446744073709551615, in project 4294967295]\n".as_slice()),
                ] {
                    let mut context = settings::charters::context(task, CHARTER);
                    context.project = project;
                    context.contract = contract.clone();
                    context.requester = requester;
                    context.ended_by = ended_by;
                    core.preparation.keep_context(task, context);
                    let text = read_brief_part(
                        &core,
                        BriefTextLimits { parts: 2, read_bytes: 256, brief_bytes: 256 },
                        task,
                        BriefPart::Spec,
                    )
                    .expect("spec section");
                    let before_requester = text.len().checked_sub(label.len()).expect("requester line");
                    assert!(
                        text.ends_with(label)
                            && text.get(..before_requester).expect("through task line").ends_with(line),
                        "task {task}, project {project}, {contract:?}, {requester:?}, {ended_by:?}: {text:?}"
                    );
                    let before = before_requester.checked_sub(line.len()).expect("task line");
                    assert_eq!(text.get(before.checked_sub(1).expect("spec before task line")), Some(&b'\n'));
                }
            }
        }
    }

    let mut context = settings::charters::context(12, CHARTER);
    context.project = 3;
    context.ended_by = tasks::EndedBy::Requester;
    core.preparation.keep_context(12, context);
    for (parts, read_bytes, expected) in [
        (2, 5, b"task\n[54 bytes cut]\n".as_slice()),
        (2, 10, b"task\n[This\n[49 bytes cut]\n".as_slice()),
        (2, 33, b"task\n[This task: 12, in project 3\n[26 bytes cut]\n".as_slice()),
        (2, 55, b"task\n[This task: 12, in project 3]\n[Requested by person\n[4 bytes cut]\n".as_slice()),
        (1, 256, b"task\n[54 bytes cut]\n".as_slice()),
    ] {
        let text = read_brief_part(&core, BriefTextLimits { parts, read_bytes, brief_bytes: 256 }, 12, BriefPart::Spec)
            .expect("cut spec section");
        assert_eq!(text.as_ref(), expected, "{parts} parts, {read_bytes} bytes");
    }
}

#[test]
fn a_briefs_person_requester_uses_its_member_name_on_one_line() {
    for (name, login, line) in [
        (b"A Person".as_slice(), b"owner".as_slice(), b"[Requested by person 1, A Person]\n".as_slice()),
        (b"".as_slice(), b"owner".as_slice(), b"[Requested by person 1, owner]\n".as_slice()),
        (b"".as_slice(), b"".as_slice(), b"[Requested by person 1]\n".as_slice()),
        (
            b"A\n\r\0\t\x1f\x7fPerson".as_slice(),
            b"owner".as_slice(),
            b"[Requested by person 1, A      Person]\n".as_slice(),
        ),
        (b"Zo\xc3\xab".as_slice(), b"owner".as_slice(), b"[Requested by person 1, Zo\xc3\xab]\n".as_slice()),
    ] {
        let (mut core, limits) = make_tree();
        core.people = people::Domain::new(&limits.people, Box::new([]), 2, Box::new([]));
        core.people.start_restore(Wall::EPOCH);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
        let mut out = Queue::uncapped();
        for record in [
            people::Stored::Person {
                number: 1,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
                    login: login.into(),
                    name: name.into(),
                },
            },
            people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
            },
        ] {
            people::step(&mut core.people, &env, people::Event::Restore { record }, &mut out);
        }
        finish_people(&mut core.people, &env);
        let mut context = settings::charters::context(PARENT, CHARTER);
        context.ended_by = tasks::EndedBy::Requester;
        core.preparation.keep_context(PARENT, context);
        let text = read_brief_part(
            &core,
            BriefTextLimits { parts: 2, read_bytes: 256, brief_bytes: 256 },
            PARENT,
            BriefPart::Spec,
        )
        .expect("spec section");
        assert_eq!(text.strip_prefix(b"task\n[This task: 1, in project 1]\n"), Some(line));
    }
}

#[test]
fn a_briefs_person_requester_name_is_cut_with_the_task_lines() {
    let (mut core, _) = make_tree();
    let mut context = settings::charters::context(PARENT, CHARTER);
    context.ended_by = tasks::EndedBy::Requester;
    core.preparation.keep_context(PARENT, context);
    for (parts, read_bytes, expected) in [
        (2, 60, b"task\n[This task: 1, in project 1]\n[Requested by person 1, A \n[8 bytes cut]\n".as_slice()),
        (1, 256, b"task\n[63 bytes cut]\n".as_slice()),
    ] {
        let text =
            read_brief_part(&core, BriefTextLimits { parts, read_bytes, brief_bytes: 256 }, PARENT, BriefPart::Spec)
                .expect("cut spec section");
        assert_eq!(text.as_ref(), expected);
    }
}

#[test]
fn the_briefs_delegates_show_their_spec_and_hold_revisions() {
    let (mut core, _) = make_tree();
    for (phase, expected) in DELEGATES {
        let mut context = settings::charters::context(PARENT, CHARTER);
        context.delegates = Box::new([tasks::DelegateState {
            task: CHILD,
            spec: new_row(&core, CHILD, tasks::Funder::Task(PARENT), None).spec,
            executor: tasks::Executor::Agent { charter: CHARTER },
            contract: tasks::Contract::Report { words: 64 },
            phase,
            revisions: tasks::Revisions { spec: 1, hold: 2, person: 0 },
            gathering_delegates: Box::new([]),
        }]);
        core.preparation.keep_context(PARENT, context);
        let text = read_brief_part(
            &core,
            BriefTextLimits { parts: 1, read_bytes: 256, brief_bytes: 256 },
            PARENT,
            BriefPart::Delegates,
        )
        .expect("delegates section");
        assert_eq!(text.as_ref(), expected);
    }
}

const GATHERING: u64 = 8;
const WAITING: u64 = 9;
const HELD: u64 = 10;
const DEEPER: u64 = 11;
const OWNER: tasks::Party = tasks::Party::Person(1);
const GATHER: &[u8] = b"gather";
const GOAL: &[u8] = b"goal";
const LEAF: &[u8] = b"leaf";
const PLAN_TEXT: &[u8] = b"delegate 8: due, spec revision 0, a gathering: you steer its delegates below as your own, one level down, by message (words, or a deferral until one ends), introduce, amend, release, measure and cancel\n\
delegate 9 of 8: waiting, spec revision 1\n\
delegate 10 of 8: held, spec revision 2, hold revision 3\n";
const CUT_PLAN: &[u8] = b"delegate 8: due, spec revision 0, a gathering: you steer its delegates below as your own, one level down,\n[196 bytes cut]\n";

fn member(core: &Core, number: u64, parent: u64, budget: u64, recipe: &[u8]) -> tasks::New {
    let mut row = new_row(core, number, tasks::Funder::Task(parent), None);
    let depth = core.tasks.task(parent).expect("fixture parent").authority.delegation.depth;
    row.authority.delegation.depth = depth.checked_sub(1).expect("fixture parent can delegate");
    row.numbers.budget = budget;
    row.authority.budget.spend = budget;
    row.recipe = Some(recipe.into());
    row
}

fn edge(recipe: &[u8]) -> tasks::recipes::Edge {
    tasks::recipes::Edge { recipe: recipe.into(), at_most: None }
}

fn gathering_tree(populated: bool, ordinary: bool) -> (Core, Limits) {
    use crate::tests::request_context::recipe;
    const GATHER_BUDGET: u64 = 40; // Two goals at 15 each, with room left over.
    const GOAL_BUDGET: u64 = 15; // Covers its leaf's five.
    const LEAF_BUDGET: u64 = 5;
    const BRIEF_BYTES: u32 = 512; // The full plan, task and notes fit together.
    let bounds = brief::Limits { read_bytes: BRIEF_BYTES, brief_bytes: BRIEF_BYTES, ..limits().brief };
    let (mut core, limits) = tree_core_with_sections(&[], bounds);
    let mut parent = new_row(&core, PARENT, tasks::Funder::Period { project: 1, period: 1 }, None);
    parent.authority.delegation.kinds =
        Box::new([tasks::AuthorityExecutor::Charter(CHARTER), tasks::AuthorityExecutor::Procedure(crate::GATHERING)]);
    fixtures::make_batch(&mut core, &limits, OWNER, Box::new([parent]));
    let mut gathering = member(&core, GATHERING, PARENT, GATHER_BUDGET, GATHER);
    gathering.executor = tasks::Executor::Procedure { connector: RECURRING, code: crate::GATHERING };
    gathering.flags.ended_by = tasks::EndedBy::Requester;
    let mut start = recipe(
        GATHER,
        tasks::RecipeExecutor::Procedure { connector: RECURRING, code: crate::GATHERING },
        Box::new([edge(GOAL)]),
    );
    start.template.flags = gathering.flags;
    let agent = tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(CHARTER));
    gathering.recipes = Some(Box::new(tasks::Recipes {
        origin: None,
        name: GATHER.into(),
        shown: Box::new([]),
        source: Box::new([]),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([
            start,
            recipe(GOAL, agent.clone(), Box::new([edge(LEAF)])),
            recipe(LEAF, agent, Box::new([])),
        ]),
    }));
    let batch: Box<[tasks::New]> = if ordinary {
        Box::new([new_row(&core, CHILD, tasks::Funder::Task(PARENT), None), gathering])
    } else {
        Box::new([gathering])
    };
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(PARENT), batch);
    if populated {
        let mut waiting = member(&core, WAITING, GATHERING, GOAL_BUDGET, GOAL);
        waiting.dependencies = Box::new([HELD]);
        let held = member(&core, HELD, GATHERING, GOAL_BUDGET, GOAL);
        fixtures::make_batch(&mut core, &limits, tasks::Party::Task(GATHERING), Box::new([waiting, held]));
        let deeper = member(&core, DEEPER, WAITING, LEAF_BUDGET, LEAF);
        fixtures::make_batch(&mut core, &limits, tasks::Party::Task(WAITING), Box::new([deeper]));
        revise(&mut core, &limits, WAITING, 1, b"Revised waiting goal");
        revise(&mut core, &limits, HELD, 2, b"Revised held goal");
        revise(&mut core, &limits, HELD, 3, b"Revised held goal again");
        for why in [tasks::Hold::Budget, tasks::Hold::Stopped, tasks::Hold::Drift] {
            send_task(&mut core, &limits, tasks::Event::HoldTask { task: HELD, why });
        }
    }
    (core, limits)
}

fn revise(core: &mut Core, limits: &Limits, task: u64, message: u64, words: &[u8]) {
    let mut spec = core.tasks.task(task).expect("fixture delegate").spec.clone();
    spec.words = words.into();
    send_task(
        core,
        limits,
        tasks::Event::Amend {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(message)),
            by: OWNER,
            places: Box::new([]),
            operation: tasks::Amend {
                funder: None,
                task,
                message,
                stop_run: false,
                amendment: Box::new(tasks::Amendment { spec: Some(spec), ..fixtures::unchanged(b"revise work") }),
            },
        },
    );
}

fn start_delegate(core: &mut Core, limits: &Limits) {
    const RUN_BUDGET: u64 = 1;
    let reply = Token::new(CHILD);
    let reasons = core.tasks.run_context(CHILD).expect("ordinary delegate").reasons;
    for event in [
        tasks::Event::Prepare { reply_to: ReplyTo::new(reply), task: CHILD },
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: tasks::Reasons::ALL,
            reasons,
            reply_to: ReplyTo::new(reply),
            task: CHILD,
            attempt: ATTEMPT,
            resumed: false,
            budget: RUN_BUDGET,
            account: Some(1),
            writes: Box::new([]),
        },
        tasks::Event::Started { task: CHILD, attempt: ATTEMPT },
    ] {
        send_task(core, limits, event);
    }
}

fn plan_text(core: &mut Core, limits: &Limits) -> Box<[u8]> {
    ready_worker(core, limits);
    prepare(core, limits, PARENT);
    let out = plan_fixture(core, limits, PARENT);
    for request in &out {
        if let Some(assignment) = agent_assignment(request) {
            for section in &assignment.brief {
                if let brief::GatherPlaced::Core { kind: brief::Core::Plan, text } = section {
                    return text.clone();
                }
            }
        }
    }
    panic!("the requester's plan section: {out:?}");
}

#[test]
fn the_plan_lists_live_gathering_delegates_one_level_down() {
    let (mut core, mut limits) = gathering_tree(true, true);
    revise(&mut core, &limits, CHILD, 4, b"Revised ordinary delegate");
    start_delegate(&mut core, &limits);
    let direct = b"delegate 7: running, spec revision 1\n";
    let expected = skein_lib::bytes::concat(&[direct, PLAN_TEXT]);
    limits.brief_core_budgets.plan = u32::try_from(expected.len()).expect("whole fixture plan");
    assert_eq!(plan_text(&mut core, &limits), expected);
}

#[test]
fn an_empty_gathering_has_only_its_ordinary_delegate_line() {
    let (mut core, limits) = gathering_tree(false, false);
    assert_eq!(plan_text(&mut core, &limits).as_ref(), b"delegate 8: due, spec revision 0\n");
}

#[test]
fn a_gathering_only_plan_keeps_its_prefix_within_budget() {
    for expected in [PLAN_TEXT, CUT_PLAN] {
        let (mut core, mut limits) = gathering_tree(true, false);
        limits.brief_core_budgets.plan = u32::try_from(expected.len()).expect("fixture plan budget");
        assert_eq!(plan_text(&mut core, &limits).as_ref(), expected);
    }
}

#[test]
fn a_brief_names_its_task_and_project() {
    let (mut core, _) = make_tree();
    let mut context = settings::charters::context(CHILD, CHARTER);
    context.project = 23;
    context.spec.words = b"Keep the task words first".as_slice().into();
    context.ended_by = tasks::EndedBy::Requester;
    core.preparation.keep_context(CHILD, context);
    let text =
        read_brief_part(&core, BriefTextLimits { parts: 2, read_bytes: 256, brief_bytes: 256 }, CHILD, BriefPart::Spec)
            .expect("spec section");
    assert_eq!(text.as_ref(), b"Keep the task words first\n[This task: 7, in project 23]\n[Requested by person 1]\n");
}
