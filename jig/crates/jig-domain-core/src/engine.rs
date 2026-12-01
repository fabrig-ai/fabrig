//! The engine routes one decision through the core and its ports
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2).

pub use jig_domain_core_vocabulary::engine::*;

use crate::{Config, Core, CoreEvent, Limits, Timer, start::port};

mod entrance;
pub(crate) mod hosts;
use alloc::boxed::Box;
use jig_domain_contract::{self as contract, Declaration, StartProblem, Up, lifecycle, procedures, requests};
use jig_domain_fleet as fleet;

use skein_lib::{Env, Queue, Time, Wall};

/// Public-read continuations are disjoint from the start and the hosts.
pub(crate) const PUBLIC_RESUME_START: u64 = 1_u64 << 62_u32;

/// The core behind the functions a root calls.
#[derive(Hash, Debug)]
pub struct Engine {
    pub(crate) core: Core,
}

impl Engine {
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

    /// Live host pieces that the engine did not deliver as text or input.
    #[must_use]
    pub const fn host_pieces_dropped(&self) -> u64 {
        self.core.hosting.port.pieces_dropped()
    }

    /// One live task's connector context, read within the current decision.
    #[must_use]
    pub fn task_context(&self, task: u64) -> Option<Box<crate::tasks::RunContext>> {
        self.core.tasks.task_context(task)
    }

    /// Authority and accounting for a task's application-made delegate.
    #[must_use]
    pub fn task_delegation(&self, task: u64) -> Option<procedures::DelegationContext> {
        self.core.tasks.delegation(task)
    }

    /// Overlay candidate values in one decision without applying them.
    #[must_use]
    pub const fn settings_preview(&self) -> jig_domain_core_vocabulary::settings::preview::Preview<'_> {
        jig_domain_core_vocabulary::settings::preview::Preview::new(&self.core.current)
    }

    /// The scoped, read-only roster used by connector admission.
    #[must_use]
    pub fn project_roster(&self, project: u32) -> jig_domain_contract::settings::Roster {
        crate::settings::facts::roster(&self.core, project)
    }

    #[must_use]
    pub fn project_name(&self, project: u32) -> Option<&str> {
        self.core.project_name(project)
    }

    #[must_use]
    pub fn party_kind(&self, person: u64) -> Option<crate::people::Kind> {
        self.core.people.kind(person)
    }

    #[must_use]
    pub fn party_identity(&self, person: u64) -> Option<lifecycle::IdentityKey> {
        Some(self.core.people.identity(person)?.key.clone())
    }

    /// Give an account picker act the same settings item as its admission would use.
    /// # Errors
    /// The core's normal malformed-picker refusal.
    pub fn model_item(
        &self,
        act: crate::settings::catalogue::ModelAct,
    ) -> Result<crate::settings::Item, crate::settings::Failure> {
        crate::settings::model_item(&self.core, act)
    }

    /// Preflight an application connector's make without changing state.
    ///
    /// # Errors
    /// The same admission refusal a make would return.
    pub fn check_connector_make(&self, limits: &Limits, make: &procedures::Up) -> Result<(), crate::tasks::Refusal> {
        self.core.check_make(limits, make)
    }

    /// Authority and accounting to compose a delegate within the current executor ceilings.
    #[must_use]
    pub fn handed_down(&self, task: u64) -> Option<procedures::DelegationContext> {
        self.core.handed_down(task)
    }

    /// The person whose sign-in is still live at this decision.
    #[must_use]
    pub fn signed_in_party(&self, sign_in: u64, now: Time, wall: Wall) -> Option<u64> {
        self.core.people.person(sign_in, now, wall)
    }

    /// Whether the engine is draining to a stop.
    #[must_use]
    pub fn stopping(&self) -> bool {
        self.core.stopping()
    }

    /// Current authority offered to a party forming a work, before the next admission.
    ///
    /// # Errors
    /// The party has no configured project role.
    pub fn person_creating_offer(
        &self,
        project: u32,
        person: u64,
        tree_tasks: u32,
    ) -> Result<crate::authority::Authority, crate::people::Refusal> {
        self.core.creating_offer(project, person, tree_tasks)
    }

    /// The workspace facts needed when a surviving attempt makes another offer.
    #[must_use]
    pub fn workspace_preparation(
        &self,
        env: &Env<Limits>,
        task: u64,
        attempt: u64,
    ) -> Option<contract::parts::Preparation> {
        crate::routing::run::briefs::reattached(&self.core, env, task, attempt)
    }

    /// Whether this live agent task admits the named tool family to its run.
    #[must_use]
    pub fn task_tool_offered(&self, task: u64, tool: crate::authority::Tools) -> bool {
        let Some(row) = self.core.tasks.task(task) else { return false };
        let crate::tasks::Executor::Agent { .. } = row.executor else { return false };
        self.core.charter_of(task).policy.tools.0 & row.authority.tools.0 & tool.0 != 0
    }

    /// The person whose live conversation this is, in an open project.
    #[must_use]
    pub fn live_conversation_requester(&self, task: u64) -> Option<u64> {
        let row = self.core.tasks.task(task)?;
        if !self.core.open_project(row.project) {
            return None;
        }
        match row.phase {
            crate::tasks::Phase::Closing(_) | crate::tasks::Phase::Ended(_) => None,
            crate::tasks::Phase::Waiting | crate::tasks::Phase::Active(_) | crate::tasks::Phase::Held { .. } => {
                self.core.conversation_requester(row)
            }
        }
    }

    /// Live and ended delegate counts, as reported by a gathering.
    #[must_use]
    pub fn task_delegate_counts(&self, task: u64) -> Option<(u32, u32, u32, u32)> {
        let row = self.core.tasks.task(task)?;
        let ended = row.ended_delegates;
        Some((self.core.tasks.live_delegate_count(row), ended.done, ended.failed, ended.cancelled))
    }

    /// A retained ended reference, without opening the task's stored body.
    #[must_use]
    pub fn task_end_status(&self, task: u64) -> Option<crate::tasks::Status> {
        Some(self.core.tasks.stub(task)?.phase)
    }

    /// Report the task's effective hold words, including derived waits.
    #[must_use]
    pub fn task_hold_words(&self, task: u64) -> Option<Box<[u8]>> {
        let row = self.core.tasks.task(task)?;
        Some(crate::tasks::hold_words(Some(&self.core.tasks), row)?.bytes)
    }

    /// The person's own current attention entries in one project.
    #[must_use]
    pub fn project_needs(&self, project: u32, person: u64) -> Box<[jig_domain_core_vocabulary::people::Entry]> {
        let Some(inbox) = self.core.people.inbox_needs(person) else { return Box::new([]) };
        let mut kept = skein_lib::List::with_capacity(u32::try_from(inbox.len()).expect("bounded inbox"));
        for entry in inbox {
            if entry.project == project {
                kept.push(entry).expect("subset of the inbox");
            }
        }
        kept.into_boxed()
    }

    /// The asker of a still unanswered question named by an inbox entry.
    #[must_use]
    pub fn open_question_asker(&self, link: u64, message: u64) -> Option<u64> {
        let ticket = self.core.tasks.question_ticket(link, message)?;
        if ticket.by.is_none() { Some(ticket.asker) } else { None }
    }

    /// Whether the engine holds the task's record.
    #[must_use]
    pub fn has_task(&self, task: u64) -> bool {
        self.core.tasks.task(task).is_some()
    }

    /// The task's own wait facts, without the task document's line limit.
    #[must_use]
    pub fn task_wait_facts(&self, task: u64) -> Box<[crate::Wait]> {
        let Some(row) = self.core.tasks.task(task) else { return Box::new([]) };
        self.core.inspection_wait_facts(row)
    }

    /// Delegation gains and omissions from the completed start.
    #[must_use]
    pub fn settings_brought(&self) -> &crate::settings::Brought {
        self.core.settings_brought()
    }
}

fn take_party(core: &mut Core, env: &Env<Limits>, input: party::In, out: &mut Queue<Request>) {
    let Some(input) = charter_admitted(core, &env.limits, input, out) else { return };
    let judged = match &core.charter_room {
        Some(room) => room.settings(&core.current, input),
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
    let Some((at, setting, failure)) = core.charter_room_edit(limits, items) else { return Some(input) };
    let party::In::Act { act, .. } = input else { unreachable!("checked party act") };
    let contract::ops::Actor::Party { reply: to, .. } = act.by else { unreachable!("checked party actor") };
    out.push(Request::Now(Peer::Party(party::Out::CharterRoom { to, at, setting, failure })));
    None
}

/// Take one input as one decision, appending its outputs in order.
#[expect(clippy::too_many_lines, reason = "the port dispatcher keeps early refusals beside the admitted inputs")]
pub fn step(engine: &mut Engine, env: &Env<Limits>, input: Event, out: &mut Queue<Request>) {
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
            hosts::calls::answered(&mut engine.core, to, answer, out);
        }
        Event::Hosting(host::Hosting::Rendered { to, key, call }) => {
            hosts::calls::rendered(&mut engine.core, &env.limits, to, key, call, out);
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
                && engine.core.pending_calls.get(&key) != Some(&crate::CallHolder::Application) => {}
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
        Event::Resume(resume) if resume.0.raw() >= hosts::RESUME_START => {
            match engine.core.hosting.port.resume(resume.0) {
                Some(hosts::Continuation::Fleet(event)) => {
                    core_event(&mut engine.core, env, CoreEvent::Fleet(event), out);
                }
                Some(hosts::Continuation::Relay { to, call }) => {
                    hosts::calls::answered(&mut engine.core, to, Some(call), out);
                }
                None => {}
            }
        }
        Event::Resume(resume) if resume.0.raw() >= PUBLIC_RESUME_START => {
            if let Some(read) = engine.core.public_resumes.take(resume) {
                core_event(&mut engine.core, env, CoreEvent::PublicResume { read }, out);
            }
        }
        // These exchanges answer before the caller continues; they advance no other work.
        Event::Connector(connector, Up::Effects(contract::effects::Up::ProjectRoster { request, project })) => {
            let facts = if engine.core.projects.as_slice().contains(&project) {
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
        input @ (Event::Store(_) | Event::Connector(..) | Event::Resume(_)) => {
            step_port(engine, env, input, out);
        }
    }
}

fn step_port(engine: &mut Engine, env: &Env<Limits>, input: Event, out: &mut Queue<Request>) {
    let mut batch = Queue::uncapped();
    match input {
        Event::Store(event) => port::store(&mut engine.core, env, event, &mut batch),
        // Taking a seed only allocates its number and the reply rights of any
        // funding opens. It must not advance other work before the connector uses it.
        Event::Connector(connector, Up::Procedures(procedures::Up::Seed { request, ask })) => {
            use procedures::SeedAsk;
            let core = &mut engine.core;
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
            return;
        }
        Event::Connector(connector, Up::Procedures(procedures::Up::SeedPerson { request, person })) => {
            let seed = engine.core.person_seed(person);
            let seed = match seed {
                Some(seed) => Some(Box::new(seed)),
                None => None,
            };
            let ask = procedures::Ask::PersonSeeded { request, seed };
            out.push(Request::Ask(connector, jig_domain_contract::Ask::Procedures(ask)));
            return;
        }
        Event::Connector(connector, up) => port::connector(&mut engine.core, env, connector, up, &mut batch),
        Event::Resume(resume) => port::resume(&mut engine.core, env, resume, &mut batch),
        Event::Party(_) | Event::Application(_) | Event::Account(_) | Event::Host(..) | Event::Hosting(_) => {
            unreachable!("not a start, store or connector port input")
        }
    }
    hosts::emit(&mut engine.core, env, batch, out);
}

pub(crate) fn core_event(core: &mut Core, env: &Env<Limits>, event: CoreEvent, out: &mut Queue<Request>) {
    let batch = crate::routing::step(core, env, event);
    hosts::emit(core, env, batch, out);
}

/// Fire one due timer as one decision, appending its outputs in order.
pub fn fire(engine: &mut Engine, env: &Env<Limits>, timer: Timer, out: &mut Queue<Request>) {
    let requests = crate::routing::fire(&mut engine.core, env, timer);
    hosts::emit(&mut engine.core, env, requests, out);
}

/// Append the decision's finishing outputs after its synchronous hand-offs.
pub fn finish(engine: &mut Engine, env: &Env<Limits>, out: &mut Queue<Request>) {
    assert!(engine.core.pending_entrance.is_none(), "the application judged the entrance in this decision");
    let requests = crate::finish_decision(&mut engine.core, env);
    hosts::emit(&mut engine.core, env, requests, out);
}

/// Append the deployment header as the last write of a writing decision.
pub fn seal(engine: &mut Engine, wrote: bool, out: &mut Queue<Request>) {
    if let Some(header) = engine.core.decision_header(wrote) {
        out.push(Request::Write(store::Write::Save(header)));
    }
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
            && (core.fleet.ready_to_resume(!core.settling()) || crate::admission::deletion::ready(core)))
}
