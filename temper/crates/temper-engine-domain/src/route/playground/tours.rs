//! Keep the running playground's tours, route their reads and publish progress
//! (temper/docs/design/client/forge/family.md, 7.1).
use super::{Decision, Domain, Env, Limits, core, emit};
use crate::route::{application, kinds, page_reads};
use core::reads::{Answer, ApplicationFacts, Why};
use skein_lib::{Map, ReplyTo, Token, Wall};
use temper_engine_domain_forge::playground_story::TourStart;
use temper_engine_domain_settings::playground::tours::{Ledger, Observation, ReadFlight, Reading, checked, denied};

#[derive(Debug, Hash)]
pub(crate) struct Tours {
    pub(crate) kept: Ledger,
    pub(in crate::route) reads: Map<Token, ReadFlight>,
}

impl Tours {
    pub(crate) fn new(reads: u32) -> Self {
        Self { kept: Ledger::new(), reads: Map::with_capacity(reads) }
    }

    pub(crate) fn idle(&self) -> bool {
        self.kept.idle() && self.reads.is_empty()
    }
}

fn publish(domain: &mut Domain, previous: u32) {
    for _ in previous..domain.tours.kept.revision() {
        domain.mark_forges();
    }
}

pub(in crate::route) fn retire(domain: &mut Domain) {
    let previous = domain.tours.kept.revision();
    domain.tours.kept.retire();
    publish(domain, previous);
}

pub(in crate::route) fn arm(domain: &mut Domain, project: u32, person: u64, name: &[u8]) -> TourStart {
    let previous = domain.tours.kept.revision();
    let outcome = domain.tours.kept.arm(&domain.forge, project, person, name);
    publish(domain, previous);
    outcome
}

pub(in crate::route) fn chat_done(domain: &mut Domain, request: Token, token: Token, wall: Wall) {
    let previous = domain.tours.kept.revision();
    domain.tours.kept.chat_done(&domain.forge, request, token, wall);
    publish(domain, previous);
}

pub(in crate::route) fn accepted(domain: &mut Domain, holder: u64, offer: u32, token: Token, wall: Wall) {
    let previous = domain.tours.kept.revision();
    domain.tours.kept.accepted(&domain.forge, holder, offer, token, wall);
    publish(domain, previous);
}

pub(in crate::route) fn question_record(domain: &mut Domain, record: &core::tasks::TaskRecord, wall: Wall) {
    let previous = domain.tours.kept.revision();
    domain.tours.kept.question_record(&domain.forge, record, wall);
    publish(domain, previous);
}

pub(super) fn observe(domain: &mut Domain, env: &Env<Limits>, decision: &Decision) -> bool {
    let previous = domain.tours.kept.revision();
    let commit = domain.commit_position();
    let durable = domain.deployment().commits;
    for armed in 0..domain.tours.kept.armed_count() {
        let advanced =
            match domain.tours.kept.observe(&domain.forge, armed, decision.write_free(), commit, durable, env.wall) {
                Observation::None => false,
                Observation::Advanced => true,
                Observation::Context(read) => {
                    let facts = application::facts(domain, env, read);
                    domain.tours.kept.concurrent(
                        &domain.forge,
                        armed,
                        &facts,
                        temper_client_protocol_wire::v1::CEILINGS.tour_work_tasks,
                        env.wall,
                    )
                }
                Observation::Need => {
                    let token = domain.fresh_part();
                    let work = domain.tours.kept.issue_need(&domain.forge, armed, token, commit);
                    domain.work.push(work);
                    return true;
                }
            };
        if advanced {
            publish(domain, previous);
            return true;
        }
    }
    false
}

pub(in crate::route) fn need_answered(
    domain: &mut Domain,
    token: Token,
    facts: Option<&ApplicationFacts>,
    wall: Wall,
) -> bool {
    let previous = domain.tours.kept.revision();
    let commit = domain.commit_position();
    let durable = domain.deployment().commits;
    let owned = domain.tours.kept.need_answered(&domain.forge, token, facts, commit, durable, wall);
    publish(domain, previous);
    owned
}

pub(in crate::route) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    sign_in: u64,
) {
    let frame = match page_reads::frame(domain, env, decision, sign_in) {
        Ok(frame) => frame,
        Err(why) => return emit(decision, &env.limits, denied(reply, why)),
    };
    let reading = domain.tours.kept.read(&domain.forge, reply, sign_in, frame.party);
    route_read(domain, env, decision, reading);
}

pub(in crate::route) fn read_answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    flight: ReadFlight,
    answer: &Answer,
) {
    let project = match temper_engine_domain_views::task_lineage::task_document(answer) {
        Some(row) => Some(row.project),
        None => None,
    };
    let reading = domain.tours.kept.read_answered(&domain.forge, flight, project);
    route_read(domain, env, decision, reading);
}

fn route_read(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading) {
    let delivery = match reading {
        Reading::Check(flight) => {
            let token = domain.fresh_part();
            let work = flight.task_read(token);
            match domain.tours.reads.insert(token, flight) {
                Ok(_) => return domain.work.push(work),
                Err((_, flight)) => denied(flight.into_reply(), Why::Busy),
            }
        }
        Reading::Verify { sign_in, person, reply, row, tours } => {
            match page_reads::frame(domain, env, decision, sign_in) {
                Ok(frame) if frame.party == person => {
                    let member = if let Some(row) = &row
                        && let Some(project) = row.project
                    {
                        kinds::member(domain, env, decision, &frame, project)
                    } else {
                        false
                    };
                    checked(reply, row, tours, member)
                }
                Ok(_) => denied(reply, Why::Unknown),
                Err(why) => denied(reply, why),
            }
        }
        Reading::Ready(delivery) => delivery,
    };
    emit(decision, &env.limits, delivery);
}
