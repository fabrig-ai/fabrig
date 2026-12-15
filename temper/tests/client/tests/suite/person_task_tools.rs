//! Revisioned ctl answers wake the real requesting goal (temper/docs/design/client/ctl/areas.md;
//! jig/docs/design/client/domain/contract/requests.md, 2).
use jig_domain_tasks as tasks;
use skein_lib::{Time, Wall};
use temper_client_tools::jig::{
    Printed,
    call::{Parsed, Value, Values},
};
use temper_client_world::{
    app::{Event, Root},
    fixtures,
    front::{Joint, account_acts},
};
use temper_engine_domain as engine;

const WORKER: skein_lib::Token = skein_lib::Token::new(7);
const BLUE: u32 = 1;
const RESULT_WORDS: u32 = 128;

struct Ctl {
    front: Joint,
    root: Root,
    number: u32,
}
impl Ctl {
    fn new(front: Joint, root: Root) -> Self {
        Self { front, root, number: 0 }
    }
    fn call(&mut self, words: &[&[u8]], file: Option<&[u8]>) -> Printed {
        let Parsed::Call { mut call, json } = temper_client_tools::table::parse(words).expect("ctl argv") else {
            panic!("typed call");
        };
        if let Some(bytes) = file {
            for value in &mut call.values {
                if matches!(value, Some(Values::One(Value::File(_)))) {
                    *value = Some(Values::One(Value::Text(bytes.into())));
                }
            }
        }
        self.number += 1;
        account_acts::event(
            &mut self.front,
            &mut self.root,
            Event::Call { number: self.number, call, json, value: None },
        );
        let printed = self.root.agent().printed(self.number).expect("ctl answered");
        Printed {
            status: printed.status,
            stdout: printed.stdout.clone(),
            stderr: printed.stderr.clone(),
            file: printed.file.clone(),
        }
    }
    fn text(&mut self, words: &[&[u8]]) -> String {
        let printed = self.call(words, None);
        assert_eq!(printed.status, 0, "call {words:?}: {printed:?}");
        String::from_utf8(printed.stdout.into_vec()).expect("ctl UTF-8")
    }
}
fn delegate(ctl: &mut Ctl, goal: u64, completion: u32) -> u64 {
    delegate_choices(ctl, goal, completion, &[BLUE])
}
fn delegate_choices(ctl: &mut Ctl, goal: u64, completion: u32, codes: &[u32]) -> u64 {
    let contract = tasks::Contract::Verdict {
        choices: codes
            .iter()
            .map(|code| tasks::Verdict { code: *code, words: RESULT_WORDS, followups: 0, fields: Box::new([]) })
            .collect(),
    };
    delegate_contract(ctl, goal, completion, contract)
}
fn delegate_contract(ctl: &mut Ctl, goal: u64, completion: u32, contract: tasks::Contract) -> u64 {
    // The requester reads its previous delegate's result before parking again.
    let last = ctl.front.assignments.iter().rfind(|run| run.task == goal).expect("goal assignment");
    let read = last.messages.last().map(|message| message.number);
    let driver = &mut ctl.front.engine;
    let attempt = driver.task(goal).expect("running goal").attempt;
    let mut child = temper_engine_domain_world::fixtures::report_delegate(b"Choose a colour: blue", Box::new([]));
    child.executor = tasks::Executor::Person(tasks::PersonAddress::Role(0));
    child.authority.tools = tasks::Tools(0);
    child.authority.budget.spend = 0;
    child.contract = contract;
    driver.call(
        WORKER,
        goal,
        attempt,
        u64::from(completion),
        engine::Call { completion, position: 1, tool: engine::Tool::Delegate { batch: Box::new([child]) } },
    );
    driver.settle();
    let Some(engine::CallAnswer::Delegated(children)) = driver.answered(u64::from(completion)) else {
        panic!("person delegation: {:?}", driver.answered(u64::from(completion)));
    };
    let child = children[0].task;
    if let Some(read) = read {
        driver.send(temper_engine_domain_world::protocol::turn(
            WORKER,
            goal,
            attempt,
            1,
            0,
            Some(read),
            b"Asked for the colour.",
        ));
        driver.settle();
    }
    let spent = driver.task(goal).expect("goal after delegation").run_spent();
    driver.answer(WORKER, goal, attempt, spent, tasks::End::Parked, engine::Parts::none());
    driver.settle();
    child
}
fn discover(ctl: &mut Ctl, task: u64) -> String {
    let number = task.to_string();
    let inbox = ctl.text(&[b"inbox", b"--kind", b"person-tasks"]);
    assert!(inbox.contains(&format!("task show {task}")), "person inbox continuation: {inbox}");
    let shown = ctl.text(&[b"task", b"show", number.as_bytes()]);
    let revision = ctl.front.engine.task(task).expect("person task").revisions.person.to_string();
    assert!(shown.contains(&format!("task answer {task} --rev {revision}")), "answer instructions: {shown}");
    assert!(shown.contains("Choose a colour: blue"), "person specification: {shown}");
    assert!(shown.contains("1 (reason bytes 128)"), "contract choice: {shown}");
    assert!(shown.contains("task take"), "role claim offered: {shown}");
    revision
}
fn claim_and_return(ctl: &mut Ctl, task: u64) {
    let number = task.to_string();
    let take = format!("take-{task}");
    ctl.text(&[b"task", b"take", number.as_bytes(), b"--key", take.as_bytes()]);
    let shown = ctl.text(&[b"task", b"show", number.as_bytes()]);
    assert!(shown.contains("taken by: you"), "claimed task: {shown}");
    assert!(shown.contains("task hand-back"), "return offered: {shown}");
    let back = format!("back-{task}");
    ctl.text(&[b"task", b"hand-back", number.as_bytes(), b"--key", back.as_bytes()]);
    assert_eq!(ctl.front.engine.task(task).expect("returned task").taken_by(), None);
    let take = format!("retake-{task}");
    ctl.text(&[b"task", b"take", number.as_bytes(), b"--key", take.as_bytes()]);
}
fn stale_answer(ctl: &mut Ctl, task: u64, revision: &str) {
    let number = task.to_string();
    let spec = ctl.front.engine.task(task).expect("person task").revisions.spec.to_string();
    let key = format!("amend-{task}");
    let amended = ctl.call(
        &[
            b"task",
            b"amend",
            number.as_bytes(),
            b"--rev",
            spec.as_bytes(),
            b"--spec",
            b"question.txt",
            b"Clarify the question",
            b"--key",
            key.as_bytes(),
        ],
        Some(b"Choose a colour: blue (new question)"),
    );
    assert_eq!(amended.status, 0, "{amended:?}");
    let key = format!("stale-{task}");
    let stale = ctl.call(
        &[
            b"task",
            b"answer",
            number.as_bytes(),
            b"--rev",
            revision.as_bytes(),
            b"1",
            b"blue",
            b"--key",
            key.as_bytes(),
        ],
        None,
    );
    assert_eq!(stale.status, 2, "stale person revision must be refused: {stale:?}");
    assert!(String::from_utf8_lossy(&stale.stderr).contains("changed"), "revision refusal: {stale:?}");
    assert!(ctl.front.engine.task(task).expect("stale answer keeps task live").person_answer().is_none());
}
fn answer_choice(ctl: &mut Ctl, task: u64, key: &[u8]) {
    let revision = discover(ctl, task);
    claim_and_return(ctl, task);
    stale_answer(ctl, task, &revision);
    let number = task.to_string();
    let shown = ctl.text(&[b"task", b"show", number.as_bytes(), b"--json"]);
    assert!(shown.contains("\"person_task\""), "person contract in JSON: {shown}");
    let shown = ctl.text(&[b"task", b"show", number.as_bytes()]);
    let revision = ctl.front.engine.task(task).expect("changed task").revisions.person.to_string();
    assert!(shown.contains(&format!("task answer {task} --rev {revision}")), "new revision: {shown}");
    let words: &[&[u8]] =
        &[b"task", b"answer", number.as_bytes(), b"--rev", revision.as_bytes(), b"1", b"blue", b"--key", key];
    ctl.text(words);
    let assignments = ctl.front.assignments.len();
    ctl.text(words);
    assert_eq!(ctl.front.assignments.len(), assignments, "keyed replay starts no new goal run");
    completed(ctl, task);
    let shown = ctl.text(&[b"task", b"show", number.as_bytes()]);
    assert!(shown.contains("answered by: you"), "answered task: {shown}");
    assert!(!shown.contains("taken by:"), "answered task: {shown}");
}
fn completed(ctl: &mut Ctl, task: u64) {
    let driver = &ctl.front.engine;
    let stored = driver.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = stored else {
        panic!("completed person task: {stored:?}");
    };
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Verdict { code: BLUE, words, .. })) if words.as_ref() == b"blue")
    );
    let goal = ctl.front.assignments.last().expect("goal resumed");
    assert!(
        goal.messages.iter().any(|entry| matches!(
            entry.kind,
            tasks::MessageKind::Result(tasks::ResultKind::Verdict { code: BLUE, .. })
        ) && entry.words.as_ref() == b"blue"
            && entry.from == tasks::Party::Task(task)),
        "goal wake carries result from task {task}: {:?}",
        goal.messages
    );
}
fn numbered_question() {
    let mut front = Joint::new(fixtures::SEED, fixtures::domain_limits());
    let chat = fixtures::question(&mut front, b"Which colour?");
    let asker = front.engine.task(chat).expect("chat").delegates[0];
    let question = front.engine.task(asker).expect("asking delegate").questions[0].number;
    let (front, root) = fixtures::tools_on(front, fixtures::SEED);
    let mut ctl = Ctl::new(front, root);
    ctl.text(&[b"inbox", b"--kind", b"questions"]);
    ctl.text(&[b"task", b"answer", chat.to_string().as_bytes(), question.to_string().as_bytes(), b"blue"]);
    assert!(
        ctl.front
            .engine
            .task(asker)
            .expect("asking delegate")
            .inbox
            .iter()
            .any(|entry| matches!(entry.kind, tasks::MessageKind::Answer { question: q } if q == question)
                && entry.words.as_ref() == b"blue")
    );
}
fn start_goal(spec: &[u8]) -> (Ctl, u64) {
    let (front, root) = fixtures::person_task_tools(fixtures::SEED);
    let mut ctl = Ctl::new(front, root);
    let started = ctl.call(
        &[b"work", b"start", b"--project", b"1", b"--way", b"goal", b"--as-allowed", spec, b"--key", b"goal"],
        None,
    );
    assert_eq!(started.status, 0, "{started:?}");
    let goal = fixtures::done_task(&started);
    (ctl, goal)
}
fn role_configuration() -> engine::Config {
    use jig_domain_authority::{Executor, Scopes};
    let mut config = temper_engine_domain_world::walking::config(fixtures::SEED);
    // The role's file provenance is read from the forge's findings watch, even with no role files.
    config.core.connectors = Box::new([fixtures::FORGE]);
    for permission in &mut config.core.seed_projects[0].policy.permissions {
        permission.connector = fixtures::FORGE;
    }
    config.core.owners = Box::new([
        config.core.owners[0].clone(),
        jig_domain_people::InitialOwner { project: 0, identity: config.core.owners[0].identity.clone() },
    ]);
    let models = config
        .core
        .settings
        .models
        .iter()
        .enumerate()
        .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
            first_read: None,
            number: u32::try_from(at).expect("bounded fixture model count") + 1,
            model: model.clone(),
            shown: None,
            description: None,
            picker: true,
            withdrawn: false,
            source: jig_domain_core::settings::ModelSource::Stock,
            estimated: false,
        })
        .collect();
    let stock = temper_engine_service_stock::stock::with_models(models, RESULT_WORDS);
    config.core.defaults.charters = stock.charters.into_iter().filter(|charter| charter.number == 13).collect();
    config.core.defaults.templates = stock.templates.into_iter().filter(|template| template.number == 7).collect();
    let ceiling = &mut config.core.defaults.rules.ceiling;
    ceiling.delegation.kinds = Box::new([Executor::Charter(13)]);
    ceiling.notes = Scopes::GOAL;
    ceiling.tools = stock.rules.ceiling.tools;
    let stock_policy = &stock.policies.get(&1).expect("stock policy").policy;
    let policy = &mut config.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds.clone_from(&ceiling.delegation.kinds);
    policy.ceiling.notes = Scopes::GOAL;
    policy.ceiling.tools = stock_policy.ceiling.tools;
    policy.roles[0].authority.delegation.kinds.clone_from(&ceiling.delegation.kinds);
    policy.roles[0].authority.notes = Scopes::GOAL;
    policy.roles[0].authority.tools = stock_policy.roles[0].authority.tools;
    let mut maintainer = policy.roles[0].clone();
    maintainer.number = jig_domain_people::Role::Maintainer.number();
    policy.roles = Box::new([policy.roles[0].clone(), maintainer]);
    config
}

pub(super) const ROLE_NOW: &str = "Tests are green.\nWaiting for a change, then check its tests.";
fn start_standing_role() -> (Ctl, u64) {
    start_standing_role_in(standing_ctl(false, None))
}
fn start_standing_role_in(mut ctl: Ctl) -> (Ctl, u64) {
    use jig_domain_contract::ops::{Batch, Op};
    use jig_domain_core::{
        documents::Document,
        reads::{Answer, Read},
    };
    use jig_domain_people as people;
    const PROJECT: u32 = 1;
    const ROLE_TEMPLATE: u32 = 7;
    const ROLE_BUDGET: u64 = 50; // 0.50 in the role's budget units.
    const CREATE_KEY: u8 = 201; // Separate from the ctl client's request keys.

    // Seed a role no file holds by sending the person's Create to the joined engine.
    let Answer::Document(document) = role_read(&mut ctl, Read::Frame) else { panic!("the owner's frame") };
    let Document::Frame(frame) = document.as_ref() else { panic!("the owner's frame document") };
    let project = frame.projects.iter().find(|row| row.project == PROJECT).expect("the owner's project");
    let template = project.templates.iter().find(|row| row.number == ROLE_TEMPLATE).expect("standing-role template");
    let people::TemplateExecutor::Charter(charter) = template.executor else { panic!("standing-role charter") };
    let tasks::Contract::Report { words } = template.contract else { panic!("standing-role report") };
    let mut ask = ctl.front.engine.chat_ask(PROJECT, b"Owns the tests");
    let Some(Op::Create { batch: Batch::People(batch) }) = ask.ops.get_mut(0) else { panic!("create fixture") };
    let [member] = batch.as_mut() else { panic!("one member to create") };
    member.executor = people::TaskExecutor::Agent { charter };
    member.contract = people::Contract::Report { words };
    member.authority.spend = ROLE_BUDGET;
    member.authority.deadline = None;
    member.authority.delegation.depth =
        member.authority.delegation.depth.saturating_sub(template.shallower.saturating_sub(1));
    member.budget = people::Budget::Named;
    member.wake = None;
    member.symbols.clone_from(&template.resources);
    member.tracked = template.tracked;
    member.label = template.label;
    member.flags = people::Flags {
        ended_by: people::EndedBy::Standing,
        conversation: template.flags.conversation,
        listed: template.flags.listed,
        retention: people::Retention::Kept,
    };
    member.cadence = template.cadence;
    let started = account_acts::party_ask(&mut ctl.front, CREATE_KEY, ask);
    let people::Outcome::Created { first, last, .. } = started else { panic!("standing-role creation: {started:?}") };
    assert_eq!(first, last, "one standing role was created");
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    (ctl, first)
}

fn parked_role_ctl() -> (Ctl, u64) {
    let (mut ctl, task) = start_standing_role();
    let row = ctl.front.engine.task(task).expect("standing task");
    assert_eq!(row.label, 3);
    assert_eq!(row.flags.ended_by, tasks::EndedBy::Standing);
    assert_eq!(row.requester, tasks::Party::Person(fixtures::PARTY));
    let run = ctl.front.assignments.last().expect("standing role assigned").clone();
    assert_eq!(run.task, task);
    let input = format!(
        r#"{{"scope":{{"kind":"goal","project":1,"goal":{task}}},"description":"now","headline":"Tests are green.","body":"Waiting for a change, then check its tests."}}"#
    );
    let (answer, failed) =
        temper_engine_domain_world::host_tool::host_tool(&mut ctl.front.engine, &run, 1, b"note", input.as_bytes());
    assert!(!failed, "{}", String::from_utf8_lossy(&answer));
    ctl.front.engine.answer(WORKER, task, run.attempt, 0, tasks::End::Parked, engine::Parts::none());
    ctl.front.engine.settle();
    assert!(ctl.front.engine.task(task).is_some(), "parking does not finish the role");
    (ctl, task)
}
pub(super) fn parked_role() -> (Joint, u64) {
    let (ctl, task) = parked_role_ctl();
    (ctl.front, task)
}
/// A printed link for a second person who may talk to the owner's standing role.
pub(super) fn role_for_maintainer(limits: &temper_client_domain::Limits) -> (Joint, u64) {
    use jig_client_kit::harness::ClientId;
    const SUBJECT: u64 = 8;
    let (mut ctl, task) = parked_role_ctl();
    let maintainer = sign_in_stranger(&mut ctl);
    assert_ne!(maintainer, fixtures::PARTY);
    let mut front = ctl.front;
    front.add_project_role(ClientId(0), maintainer, 1, jig_domain_people::Role::Maintainer);
    front.offer_printed_link_as(
        *limits,
        &role_configuration(),
        jig_domain_people::Identity {
            key: temper_engine_domain_forge::user_key(1, SUBJECT),
            login: b"other".as_slice().into(),
            name: b"Other".as_slice().into(),
        },
    );
    (front, task)
}

#[test]
fn a_person_starts_a_standing_role_that_writes_now_and_reads_it_next_run() {
    let (mut ctl, task) = parked_role_ctl();
    let attempt = ctl.front.engine.task(task).expect("parked role").attempt;
    ctl.text(&[b"task", b"message", task.to_string().as_bytes(), b"A change landed", b"--key", b"wake-role"]);
    let next = ctl.front.assignments.last().expect("standing role woken").clone();
    assert_eq!(next.task, task);
    assert!(next.attempt > attempt);
    assert!(next.sections.iter().any(|section| {
        matches!(&section.body, engine::BriefBody::Text(text) if skein_lib::bytes::find(text, ROLE_NOW.as_bytes()).is_some())
    }), "next brief: {:?}", next.sections);
    let shown = ctl.text(&[b"role", b"show", task.to_string().as_bytes()]);
    assert!(shown.contains(ROLE_NOW));
}

const TEST_RULES: &[u8] = b".temper/charters/tests.md";
const TEST_CHARTER: &[u8] = b"+++\nsettings = 'standing-role'\n+++\nOwns the tests.\n";
const TEST_ROLE: &[u8] = b"charter = 'tests'\nbrief = 'Owns the tests'\nbudget = '0.50'\nways = ['change']\n";

pub(super) fn adopt_file_role(front: &mut Joint, file: &[u8]) -> u64 {
    const PROJECT: u32 = 1;
    const REPOSITORY: u32 = 7; // acme/shop in the joined world's change fixture.
    fixtures::adopt_stock_ways(
        front,
        &[
            (REPOSITORY, TEST_RULES, TEST_CHARTER),
            (REPOSITORY, b".temper/roles/tests.toml", file),
            (REPOSITORY, b".temper/landing.toml", b"[landing]\nby = 'queue'\nsign_off = false\n"),
        ],
    );
    let revision = front.engine.root.project_temper_revision(PROJECT).expect("adopted home revision");
    let [role] = revision.roles.as_ref() else { panic!("one role, at {revision:?}") };
    role.task
}

fn file_role_ctl() -> (Ctl, u64) {
    let mut front = Joint::with_standing_rule_change(fixtures::SEED, &fixtures::domain_limits());
    let task = adopt_file_role(&mut front, TEST_ROLE);
    let (front, root) = fixtures::tools_on(front, fixtures::SEED);
    (Ctl::new(front, root), task)
}

// domain/agent/standing.md, 7: the person, tools and scripted role share the real engine.
#[test]
fn a_person_talks_with_a_role_lands_its_rule_and_leaves() {
    use jig_domain_core::reads::{Answer, PageRow, Read};
    const NOW: &str = "Discussed flaky labels; waiting for the rule change.";
    const RULE: &str = "Label flaky tests.";
    let (mut ctl, task) = file_role_ctl();
    let initial = ctl.front.assignments.last().expect("initial run").clone();
    role_park(&mut ctl, &initial);
    let first = pending_talk(&mut ctl, task, b"From now on, label flaky tests.", b"talk-rule");
    let run = ctl.front.assignments.last().expect("talk assigned").clone();
    assert!(run.messages.iter().any(|word| word.words.as_ref() == b"From now on, label flaky tests."));
    assert_ne!(run.attempt, initial.attempt);
    assert!(run.transcript.is_empty(), "a talk begins fresh");
    role_turn(&mut ctl, &run, b"Add it to my rules?");
    role_now(&mut ctl, &run, NOW);
    role_park(&mut ctl, &run);
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    assert_eq!(role_reply(&ctl, first), "Add it to my rules?\n");

    let second = pending_talk(&mut ctl, task, b"Yes, add it.", b"talk-yes");
    let resumed = ctl.front.assignments.last().expect("talk resumed").clone();
    assert_eq!(resumed.conversation, run.conversation);
    assert!(!resumed.transcript.is_empty(), "later words resume the talk");
    assert!(resumed.messages.iter().any(|word| word.words.as_ref() == b"Yes, add it."));
    let input = br#"{"way":"change","words":"Label flaky tests\n\nAdd the rule to .temper/charters/tests.md as agreed in our talk."}"#;
    let (started, failed) =
        temper_engine_domain_world::host_tool::host_tool(&mut ctl.front.engine, &resumed, 11, b"start", input);
    let started = std::str::from_utf8(&started).expect("start answer text");
    assert!(!failed, "{started}");
    let change = started.trim().strip_prefix("Delegated tasks: ").expect("change started").parse().unwrap();
    let child = ctl.front.engine.task(change).expect("role's change");
    assert_eq!(child.requester, tasks::Party::Task(task));
    assert!(skein_lib::bytes::find(&child.spec.words, TEST_RULES).is_some());
    let reply = format!("I started change {change}; you can review and land it to add the rule.");
    role_turn(&mut ctl, &resumed, reply.as_bytes());
    role_now(&mut ctl, &resumed, NOW);
    role_park(&mut ctl, &resumed);
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    assert_eq!(role_reply(&ctl, second), format!("{reply}\n"));
    let charter = [TEST_CHARTER, RULE.as_bytes(), b"\n"].concat();
    land_rule_change(&mut ctl, change, &charter);

    let third = pending_talk(&mut ctl, task, b"What rule do you follow?", b"talk-fresh");
    let fresh = ctl.front.assignments.last().expect("fresh rules run").clone();
    assert_ne!(fresh.conversation, resumed.conversation);
    assert!(fresh.transcript.is_empty());
    assert!(fresh.run.policy.instructions.windows(RULE.len()).any(|part| part == RULE.as_bytes()));
    assert!(fresh.sections.iter().any(|section| matches!(&section.body, engine::BriefBody::Text(text) if text.windows(NOW.len()).any(|part| part == NOW.as_bytes()))));
    role_turn(&mut ctl, &fresh, RULE.as_bytes());
    role_park(&mut ctl, &fresh);
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    assert_eq!(role_reply(&ctl, third), format!("{RULE}\n"));
    let shown = ctl.text(&[b"role", b"show", task.to_string().as_bytes()]);
    assert!(shown.contains("talking with you since"), "{shown}");
    let left = ctl.text(&[b"role", b"talk", task.to_string().as_bytes(), b"--leave", b"--key", b"leave-talk"]);
    assert_eq!(left, format!("left: task {task}\n"));
    let shown = ctl.text(&[b"role", b"show", task.to_string().as_bytes()]);
    assert!(!shown.contains("talking with"), "{shown}");
    let mut before = None;
    let mut rules = false;
    let mut ended = false;
    let mut left = false;
    loop {
        let Answer::Page(page) = role_read(&mut ctl, Read::Activity { task, before }) else { panic!("activity") };
        rules |= page.rows.iter().any(|row| matches!(row, PageRow::Activity { line, .. } if matches!(line.line, tasks::Line::SessionEnded { end: tasks::SessionEnd::Rules, .. })));
        ended |= page.rows.iter().any(|row| matches!(row, PageRow::Activity { line, .. } if matches!(line.line, tasks::Line::TalkEnded { lapsed: false, .. })));
        left |= page.rows.iter().any(|row| matches!(row, PageRow::Activity { line, .. } if matches!(line.line, tasks::Line::SessionEnded { end: tasks::SessionEnd::Left, .. })));
        before = page.next;
        if before.is_none() {
            break;
        }
    }
    assert!(rules, "the landed rule ends its session");
    assert!(ended, "leaving ends the talk");
    assert!(left, "leaving ends its session");
}
fn land_rule_change(ctl: &mut Ctl, change: u64, charter: &[u8]) {
    use temper_engine_domain_forge::change_way::way_gate_number;
    fixtures::finish_change_file(&mut ctl.front, change, TEST_RULES, charter);
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    for gate in [fixtures::DEPLOYMENT_REVIEW_GATE, way_gate_number(0)] {
        let review = fixtures::running_review(&ctl.front, change, gate);
        assert_eq!(review.executor(), tasks::Executor::Agent { charter: 4 });
        let run = ctl
            .front
            .assignments
            .iter()
            .rfind(|run| run.task == review.number && run.attempt == review.attempt && run.run.policy.inspect)
            .expect("review assigned with inspection rights");
        ctl.front.engine.answer(
            WORKER,
            run.task,
            run.attempt,
            0,
            tasks::End::Finished {
                result: tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 1,
                    fields: Box::new([]),
                    words: b"Approved".as_slice().into(),
                },
                cancel_delegates: false,
            },
            engine::Parts::none(),
        );
        account_acts::settle(&mut ctl.front, &mut ctl.root);
    }
    let state = ctl.front.engine.store.change(change).map(|row| row.change.state);
    assert!(
        matches!(state, Some(temper_engine_domain_forge_change::State::Landed { .. })),
        "the rule change: {state:?}"
    );
    // The forge records the merge before the task closes (domain/after-landing.md, 6).
    while ctl.front.engine.task(change).is_some() {
        let driver = &ctl.front.engine;
        let at = driver.root.next_deadline(&driver.env).expect("engine deadline until the rule change closes");
        advance_standing_world(&mut ctl.front, Wall::from_nanos(at.as_nanos()));
    }
}

#[test]
fn a_person_gets_each_delayed_reply_to_their_role_talks() {
    let (mut ctl, task) = start_standing_role();
    let initial = ctl.front.assignments.last().expect("initial run").clone();
    role_park(&mut ctl, &initial);

    let first = pending_talk(&mut ctl, task, b"What passed?", b"talk-passed");
    let run = ctl.front.assignments.last().expect("talk assigned").clone();
    let reading_first = ctl.front.engine.task(task).expect("first words").last_message;
    let second = pending_talk(&mut ctl, task, b"What failed?", b"talk-failed");
    assert!(ctl.front.engine.task(task).expect("second words").last_message > reading_first);

    role_turn_reading(&mut ctl.front, &run, reading_first, b"The focused suite passed.");
    assert_eq!(ctl.front.engine.task(task).expect("first turn committed").turn(), 1);
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    assert!(ctl.root.agent().printed(second).is_none(), "the first turn has not read the second words");
    role_turn(&mut ctl, &run, b"No tests failed.");
    role_park(&mut ctl, &run);
    account_acts::settle(&mut ctl.front, &mut ctl.root);
    assert_eq!(
        (role_reply(&ctl, first).as_str(), role_reply(&ctl, second).as_str()),
        ("The focused suite passed.\n", "No tests failed.\n"),
    );
}

fn pending_talk(ctl: &mut Ctl, task: u64, words: &[u8], key: &[u8]) -> u32 {
    let Parsed::Call { call, json } =
        temper_client_tools::table::parse(&[b"role", b"talk", task.to_string().as_bytes(), words, b"--key", key])
            .expect("talk call")
    else {
        panic!("call")
    };
    ctl.number += 1;
    account_acts::event(&mut ctl.front, &mut ctl.root, Event::Call { number: ctl.number, call, json, value: None });
    assert!(ctl.root.agent().printed(ctl.number).is_none(), "talk waits for the role");
    ctl.number
}
fn role_reply(ctl: &Ctl, number: u32) -> String {
    let printed = ctl.root.agent().printed(number).expect("role replied");
    assert_eq!(printed.status, 0, "{printed:?}");
    String::from_utf8(printed.stdout.to_vec()).expect("reply UTF-8")
}
fn role_now(ctl: &mut Ctl, run: &engine::Assignment, words: &str) {
    use jig_domain_core::reads::{Answer, PageRow, Read};
    let Answer::Page(page) = role_read(
        ctl,
        Read::ScopedNotes {
            scope: jig_domain_notes::Scope::Goal { project: 1, goal: run.task },
            description: Some(b"now".as_slice().into()),
            from: None,
        },
    ) else {
        panic!("Now notes")
    };
    let revise = match page.rows.get(0) {
        Some(PageRow::Note(note)) => format!(r#", "name":{},"recalled":{}"#, note.number, note.revision),
        None => String::new(),
        Some(row) => panic!("Now note: {row:?}"),
    };
    let input = format!(
        r#"{{"scope":{{"kind":"goal","project":1,"goal":{}}},"description":"now","headline":"{words}","body":""{revise}}}"#,
        run.task
    );
    let (answer, failed) =
        temper_engine_domain_world::host_tool::host_tool(&mut ctl.front.engine, run, 20, b"note", input.as_bytes());
    assert!(!failed, "{}", String::from_utf8_lossy(&answer));
}
fn role_turn(ctl: &mut Ctl, run: &engine::Assignment, words: &[u8]) {
    role_turn_in(&mut ctl.front, run, words);
}
pub(super) fn scripted_talk_reply(front: &mut Joint, task: u64, words: &[u8]) {
    let run = front.assignments.last().expect("talk assigned to the scripted model").clone();
    assert_eq!(run.task, task);
    role_turn_in(front, &run, words);
    let spent = front.engine.task(task).expect("standing role").run_spent();
    front.engine.answer(WORKER, task, run.attempt, spent, tasks::End::Parked, engine::Parts::none());
    front.engine.settle();
}
fn role_turn_in(front: &mut Joint, run: &engine::Assignment, words: &[u8]) {
    // A live run also reads words delivered after its assignment, such as after the rules move.
    let read = front.engine.task(run.task).expect("role run").last_message;
    role_turn_reading(front, run, read, words);
}
fn role_turn_reading(front: &mut Joint, run: &engine::Assignment, read: u64, words: &[u8]) {
    use temper_engine_domain_world::protocol;
    let task = front.engine.task(run.task).expect("role run");
    let number = task.turn() + 1;
    let spent = task.run_spent().max(3);
    let mut turn = temper_worker_domain_world::protocol::session_turn(number, spent, words.len(), number == 1);
    turn.messages[0].content = Box::new([smith_domain_session::llm::Block::Text { text: words.into(), replay: None }]);
    let body = smith_protocol_channel::encode_turn(
        &turn,
        &smith_transcript::CEILINGS,
        &temper_worker_domain_world::protocol::endpoints(),
    )
    .expect("role reply encodes");
    front.engine.send(protocol::turn(WORKER, run.task, run.attempt, number, spent, Some(read), &body));
    front.engine.settle();
}
fn role_park(ctl: &mut Ctl, run: &engine::Assignment) {
    let spent = ctl.front.engine.task(run.task).expect("standing role").run_spent();
    ctl.front.engine.answer(WORKER, run.task, run.attempt, spent, tasks::End::Parked, engine::Parts::none());
    ctl.front.engine.settle();
}

fn role_read(ctl: &mut Ctl, read: jig_domain_core::reads::Read) -> jig_domain_core::reads::Answer {
    const REPLY: skein_lib::Token = skein_lib::Token::new(2004);
    let driver = &mut ctl.front.engine;
    let sign_in = driver
        .store
        .rows
        .values()
        .find_map(|record| {
            if let engine::Record::Core(jig_domain_core::Record::People(jig_domain_people::Stored::SignIn {
                number,
                person: fixtures::PARTY,
                ..
            })) = record
            {
                Some(*number)
            } else {
                None
            }
        })
        .expect("owner's durable sign-in");
    driver.send(engine::Event::Party(engine::PartyInput::Read {
        reply_to: skein_lib::ReplyTo::new(REPLY),
        sign_in,
        read: Box::new(read),
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let engine::Delivery::Read { reply, answer } = delivery
                && *reply == skein_lib::ReplyTo::new(REPLY)
            {
                return Some(answer.clone());
            }
            None
        })
        .expect("role read answered")
}

// Template 7's first turn, Monday 2026-12-07 06:00 UTC (domain/agent/standing.md, 2).
const STOCK_TURN: Wall = Wall::from_nanos(1_796_623_200_000_000_000);

#[test]
fn a_stock_owners_standing_role_reports_at_its_cadence() {
    use jig_domain_core::{
        documents::Document,
        reads::{Answer, Read},
    };
    const REPORT: &str = "This week: tests landed; chose focused checks for my owner; waiting on CI; spent 2.";
    let (mut ctl, task) = parked_stock_role();
    advance_standing_world(&mut ctl.front, STOCK_TURN);
    let run = ctl.front.assignments.last().expect("cadence assignment").clone();
    assert_cadence_run(&ctl, task, &run, STOCK_TURN);
    let input =
        format!(r#"{{"scope":{{"kind":"goal","project":1,"goal":{task}}},"description":"report","body":"{REPORT}"}}"#);
    let (answer, failed) =
        temper_engine_domain_world::host_tool::host_tool(&mut ctl.front.engine, &run, 1, b"note", input.as_bytes());
    assert!(!failed, "{}", String::from_utf8_lossy(&answer));
    let Answer::Document(document) = role_read(&mut ctl, Read::Task { task }) else { panic!("role document") };
    let Document::Task(document) = document.as_ref() else { panic!("task document") };
    assert!(document.subscriptions.is_empty(), "the cadence does not set a timer subscription");
    let shown = ctl.text(&[b"role", b"show", task.to_string().as_bytes(), b"--report"]);
    assert!(shown.contains("report: note "), "{shown}");
    assert!(shown.lines().any(|line| line == REPORT), "{shown}");
}

#[test]
fn a_stock_roles_missed_turn_is_taken_once_across_restarts() {
    // Stop before Monday's turn and reopen one minute after it.
    const REOPEN: Wall = Wall::from_nanos(1_796_623_260_000_000_000);
    let (mut ctl, task) = parked_stock_role();
    restart_standing_engine(&mut ctl, REOPEN);
    let run = ctl.front.engine.last_assignment();
    assert_cadence_run(&ctl, task, &run, STOCK_TURN);
    role_turn_reading(&mut ctl.front, &run, run.messages[0].number, b"This week's report is ready.");
    role_park(&mut ctl, &run);

    restart_standing_engine(&mut ctl, REOPEN);
    let driver = &ctl.front.engine;
    let parked = driver.task(task).expect("restored role");
    assert_eq!(parked.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(parked.inbox.is_empty(), "the taken turn was not delivered again");
    assert!(!driver.delivered.iter().any(|delivery| matches!(
        delivery, engine::Delivery::Assigned { assignment, .. } if assignment.task == task
    )));
}

#[test]
fn a_person_amends_a_standing_roles_cadence_and_replaces_its_next_turn() {
    // Sunday at nine is already past at the decision, so the first new turn is Monday at nine.
    const DAILY: &[u8] = b"2026-12-06T09:00Z/1d";
    const DAILY_TURN: Wall = Wall::from_nanos(1_796_634_000_000_000_000);
    let (mut ctl, task) = parked_stock_role();
    let revision = ctl.front.engine.task(task).expect("standing role").revisions.spec.to_string();
    let number = task.to_string();
    let printed = ctl.text(&[
        b"task",
        b"amend",
        number.as_bytes(),
        b"--rev",
        revision.as_bytes(),
        b"--cadence",
        DAILY,
        b"daily at nine",
    ]);
    assert_eq!(printed, format!("done: task {task}, amend\n"));
    let run = ctl.front.assignments.last().expect("amendment wakes the role").clone();
    role_turn(&mut ctl, &run, b"I will report at nine each day.");
    role_park(&mut ctl, &run);

    let assignments = ctl.front.assignments.len();
    advance_standing_world(&mut ctl.front, STOCK_TURN);
    assert_eq!(ctl.front.assignments.len(), assignments, "the former Monday turn wakes nothing");

    advance_standing_world(&mut ctl.front, DAILY_TURN);
    assert_eq!(ctl.front.assignments.len(), assignments + 1);
    let run = ctl.front.assignments.last().expect("daily cadence wakes the role");
    assert_cadence_run(&ctl, task, run, DAILY_TURN);
}

fn parked_stock_role() -> (Ctl, u64) {
    // Sign in one second before the turn, within the world's sign-in lifetime.
    const BEFORE_TURN: Wall = Wall::from_nanos(1_796_623_199_000_000_000);
    let (mut ctl, task) = start_standing_role_in(standing_ctl(false, Some(BEFORE_TURN)));
    let initial = ctl.front.assignments.last().expect("standing role assigned").clone();
    role_park(&mut ctl, &initial);
    (ctl, task)
}

fn assert_cadence_run(ctl: &Ctl, task: u64, run: &engine::Assignment, turn: Wall) {
    let driver = &ctl.front.engine;
    let row = driver.task(task).expect("standing role");
    assert_eq!(
        row.run().expect("standing run").reasons,
        tasks::Reasons::CADENCE,
        "role at {:?}: {:?}",
        row.phase,
        row.cadence(),
    );
    assert_eq!(run.task, task);
    assert_eq!(run.attempt, row.attempt);
    let [message] = run.messages.as_ref() else { panic!("one cadence message, got {:?}", run.messages) };
    assert_eq!(message.kind, tasks::MessageKind::Cadence { turn });
}

fn restart_standing_engine(ctl: &mut Ctl, wall: Wall) {
    use temper_engine_domain_world::direct::Driver;
    let driver = &mut ctl.front.engine;
    *driver = Driver::from_store_at(driver.store.fork(), driver.restart_configuration(), &driver.env.limits, wall);
    driver.settle();
    standing_worker(driver);
}

fn sign_in_stranger(ctl: &mut Ctl) -> u64 {
    const REPLY: skein_lib::Token = skein_lib::Token::new(2003);
    let driver = &mut ctl.front.engine;
    // A held person without a project role reaches executor permission admission.
    driver.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: skein_lib::ReplyTo::new(REPLY),
        identity: jig_domain_people::Identity {
            key: temper_engine_domain_forge::user_key(1, 8_u64),
            login: b"stranger".as_slice().into(),
            name: b"Stranger".as_slice().into(),
        },
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            engine::Delivery::WebReply { to, reply: jig_domain_people::Reply::SignedIn { person, .. } }
                if *to == skein_lib::ReplyTo::new(REPLY) =>
            {
                Some(*person)
            }
            _ => None,
        })
        .expect("stranger signed in")
}
#[test]
fn a_person_answers_a_delegated_choice_and_wakes_its_goal() {
    let (mut ctl, goal) = start_goal(b"Ask me a colour");
    let child = delegate(&mut ctl, goal, 28);
    answer_choice(&mut ctl, child, b"colour-28");
    // Take the first result before parking again; otherwise that unread wake can start the next run.
    let run = ctl.front.assignments.last().expect("goal resumed after the first answer").clone();
    let read = run.messages.last().expect("assignment carries the first answer").number;
    role_turn_reading(&mut ctl.front, &run, read, b"Blue, noted. Ask again.");
    let child = delegate(&mut ctl, goal, 37);
    answer_choice(&mut ctl, child, b"colour-37");
    numbered_question();
}

// temper/docs/design/domain/agent/agents.md, 2.
#[test]
fn a_person_started_goal_asks_its_person_and_no_stranger() {
    // start_goal creates one root task; a refusal adds no live or ended child.
    const ROOT_TASKS: usize = 1;
    const COMPLETION: u32 = 28;
    const REPORT_WORDS: u32 = 4096;
    const QUESTION: &[u8] = b"Which colour?\n\nChoose the colour.\nSaw: Both fit.\nChoice: Blue (recommended)";
    const ANSWER: &[u8] = b"Use blue";
    // A missing fixed address uses the signed-in stranger's allocated person number.
    for (fixed_address, refusal) in [
        (Some(tasks::PersonAddress::Person(fixtures::PARTY)), None),
        (Some(tasks::PersonAddress::Role(1)), Some("missing executor permission")),
        (None, Some("Refused: executor")),
    ] {
        let (mut ctl, goal) = start_goal(b"Ask me a colour");
        let no_role = sign_in_stranger(&mut ctl);
        let address = fixed_address.unwrap_or(tasks::PersonAddress::Person(no_role));
        let driver = &mut ctl.front.engine;
        let attempt = driver.task(goal).expect("running goal").attempt;
        let mut child = temper_engine_domain_world::fixtures::report_delegate(QUESTION, Box::new([]));
        child.executor = tasks::Executor::Person(address);
        child.contract = tasks::Contract::Report { words: REPORT_WORDS };
        child.authority.tools = tasks::Tools(0);
        child.authority.budget.spend = 0;
        child.wake = None;
        driver.call(
            WORKER,
            goal,
            attempt,
            u64::from(COMPLETION),
            engine::Call {
                completion: COMPLETION,
                position: 1,
                tool: engine::Tool::Delegate { batch: Box::new([child]) },
            },
        );
        driver.settle();
        let answer = driver.answered(u64::from(COMPLETION)).expect("delegation answered");
        if let Some(refusal) = refusal {
            let rendered = temper_engine_smith::answer_for_tool(
                answer,
                b"delegate",
                REPORT_WORDS,
                temper_engine_smith::ForgeReadBounds::STOCK,
            );
            assert!(rendered.error());
            assert!(String::from_utf8_lossy(rendered.text()).contains(refusal), "{address:?}: {rendered:?}");
            assert!(driver.task(goal).expect("goal").delegates.is_empty(), "refusal makes no task");
            assert_eq!(
                driver
                    .store
                    .rows
                    .values()
                    .filter(|record| matches!(
                        record,
                        engine::Record::Core(jig_domain_core::Record::Tasks(
                            tasks::Stored::Live(_) | tasks::Stored::Ended(_)
                        ))
                    ))
                    .count(),
                ROOT_TASKS
            );
            continue;
        }
        let engine::CallAnswer::Delegated(children) = answer else { panic!("person delegation: {answer:?}") };
        let child = children[0].task;
        assert_eq!(driver.task(child).expect("person task").requester, tasks::Party::Task(goal));
        driver.answer(WORKER, goal, attempt, 0, tasks::End::Parked, engine::Parts::none());
        driver.settle();
        let revision = driver.task(child).expect("person task").revisions.person.to_string();
        ctl.text(&[
            b"task",
            b"answer",
            child.to_string().as_bytes(),
            b"--rev",
            revision.as_bytes(),
            ANSWER,
            b"--key",
            b"colour",
        ]);
        let stored =
            ctl.front.engine.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(child))));
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = stored else {
            panic!("completed person task: {stored:?}");
        };
        assert!(
            matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. })) if words.as_ref() == ANSWER)
        );
        let resumed = ctl.front.assignments.last().expect("goal resumed");
        assert_eq!(resumed.task, goal);
        assert!(resumed.attempt > attempt);
        assert!(
            resumed.messages.iter().any(|entry| matches!(
                entry.kind,
                tasks::MessageKind::Result(tasks::ResultKind::Report { .. })
            ) && entry.words.as_ref() == ANSWER
                && entry.from == tasks::Party::Task(child)),
            "goal wake: {:?}",
            resumed.messages
        );
    }
}

#[test]
fn a_reason_past_its_choice_names_the_bound() {
    let (mut ctl, goal) = start_goal(b"Ask me a colour");
    let child = delegate(&mut ctl, goal, 28);
    let number = child.to_string();
    ctl.text(&[b"task", b"take", number.as_bytes(), b"--key", b"take-colour"]);
    let revision = ctl.front.engine.task(child).expect("person task").revisions.person.to_string();
    let reason = vec![b'x'; usize::try_from(RESULT_WORDS).expect("reason bound") + 1];
    let refused =
        ctl.call(&[b"task", b"answer", number.as_bytes(), b"--rev", revision.as_bytes(), b"1", &reason], None);
    assert_eq!(refused.status, 2);
    assert_eq!(
        refused.stderr.as_ref(),
        format!("task answer: Limit reached: task {child}'s reason for choice 1 is at most 128 bytes\n").as_bytes()
    );
    assert!(ctl.front.engine.task(child).expect("refused task stays live").person_answer().is_none());
    let reason = &reason[..usize::try_from(RESULT_WORDS).expect("reason bound")];
    ctl.text(&[b"task", b"answer", number.as_bytes(), b"--rev", revision.as_bytes(), b"1", reason]);
    let stored =
        ctl.front.engine.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(child))));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = stored else {
        panic!("completed person task: {stored:?}");
    };
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Verdict { code: BLUE, words, .. })) if words.as_ref() == reason)
    );
}

#[test]
fn a_choice_for_a_report_names_words_and_leaves_the_task_live() {
    const REPORT_WORDS: u32 = 4096;
    let (mut ctl, goal) = start_goal(b"Ask me a colour");
    let child = delegate_contract(&mut ctl, goal, 28, tasks::Contract::Report { words: REPORT_WORDS });
    let number = child.to_string();
    ctl.text(&[b"task", b"take", number.as_bytes(), b"--key", b"take-colour"]);
    let revision = ctl.front.engine.task(child).expect("person task").revisions.person.to_string();
    let refused =
        ctl.call(&[b"task", b"answer", number.as_bytes(), b"--rev", revision.as_bytes(), b"1", b"blue"], None);
    assert_eq!(refused.status, 2);
    assert_eq!(refused.stderr.as_ref(), format!("task answer: Limit reached: task {child} takes words, at most {REPORT_WORDS} bytes, not a choice\nanswer instead: task answer {child} --rev {revision} TEXT\n").as_bytes());
    assert!(ctl.front.engine.task(child).expect("refused task stays live").person_answer().is_none());
    ctl.text(&[b"task", b"answer", number.as_bytes(), b"--rev", revision.as_bytes(), b"blue"]);
    let stored =
        ctl.front.engine.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(child))));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = stored else {
        panic!("completed person task: {stored:?}");
    };
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. })) if words.as_ref() == b"blue")
    );
    assert!(ctl.front.engine.task(child).is_none());
}

fn result_projections(ctl: &mut Ctl, goal: u64, child: u64) {
    let assignment = ctl.front.assignments.last().expect("goal resumed");
    let word = assignment.messages.iter().find(|word| word.from == tasks::Party::Task(child)).expect("result wake");
    let wake = String::from_utf8(engine::inbox_words(goal, word).into_vec()).expect("wake UTF-8");
    assert!(wake.contains("verdict 2") && wake.contains("bold"), "rendered wake: {wake}");
    let attempt = ctl.front.engine.task(goal).expect("resumed goal").attempt;
    let completion = 39;
    ctl.front.engine.call(
        WORKER,
        goal,
        attempt,
        u64::from(completion),
        engine::Call {
            completion,
            position: 1,
            tool: engine::Tool::ReadTask { task: child, field: jig_domain_core::reads::TaskTextField::Result, from: 0 },
        },
    );
    ctl.front.engine.settle();
    let read = ctl.front.engine.answered(u64::from(completion)).expect("retained result read");
    let answer = temper_engine_smith::answer(read);
    let text = String::from_utf8_lossy(answer.text());
    assert!(text.contains("Verdict: 2") && text.contains("Result from 0:\nbold"), "host read: {text}");
    let activity = ctl.text(&[b"task", b"activity", goal.to_string().as_bytes()]);
    assert!(activity.contains("verdict 2") && activity.contains("bold"), "activity: {activity}");
    let shown = ctl.text(&[b"task", b"show", child.to_string().as_bytes()]);
    assert!(shown.contains("verdict 2") && shown.contains("bold"), "completed task: {shown}");
}
#[test]
fn a_person_choice_code_reaches_the_asker_and_ctl() {
    let (mut ctl, goal) = start_goal(b"Choose a style");
    let child = delegate_choices(&mut ctl, goal, 28, &[2, 3]);
    let number = child.to_string();
    ctl.text(&[b"task", b"take", number.as_bytes(), b"--key", b"take-style"]);
    let words: &[&[u8]] = &[b"task", b"answer", number.as_bytes(), b"--rev", b"0", b"2", b"bold", b"--key", b"style"];
    ctl.text(words);
    let assignments = ctl.front.assignments.len();
    ctl.text(words);
    assert_eq!(ctl.front.assignments.len(), assignments, "keyed replay starts no new goal run");
    let stored =
        ctl.front.engine.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(child))));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = stored else {
        panic!("completed person task: {stored:?}");
    };
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Verdict { code: 2, words, .. })) if words.as_ref() == b"bold")
    );
    assert!(ctl.front.engine.task(child).is_none(), "result read uses retained row");
    result_projections(&mut ctl, goal, child);
}

fn standing_ctl(budgets_on: bool, wall: Option<Wall>) -> Ctl {
    use temper_client_world::front::engine_limits;
    use temper_engine_domain_world::store::Store;
    let mut bounds = engine_limits();
    bounds.tasks.charters = 13;
    bounds.people.initial_owners = 2;
    bounds.authority.roles = 2;
    // Start, three talks, the rule's acceptance and leaving each retain an answer.
    bounds.people.requests = 6;
    // Keep room for the talk's unread words and its proposal's decision reservation.
    bounds.tasks.inbox_bytes = bounds.tasks.message_bytes * bounds.tasks.inbox_messages;
    bounds.journal.run_bytes = 16_384;
    let make = if budgets_on { Joint::with_engine_budgets_on } else { Joint::with_engine };
    let mut front = make(
        fixtures::SEED,
        &fixtures::domain_limits(),
        Store::with_limits(&bounds),
        [role_configuration(), role_configuration()],
        &bounds,
        1,
    );
    if let Some(wall) = wall {
        advance_standing_world(&mut front, wall);
    }
    let (mut front, root) = fixtures::tools_on(front, fixtures::SEED);
    front.engine.send(engine::Event::Worker(engine::WorkerInput::Link { channel: WORKER, link: engine::Link::Lost }));
    front.engine.settle();
    standing_worker(&mut front.engine);
    Ctl::new(front, root)
}
fn advance_standing_world(front: &mut Joint, wall: Wall) {
    use jig_client_kit::harness::Front;
    front.engine.fire_at(skein_lib::Duration::from_nanos(wall.as_nanos()));
    front.engine.settle();
    let _callbacks = front.poll(Time::from_nanos(wall.as_nanos()), wall);
}
fn standing_worker(driver: &mut temper_engine_domain_world::direct::Driver) {
    let mut hello = temper_engine_domain_world::protocol::hello_slots(WORKER, 1, Box::new([]));
    if let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut hello
    {
        hello.bounds.time = skein_lib::Duration::from_secs(28_800);
        hello.bounds.turns = 800;
        hello.bounds.message_bytes = driver.env.limits.tasks.message_bytes;
    }
    driver.send(hello);
    driver.settle();
}
#[test]
fn a_started_standing_role_has_its_budget_on_how_work_runs() {
    let (mut ctl, _) = start_standing_role_in(standing_ctl(true, None));
    account_acts::reopen(&mut ctl.front, &mut ctl.root, temper_client_domain::Address::Settings { project: 1 });
    let root = ctl.root.person();
    let words = fixtures::phrasebooks(&fixtures::domain_limits());
    let bounds = fixtures::view_bounds(&fixtures::domain_limits(), &words);
    let mut view = temper_client_view::View::new(&bounds, &fixtures::domain_limits(), words, fixtures::FORGE);
    temper_client_view::build(&mut view, root, Wall::EPOCH, &mut skein_lib::Queue::uncapped());
    let nodes = view.tree().nodes();
    let row = nodes
        .iter()
        .position(|node| node.styles.as_slice().contains(&temper_client_view::look::HOW_ROW))
        .expect("standing row");
    let end = row + usize::try_from(nodes[row].size).expect("row size");
    let row = &nodes[row..end];
    for name in [b"Owns the tests".as_slice(), b"50"] {
        assert!(row.iter().any(|node| node.name.as_deref() == Some(name)), "missing {}", String::from_utf8_lossy(name));
    }
    assert!(row.iter().any(|node| {
        node.name
            .as_deref()
            .is_some_and(|name| name.starts_with("a standing role · ".as_bytes()) && name.ends_with(b" left"))
    }));
}

// client/pages/task.md, 4: the page and ctl share R3's scripted standing worker.
#[test]
fn a_person_talks_on_the_roles_page_reads_its_run_reply_and_leaves() {
    use jig_client_kit::harness::{Settings, Until, World};
    use skein_fake_person::{Find, Step};
    use skein_ui::Role;
    use skein_world::domain::Verdict;
    use temper_client_domain::Address;
    use temper_client_world::app::Temper;
    const WORDS: &[u8] = b"From now on, reproduce a flake twice before routing it.";
    let (ctl, task) = parked_role_ctl();
    let mut world: World<Temper, Joint> = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        ctl.front,
    );
    world.randomness(0, 0, 0);
    let reader = world.client(fixtures::PARTY, Address::Task { task });
    world.person(
        reader,
        vec![
            Step::See { find: Find::exactly_named(Role::TextArea, b"Talk"), within: fixtures::WITHIN },
            Step::Type { find: Find::exactly_named(Role::TextArea, b"Talk"), words: WORDS.into() },
            Step::Press { find: Find::exactly_named(Role::Button, b"Send") },
            Step::See { find: Find::text(WORDS), within: fixtures::WITHIN },
            Step::See { find: Find::text(b"Talk opened by party"), within: fixtures::WITHIN },
            Step::See { find: Find::exactly_named(Role::Button, b"Leave"), within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert_eq!(world.front().engine.task(task).unwrap().talk().unwrap().party, fixtures::PARTY);
    let run = world.front().assignments.last().expect("talk wakes a run").clone();
    assert!(run.messages.iter().any(|message| message.words.as_ref() == WORDS));
    role_turn_in(world.front(), &run, b"Add it to my rules?");
    let spent = world.front().engine.task(task).unwrap().run_spent();
    world.front().engine.answer(WORKER, task, run.attempt, spent, tasks::End::Parked, engine::Parts::none());
    world.front().engine.settle();
    world.person(
        reader,
        vec![
            Step::See { find: Find::text(b"Add it to my rules?"), within: fixtures::WITHIN },
            Step::See { find: Find::text(WORDS), within: fixtures::WITHIN },
            Step::Press { find: Find::exactly_named(Role::Button, b"Leave") },
            Step::See {
                find: Find::text(b"Left: its next session starts fresh from its status."),
                within: fixtures::WITHIN,
            },
            Step::See { find: Find::text(b"Talk ended"), within: fixtures::WITHIN },
            Step::Gone { find: Find::exactly_named(Role::Button, b"Leave"), within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    assert!(world.front().engine.task(task).unwrap().talk().is_none());
    let thread = &world.root(reader).person().pages().task().unwrap().thread;
    assert!(thread.lines().iter().any(|line| matches!(line,
        jig_client::thread::Line::Turn { turn, .. } if turn.messages.iter().any(|message|
            message.blocks.iter().any(|block| matches!(block, jig_client::contract::Block::Text(text) if text.bytes() == b"Add it to my rules?"))))));
}
