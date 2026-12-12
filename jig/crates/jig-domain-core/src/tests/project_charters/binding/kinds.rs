//! A live chip carries the summary's agent kind (jig/docs/design/domain/engine/views.md, 7).

use super::*;
use crate::engine::party as wire_party;

const LEAD: &[u8] = b"lead";
const IMPLEMENTER: &[u8] = NAME;
const RENAMED: &[u8] = b"builder";
const UNBOUND: u64 = PARENT;
const BOUND: u64 = CHILD;
const WATCHER: Token = Token::new(30);
const SIGN_IN: u64 = 10;
const VIEWER: u64 = 1;
const CHARTER: u32 = 2;
const UNNAMED_CHARTER: u32 = 1;
const CHIPS: u32 = 2; // The bound and unbound tasks.

fn unbound() -> (Core, Env<Limits>) {
    let (mut core, env) = fixture(&[]);
    let task = maker(&core, REQUESTED);
    drop(make(&mut core, &env, task));
    (core, env)
}

#[test]
fn live_agent_chips_show_their_binding_names() {
    let (core, env) = unbound();
    let mut row = core.tasks.task(UNBOUND).unwrap().clone();
    for (charter, scope, expected) in [
        (CHARTER, Some(CharterRef::Project(LEAD.into())), LEAD),
        (CHARTER, None, IMPLEMENTER),
        (CHARTER, Some(composed_scope()), IMPLEMENTER),
        (UNNAMED_CHARTER, None, b"agent"),
        (UNAVAILABLE, None, b"agent"),
    ] {
        let agent = row.agent_mut().unwrap();
        agent.charter = charter;
        agent.scope = scope;
        let chip = chip_from_row_with_core(&core, &env.limits, &row).unwrap();
        assert_eq!(chip.details.kind.as_deref(), Some(expected));
    }
}

#[test]
fn a_job_chip_has_no_agent_kind() {
    const JOB: u32 = 1;
    let (core, env) = unbound();
    let mut row = core.tasks.task(UNBOUND).unwrap().clone();
    row.part = tasks::ExecutorPart::new(Executor::Job { kind: JOB });
    let chip = chip_from_row_with_core(&core, &env.limits, &row).unwrap();
    assert_eq!(chip.details.kind, None);
}

#[test]
fn an_ended_agent_summary_chip_has_no_kind() {
    let row = fixtures::ended_report(UNBOUND, tasks::Party::Person(VIEWER));
    let chip = chip_from_summary(&limits(), &tasks::TaskSummary::of(&row));
    assert_eq!(chip.details.kind, None);
}

#[test]
fn a_running_agent_chip_matches_its_summary_name() {
    let (mut core, env) = unbound();
    send_task(
        &mut core,
        &env.limits,
        tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(UNBOUND)), task: UNBOUND },
    );
    let row = core.tasks.task(UNBOUND).unwrap();
    let chip = chip_from_row_with_core(&core, &env.limits, row).unwrap();
    let document =
        crate::documents::make(&core, &env.limits, VIEWER, &Subject::Summary { project: PROJECT }, &window(), env.wall)
            .unwrap();
    let Document::Summary(summary) = document else { panic!("project summary") };
    assert_eq!(chip.details.kind.as_deref(), Some(IMPLEMENTER));
    assert_eq!(summary.names.get(0).unwrap().name.as_ref(), IMPLEMENTER);
}

fn add_bound(core: &mut Core, env: &Env<Limits>) {
    let mut input = set(REVISION);
    input.project = PROJECT;
    input.charters[0].name = LEAD.into();
    input.charters[0].settings = IMPLEMENTER.into();
    drop(step(core, env, CoreEvent::Application(application::In::Charters { set: input, followers: Box::new([]) })));
    let mut task = member(core, BOUND, PERIOD);
    task.charter = Some(CharterRef::Project(LEAD.into()));
    drop(make(core, env, task));
}

fn watch_chips(core: &mut Core, env: &Env<Limits>) {
    let mut tasks = List::with_capacity(CHIPS);
    tasks.push(UNBOUND).unwrap();
    tasks.push(BOUND).unwrap();
    drop(step(
        core,
        env,
        CoreEvent::Party(wire_party::In::Watch {
            watcher: WATCHER,
            sign_in: SIGN_IN,
            subject: Watched::Chips { tasks },
            window: window(),
        }),
    ));
    drop(step(core, env, CoreEvent::Party(wire_party::In::Delivered { watcher: WATCHER })));
}

fn own_implementer(core: &mut Core) {
    // Use the fixture's implementer as an own charter: stock names cannot be edited.
    let current = core.settings.current_mut();
    let setting = s::Setting::Charter(CHARTER);
    let value = current.defaults.remove(&setting).unwrap().value;
    let revision = current.newest();
    let _previous = current.changes.insert(setting, s::Changed { revision, value: Some(value) }).unwrap();
}

fn rename_charter(core: &mut Core, env: &Env<Limits>) {
    let mut charter = core.charter(CHARTER).unwrap().clone();
    charter.name = Some(RENAMED.into());
    change_charter(core, env, CHARTER, s::Value::Charter(Box::new(charter)), s::Running::Stays);
}

#[test]
fn a_charter_rename_delivers_the_unbound_chip_kind_change() {
    let (mut core, env) = unbound();
    own_implementer(&mut core);
    add_bound(&mut core, &env);
    finish_watch_outputs(&mut core, &env.limits);
    watch_chips(&mut core, &env);
    rename_charter(&mut core, &env);
    let out = finish_watch_outputs(&mut core, &env.limits);
    let mut kinds = List::with_capacity(CHIPS);
    for request in &out {
        if let Output::Port(Request::Held(Peer::Party(wire_party::Out::Delivery { watcher: WATCHER, document }))) =
            request
            && let Document::Chips(chips) = document.as_ref()
        {
            for chip in chips {
                kinds.push((chip.number, chip.details.kind.as_deref())).unwrap();
            }
        }
    }
    assert_eq!(kinds.as_slice(), &[(UNBOUND, Some(RENAMED)), (BOUND, Some(LEAD))]);
}
