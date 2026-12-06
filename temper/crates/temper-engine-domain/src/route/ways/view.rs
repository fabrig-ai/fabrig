//! Views read stored settings in a project's scope (temper/docs/design/client/pages/chat/conversation.md, 3;
//! temper/docs/design/domain/forge/change/branch-path.md; temper/docs/design/draft/ask-temper.status.md, Design departs).
use super::copy_ways::{self, Ask, Asker, Reader};
use crate::{Decision, Domain, ForgeReadAnswer, Limits, ways};
use alloc::boxed::Box;
use jig_domain_core::{documents, reads};
use skein_lib::{Env, ReplyTo};

use temper_engine_domain_translate::project_ways::not_drawn;

pub(crate) use temper_engine_domain_reporting::way_pages::Flight;
use temper_engine_domain_reporting::way_pages::{self, ViewRead, decided, proposal_name};
#[cfg(test)]
pub(crate) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    sign_in: u64,
    project: u32,
    line: Box<[u8]>,
) {
    let frame = match super::page_reads::frame(domain, env, decision, sign_in) {
        Ok(frame) => frame,
        Err(why) => {
            super::super::emit(
                decision,
                &env.limits,
                crate::Delivery::Read { reply, answer: reads::Answer::None(why) },
            );
            return;
        }
    };
    read_as(domain, env, decision, reply, project, line, sign_in, Reader { party: frame.party, kind: frame.kind });
}

#[expect(
    clippy::too_many_arguments,
    reason = "the page read carries the admitted identity and the sign-in for a later task read"
)]
pub(crate) fn read_as(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    project: u32,
    line: Box<[u8]>,
    sign_in: u64,
    reader: Reader,
) {
    let Reader { party, kind } = reader;
    let Some(facts) = super::page_reads::project(domain, env, decision, party, project) else {
        super::super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply, answer: reads::Answer::None(reads::Why::Unknown) },
        );
        return;
    };
    match way_pages::draw(
        &domain.forge,
        domain.config.forge_connector,
        domain.limits.tasks.charters,
        project,
        &facts,
        kind,
        &line,
        domain.work_settings.project_name(project),
    ) {
        ViewRead::Drawn(view) => deliver(env, decision, reply, view),
        ViewRead::CopyWay { task, name } => {
            let ask = Ask { project, task, asker: Asker::View { name, reader } };
            copy_ways::start(domain, env, decision, reply, sign_in, ask);
        }
        ViewRead::Proposal { proposer, number } => {
            let right = reply.into_token();
            let token = domain.fresh_part();
            if !domain.view_reads.begin(token, Flight { project, party, kind, reply: right, proposer, number }) {
                super::super::emit(
                    decision,
                    &env.limits,
                    crate::Delivery::Read { reply: ReplyTo::new(right), answer: reads::Answer::None(reads::Why::Busy) },
                );
                return;
            }
            if let Some((answer, _)) = super::page_reads::read(
                domain,
                env,
                decision,
                token,
                party,
                reads::Read::ProjectProposal { project, proposer, number },
            ) {
                answered(domain, env, decision, ReplyTo::new(token), answer);
            }
        }
    }
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    answer: reads::Answer,
) {
    let token = reply.into_token();
    let flight = domain.view_reads.take(&token).expect("project proposal view flight");
    let reply = ReplyTo::new(flight.reply);
    let view = match answer {
        reads::Answer::Document(document) => {
            let documents::Document::Proposal(proposal) = *document else { unreachable!("project proposal document") };
            proposal_view(domain, env, decision, &flight, &proposal)
        }
        reads::Answer::Ended(_) => decided(&flight),
        reads::Answer::None(reads::Why::Unknown | reads::Why::Gone) => {
            not_drawn(&[b"no proposal ", &proposal_name(&flight), b"."])
        }
        reads::Answer::None(why) => {
            super::super::emit(
                decision,
                &env.limits,
                crate::Delivery::Read { reply, answer: reads::Answer::None(why) },
            );
            return;
        }
        reads::Answer::Revision(_)
        | reads::Answer::Revisions(_)
        | reads::Answer::Setting(_)
        | reads::Answer::TaskText(_)
        | reads::Answer::Timeline(_)
        | reads::Answer::Tasks(_)
        | reads::Answer::Waits(_)
        | reads::Answer::Processes(_)
        | reads::Answer::Output(_)
        | reads::Answer::RunText(_)
        | reads::Answer::RelatedTaskText(_)
        | reads::Answer::Models(_)
        | reads::Answer::Recalled { .. }
        | reads::Answer::Page(_) => unreachable!("project proposal answer"),
    };
    deliver(env, decision, reply, view);
}

fn proposal_view(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    flight: &Flight,
    proposal: &documents::Proposal,
) -> ways::View {
    let Some(items) = way_pages::proposal_items(&domain.forge, flight.project, proposal) else {
        return decided(flight);
    };
    let Some(facts) = super::page_reads::project(domain, env, decision, flight.party, flight.project) else {
        return decided(flight);
    };
    way_pages::draw_proposal(&domain.forge, &facts, flight, items.as_slice())
}

pub(super) fn deliver(env: &Env<Limits>, decision: &mut Decision, reply: ReplyTo, view: ways::View) {
    super::super::emit(
        decision,
        &env.limits,
        crate::Delivery::ForgeRead { reply, answer: ForgeReadAnswer::View(Box::new(view)) },
    );
}
