//! The engine routes one decision through the core and its ports
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2).

pub use jig_domain_core_vocabulary::engine::*;

use crate::{
    Config, Core, CoreEvent, Limits, Timer,
    routing::flight::{Flight, Kind},
    start::port,
};

mod entrance;
pub(crate) mod hosts;
use alloc::boxed::Box;
use jig_domain_contract::{self as contract, Declaration, StartProblem, Up, lifecycle, procedures, requests};
use jig_domain_fleet as fleet;

use skein_lib::{Env, Queue, Time, Wall};

/// The core behind the functions a root calls.
#[derive(Hash, Debug)]
pub struct Engine {
    pub(crate) core: Core,
}

impl Engine {
    /// Check an application's making after it reports the resources and before it sends the Make.
    pub fn check_make(&self, limits: &Limits, make: &procedures::Up) -> Result<(), jig_domain_tasks::Refusal> {
        self.core.check_make(limits, make)
    }

    #[cfg(test)]
    pub(crate) fn from_core(core: Core) -> Self {
        Self { core }
    }

    /// # Errors
    /// Worker membership exceeds its bounds or the connector declarations do not hold.
    pub fn new(config: Config, connectors: &[Declaration], limits: &Limits) -> Result<Engine, StartProblem> {
        let core = Core::new(config, connectors, limits)?;
        Ok(Self { core })
    }
}

fn take_party(core: &mut Core, env: &Env<Limits>, input: party::In, out: &mut Queue<Request>) {
    let Some(input) = charter_admitted(core, &env.limits, input, out) else { return };
    let judged = match core.config.charter_room() {
        Some(room) => room.settings(core.settings.current(), input),
        None => Ok(input),
    };
    match judged {
        Ok(input) => core_event(core, env, CoreEvent::Party(input), out),
        Err((to, at, setting, failure)) => {
            let why = jig_domain_people::Refusal::Judged { at, setting, why: failure.words() };
            out.push(Request::Held(Peer::Party(party::Out::Reply {
                to,
                reply: jig_domain_people::Reply::Refused(why),
            })));
        }
    }
}

fn charter_admitted(core: &Core, limits: &Limits, input: party::In, out: &mut Queue<Request>) -> Option<party::In> {
    let party::In::Act { act, carrying, .. } = &input else { return Some(input) };
    let contract::ops::Actor::Party { .. } = &act.by else { return Some(input) };
    let model_item;
    let items: &[crate::settings::Item] = match carrying {
        Some(crate::Carrying::Settings(change)) => &change.items,
        Some(crate::Carrying::Proposed(change)) => &change.items,
        Some(crate::Carrying::Model(model @ crate::settings::catalogue::ModelAct::Add { .. })) => {
            let Ok(item) = crate::settings::model_item(core, model.clone()) else { return Some(input) };
            model_item = item;
            core::slice::from_ref(&model_item)
        }
        Some(
            crate::Carrying::Key(_)
            | crate::Carrying::Application { .. }
            | crate::Carrying::Model(crate::settings::catalogue::ModelAct::Picker { .. }),
        )
        | None => {
            return Some(input);
        }
    };
    let completed = crate::settings::returns::completed(core.settings.current(), items);
    let items = completed.as_deref().unwrap_or(items);
    let Some((at, setting, failure)) = core.charter_room_edit(limits, items) else { return Some(input) };
    let party::In::Act { act, .. } = input else { unreachable!("checked party act") };
    let contract::ops::Actor::Party { reply: to, .. } = act.by else { unreachable!("checked party actor") };
    out.push(Request::Now(Peer::Party(party::Out::CharterRoom { to, at, setting, failure })));
    None
}

/// Take one input as one decision, appending its outputs in order.
pub fn step(engine: &mut Engine, env: &Env<Limits>, input: Event, out: &mut Queue<Request>) {
    let output_start = out.len();
    engine.core.tasks.begin_work_moves();
    step_inner(engine, env, input, out);
    work_moves(&mut engine.core, out);
    if engine.core.decision.take_model_return() {
        final_live_saves(output_start, out);
    }
}

// A returning decision may also decide settings proposals. The store needs the
// final live row once, not the intermediate snapshots of the same task.
fn final_live_saves(start: u32, out: &mut Queue<Request>) {
    let mut last = skein_lib::Map::with_capacity(out.len().checked_sub(start).expect("outputs append"));
    let mut repeated = false;
    for (at, request) in out.iter().enumerate().skip(skein_lib::usize_of(start)) {
        if let Some(task) = live_save(request) {
            repeated |= last.insert(task, at).expect("at most one key per output").is_some();
        }
    }
    if repeated {
        for at in 0..out.len() {
            let request = out.pop().expect("decision output count");
            if at >= start
                && let Some(task) = live_save(&request)
                && last.get(&task) != Some(&skein_lib::usize_of(at))
            {
                continue;
            }
            out.push(request);
        }
    }
}

fn live_save(request: &Request) -> Option<u64> {
    if let Request::Write(crate::Write::Save(crate::Record::Tasks(jig_domain_tasks::Stored::Live(row)))) = request {
        return Some(row.number);
    }
    None
}

fn work_moves(core: &mut Core, out: &mut Queue<Request>) {
    for (connector, ask) in core.tasks.finish_work_moves().into_boxed() {
        out.push(Request::Ask(contract::Connector(connector), contract::Ask::Resources(ask)));
    }
}

#[expect(clippy::too_many_lines, reason = "the port dispatcher keeps early refusals beside the admitted inputs")]
fn step_inner(engine: &mut Engine, env: &Env<Limits>, input: Event, out: &mut Queue<Request>) {
    use crate::reads::{Read, Reader, settings};
    match input {
        // These scoped reads serve application views. They do not advance any
        // of the work that the ordinary party decision entrance advances.
        Event::Party(party::In::Read {
            reader: Reader::Party { reply, sign_in },
            read: Read::RevisionMetadata { project, number },
        }) => {
            let requests = settings::revision_metadata(&mut engine.core, env, reply, sign_in, project, number);
            hosts::emit(&mut engine.core, env, requests, out);
        }
        Event::Party(party::In::Read {
            reader: Reader::Party { reply, sign_in },
            read: Read::ProjectProposal { project, proposer, number },
        }) => {
            let requests = settings::project_proposal(&mut engine.core, env, reply, sign_in, project, proposer, number);
            hosts::emit(&mut engine.core, env, requests, out);
        }
        Event::Party(party::In::ReadFacts { reply, read }) => {
            let facts = crate::reads::application::facts(&engine.core, read);
            out.push(Request::Held(Peer::Application(application::Out::Facts { reply, facts })));
        }
        Event::Party(input) => {
            if let Some(ask) = entrance::party(&engine.core, &input) {
                entrance::pause(&mut engine.core, Event::Party(input), ask, out);
            } else {
                take_party(&mut engine.core, env, input, out);
            }
        }
        Event::Application(application::In::EntranceJudged { reply, verdict }) => {
            match entrance::answered(&mut engine.core, reply, verdict, out) {
                Some(Event::Party(input)) => take_party(&mut engine.core, env, input, out),
                Some(Event::Hosting(input)) => core_event(&mut engine.core, env, CoreEvent::Hosting(input), out),
                None => {}
                Some(
                    Event::Store(_)
                    | Event::Account(_)
                    | Event::Application(_)
                    | Event::Resume(_)
                    | Event::Host(..)
                    | Event::Connector(..),
                ) => unreachable!("only acts have an entrance judgement"),
            }
        }
        Event::Application(input) => core_event(&mut engine.core, env, CoreEvent::Application(input), out),
        Event::Account(event) => core_event(&mut engine.core, env, CoreEvent::Account(event), out),
        Event::Host(_, host::In::Ended(ended)) if engine.core.start_failure().is_some() => {
            if let Some((connector, part)) = ended.part {
                out.push(Request::Ask(
                    connector,
                    jig_domain_contract::Ask::Resources(jig_domain_contract::resources::Ask::Forget { part }),
                ));
            }
        }
        Event::Host(channel, host::In::Call(call)) => hosts::calls::call(engine, env, channel, *call, out),
        Event::Host(channel, host::In::Model { run, attempt, call, model }) => {
            hosts::calls::model(&mut engine.core, env, channel, (run, attempt), call, &model, out);
        }
        Event::Host(channel, host::In::Ask(ask)) => hosts::ask(&mut engine.core, env, channel, *ask, out),
        Event::Host(channel, host::In::Guides { run, attempt, guides }) => {
            if engine.core.fleet.owns_attempt(channel.0, run, attempt) {
                let event = CoreEvent::Tasks(jig_domain_tasks::Event::RunGuides {
                    task: run.raw(),
                    attempt: attempt.raw(),
                    guides,
                });
                core_event(&mut engine.core, env, event, out);
            }
        }
        Event::Host(channel, input) => {
            if let Some(event) = hosts::input(&mut engine.core.hosting.port, channel, input) {
                core_event(&mut engine.core, env, event, out);
            }
        }
        Event::Hosting(host::Hosting::Answered { to, answer }) => {
            hosts::calls::answer_call(&mut engine.core, env, to, answer, out);
        }
        Event::Hosting(host::Hosting::Rendered { to, key, call }) => {
            hosts::calls::rendered(&mut engine.core, env, to, key, call, out);
        }
        // The connector keeps the reply right. This exchange records only the core part.
        Event::Hosting(host::Hosting::ConnectorDecided { connector, key, part }) => {
            let core = &mut engine.core;
            if core.decide_named_call(key, part) {
                out.push(Request::Ask(connector, contract::Ask::Requests(requests::Ask::Kept { key })));
                let record = core.call_record(key).expect("kept named call has a record");
                out.push(Request::Write(store::Write::Save(crate::Record::Core(crate::CoreRecord::Call(record)))));
            }
        }
        Event::Hosting(host::Hosting::Assembled(input)) => {
            let event = hosts::assembled(&mut engine.core.hosting.port, input);
            core_event(&mut engine.core, env, event, out);
        }
        Event::Hosting(host::Hosting::Asked { channel, run, attempt, number, answer }) => {
            let event = CoreEvent::Fleet(fleet::Event::Asked { channel: channel.0, run, attempt, number, answer });
            core_event(&mut engine.core, env, event, out);
        }
        // A description for a retired run does not enter a decision. A
        // reserved application call still owns its completion and can drain.
        Event::Hosting(host::Hosting::Subscribe { key, .. }) if !engine.core.current_proof(key.task, key.attempt) => {}
        Event::Hosting(host::Hosting::Decided { key, .. })
            if !engine.core.current_proof(key.task, key.attempt)
                && engine.core.calls.owner(key) != Some(crate::CallHolder::Application) => {}
        Event::Hosting(input @ host::Hosting::Act { .. }) => {
            let host::Hosting::Act { act, carrying, .. } = &input else { unreachable!("checked host act") };
            if let Some(ask) = entrance::run(&engine.core, act, carrying.as_ref()) {
                entrance::pause(&mut engine.core, Event::Hosting(input), ask, out);
            } else {
                core_event(&mut engine.core, env, CoreEvent::Hosting(input), out);
            }
        }
        Event::Hosting(
            input @ (host::Hosting::ApplicationAnswer { .. }
            | host::Hosting::Read { .. }
            | host::Hosting::Decided { .. }
            | host::Hosting::Subscribe { .. }),
        ) => {
            core_event(&mut engine.core, env, CoreEvent::Hosting(input), out);
        }
        Event::Resume(token) => resume(&mut engine.core, env, token, out),
        // These exchanges answer before the caller continues; they advance no other work.
        Event::Connector(connector, Up::Effects(contract::effects::Up::ProjectRoster { request, project })) => {
            let facts = if engine.core.projects.numbers().as_slice().contains(&project) {
                Some(crate::settings::facts::roster(&engine.core, project))
            } else {
                None
            };
            out.push(Request::Ask(
                connector,
                contract::Ask::Effects(contract::effects::Ask::ProjectRoster { request, facts }),
            ));
        }
        Event::Connector(connector, Up::Resources(contract::resources::Up::TaskContexts { request, tasks })) => {
            let tasks = crate::request_context::for_connector(&engine.core, &env.limits, connector, &tasks);
            out.push(Request::Ask(
                connector,
                contract::Ask::Resources(contract::resources::Ask::TaskContexts { request, tasks }),
            ));
        }
        Event::Hosting(host::Hosting::RecallLoadedNote { to, task, attempt, name, revision, entry }) => {
            let recall =
                hosts::calls::recall_loaded_note(&engine.core, &env.limits, (task, attempt), name, revision, entry);
            out.push(Request::Now(Peer::Hosting(host::Assemble::LoadedNote { to, recall })));
        }
        Event::Connector(connector, Up::Requests(requests::Up::Reserve { request, key })) => {
            let reserved = engine.core.reserve_connector_call(key);
            out.push(Request::Ask(connector, contract::Ask::Requests(requests::Ask::Reserved { request, reserved })));
        }
        Event::Connector(connector, Up::Lifecycle(lifecycle::Up::Adopt { request, project, provider, parties })) => {
            let outcome = engine.core.connector_adopt_parties(&env.limits.people, project, provider, parties);
            out.push(Request::Ask(connector, contract::Ask::Lifecycle(lifecycle::Ask::Adopted { request, outcome })));
        }
        Event::Store(event) => {
            let core = &mut engine.core;
            let mut batch = Queue::uncapped();
            port::store(core, env, event, &mut batch);
            hosts::emit(core, env, batch, out);
        }
        Event::Connector(connector, up) => step_connector(&mut engine.core, env, connector, up, out),
    }
}

fn step_connector(
    core: &mut Core,
    env: &Env<Limits>,
    connector: contract::Connector,
    up: Up,
    out: &mut Queue<Request>,
) {
    match up {
        // Taking a seed only allocates its number and the reply rights of any
        // funding opens. It must not advance other work before the connector uses it.
        Up::Procedures(procedures::Up::Seed { request, ask }) => {
            use procedures::SeedAsk;
            let (seed, delegation) = match ask {
                SeedAsk::Repair { project } => (core.repair_seed(project), None),
                SeedAsk::Procedure { project } => (core.procedure_seed(project), None),
                SeedAsk::RepairOrProcedure { project } => (core.repair_or_procedure_seed(project), None),
                SeedAsk::Delegate { project, owner } => {
                    (core.repair_or_procedure_seed(project), core.handed_down(owner))
                }
                SeedAsk::Pool { project, person } => (core.pool_seed(project, person), None),
            };
            let seed = match seed {
                Some(seed) => Some(Box::new(seed)),
                None => None,
            };
            let delegation = match delegation {
                Some(delegation) => Some(Box::new(delegation)),
                None => None,
            };
            let ask = procedures::Ask::Seeded { request, seed, delegation };
            out.push(Request::Ask(connector, jig_domain_contract::Ask::Procedures(ask)));
        }
        Up::Procedures(procedures::Up::SeedPerson { request, person }) => {
            let seed = core.person_seed(person);
            let seed = match seed {
                Some(seed) => Some(Box::new(seed)),
                None => None,
            };
            let ask = procedures::Ask::PersonSeeded { request, seed };
            out.push(Request::Ask(connector, jig_domain_contract::Ask::Procedures(ask)));
        }
        up @ (Up::Act { .. }
        | Up::Effects(_)
        | Up::Lifecycle(_)
        | Up::Parts(_)
        | Up::Procedures(_)
        | Up::Projections(_)
        | Up::Requests(_)
        | Up::Resources(_)
        | Up::Settings(_)
        | Up::Topics(_)) => {
            let mut batch = Queue::uncapped();
            port::connector(core, env, connector, up, &mut batch);
            hosts::emit(core, env, batch, out);
        }
    }
}

fn resume(core: &mut Core, env: &Env<Limits>, resume: Resume, out: &mut Queue<Request>) {
    match core.flights.land_kind(resume.0, Kind::Resume) {
        Some(Flight::ResumeHost { continuation, bytes }) => hosts::resume(core, env, *continuation, bytes, out),
        Some(Flight::ResumePublic { read }) => core_event(core, env, CoreEvent::PublicResume { read }, out),
        Some(Flight::ResumeStart(after)) => {
            let mut batch = Queue::uncapped();
            port::resume(core, env, after, &mut batch);
            hosts::emit(core, env, batch, out);
        }
        Some(_) | None => {}
    }
}

pub(crate) fn core_event(core: &mut Core, env: &Env<Limits>, event: CoreEvent, out: &mut Queue<Request>) {
    let batch = crate::routing::step(core, env, event);
    hosts::emit(core, env, batch, out);
}

/// Fire one due timer as one decision, appending its outputs in order.
pub fn fire(engine: &mut Engine, env: &Env<Limits>, timer: Timer, out: &mut Queue<Request>) {
    engine.core.tasks.begin_work_moves();
    let requests = crate::routing::fire(&mut engine.core, env, timer);
    hosts::emit(&mut engine.core, env, requests, out);
    work_moves(&mut engine.core, out);
}

/// Append the decision's finishing outputs after its synchronous hand-offs.
pub fn finish(engine: &mut Engine, env: &Env<Limits>, out: &mut Queue<Request>) {
    assert!(!engine.core.decision.entrance_pending(), "the application judged the entrance in this decision");
    engine.core.tasks.begin_work_moves();
    let requests = crate::finish_decision(&mut engine.core, env);
    hosts::emit(&mut engine.core, env, requests, out);
    work_moves(&mut engine.core, out);
}

/// Append the deployment header as the last write of a writing decision.
pub fn seal(engine: &mut Engine, wrote: bool, out: &mut Queue<Request>) {
    if let Some(header) = engine.core.decision_header(wrote) {
        out.push(Request::Write(store::Write::Save(header)));
    }
}

/// Live host pieces the engine did not deliver as text or input.
#[must_use]
pub const fn host_pieces_dropped(engine: &Engine) -> u64 {
    engine.core.hosting.pieces_dropped()
}

/// Discard queued child observations without changing a decision.
#[doc(hidden)]
pub fn drain_facts(engine: &mut Engine, limits: &Limits) {
    engine.core.drain_facts(limits);
}

/// Reclaim retired slots at the iteration boundary.
pub fn reclaim(engine: &mut Engine) {
    engine.core.reclaim();
}

/// The first due timer under the root's admission, with owed work last.
#[must_use]
pub fn due(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Timer> {
    let timer = match admit {
        Admit::All => engine.core.due(now, wall),
        Admit::Finishing => engine.core.finishing_due(now, wall),
    };
    if timer.is_none() && !engine.core.stopping() && !idle(engine) { Some(Timer::Advance) } else { timer }
}

/// The earliest deadline under the root's admission, including owed work now.
#[must_use]
pub fn next_deadline(engine: &Engine, now: Time, wall: Wall, admit: Admit) -> Option<Time> {
    let deadline = match admit {
        Admit::All => engine.core.next_deadline(now, wall),
        Admit::Finishing => engine.core.next_finishing_deadline(now, wall),
    };
    if !engine.core.stopping() && !idle(engine) { Some(deadline.unwrap_or(now).min(now)) } else { deadline }
}

/// Whether the engine has no finishing or resumption to do now. The root
/// accounts for its journal, its own work and due timers separately.
#[must_use]
pub fn idle(engine: &Engine) -> bool {
    let core = &engine.core;
    !(core.finish_owed()
        || !core.stopping()
            && (core.fleet.ready_to_resume(!core.settling())
                || crate::admission::deletion::ready(core)
                || core.loads.waiting_read_ready()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fixtures, new_row, tree_core};
    use crate::{Key, Record, Write};
    use jig_domain_tasks as tasks;

    #[test]
    fn a_returning_decision_writes_only_the_last_live_snapshot() {
        const TASK: u64 = 1;
        const MOVED: u32 = 2;
        let (mut core, limits) = tree_core();
        let row = new_row(&core, TASK, tasks::Funder::Period { project: 1, period: 1 }, None);
        fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([row]));
        let original = core.tasks.task(TASK).expect("live task").clone();
        let mut moved = original.clone();
        moved.settings.task = MOVED;
        let mut out = Queue::uncapped();
        let before = Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(Box::new(original.clone())))));
        out.push(before);
        let start = out.len();
        out.push(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(Box::new(original))))));
        out.push(Request::Write(Write::Erase(Key::Tasks(tasks::Key::Stub(TASK)))));
        out.push(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(Box::new(moved))))));
        final_live_saves(start, &mut out);
        assert_eq!(out.len(), 3); // Previous decision's save, unrelated erase, final save.
        assert_eq!(live_save(&out.pop().expect("previous decision output")), Some(TASK));
        let Some(Request::Write(Write::Erase(Key::Tasks(tasks::Key::Stub(TASK))))) = out.pop() else {
            panic!("the other write retains its place")
        };
        let Some(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) = out.pop() else {
            panic!("the returning decision's final live row")
        };
        assert_eq!(row.settings.task, MOVED);
    }
}
