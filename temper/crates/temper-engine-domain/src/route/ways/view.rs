//! Views read stored settings in a project's scope (temper/docs/design/client/pages/chat/conversation.md, 3;
//! temper/docs/design/domain/forge/change/branch-path.md; temper/docs/design/draft/ask-temper.status.md, Design departs).
use crate::{Decision, Domain, ForgeReadAnswer, Limits, ways};
use alloc::boxed::Box;
use jig_domain_core::{documents, reads};
use jig_domain_core_vocabulary::people::Proposer;
use skein_lib::{Decimal, Env, List, ReplyTo, Token, bytes};
use temper_engine_domain_forge::settings;

use temper_engine_domain_translate::project_ways::{self, not_drawn};

mod address;
mod roles;
use address::Address;

#[derive(Hash, Debug)]
pub(crate) struct Flight {
    project: u32,
    party: u64,
    kind: jig_domain_core_vocabulary::people::Kind,
    reply: Token,
    proposer: Proposer,
    number: u64,
}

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
    read_as(domain, env, decision, reply, project, line, frame.party, frame.kind);
}

#[expect(
    clippy::too_many_arguments,
    reason = "the page read carries a project, its address, and the admitted identity"
)]
pub(crate) fn read_as(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    project: u32,
    line: Box<[u8]>,
    party: u64,
    kind: jig_domain_core_vocabulary::people::Kind,
) {
    let Some(facts) = super::page_reads::project(domain, env, decision, party, project) else {
        super::super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply, answer: reads::Answer::None(reads::Why::Unknown) },
        );
        return;
    };
    let view = match address::parse(&line) {
        Address::Way(name) => way(domain, project, &facts, kind, &name),
        Address::Path { repository, branch, revision } => match old_revision(facts.settings.newest, revision) {
            Some(view) => view,
            None => path(domain, project, &facts, kind, &repository, branch.as_deref()),
        },
        Address::Charter { number, revision } => match old_revision(facts.settings.newest, revision) {
            Some(view) => view,
            None => {
                project_ways::charter_card(&facts, &domain.forge, domain.config.forge_connector, project, kind, number)
            }
        },
        Address::Roles => roles::draw(domain, project, &facts, kind),
        Address::Rule { kind: rule_kind, number } => project_ways::rule_card(
            &facts,
            &domain.forge,
            domain.config.forge_connector,
            project,
            kind,
            rule_kind,
            number,
        ),
        Address::Proposal { proposer, number } => {
            let right = reply.into_token();
            let token = domain.fresh_part();
            if domain.view_reads.insert(token, Flight { project, party, kind, reply: right, proposer, number }).is_err()
            {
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
            return;
        }
        Address::Unknown => not_drawn(&[
            b"no view ",
            &line,
            "; views: way NAME · path OWNER/NAME [BRANCH] · proposal tN/K · charter N · rule K/N.".as_bytes(),
        ]),
    };
    deliver(env, decision, reply, view);
}

fn old_revision(newest: u32, revision: Option<u32>) -> Option<ways::View> {
    if let Some(revision) = revision
        && revision != newest
    {
        return Some(not_drawn(&[
            b"revision ",
            Decimal::of(u64::from(revision)).as_bytes(),
            b" isn't drawn yet; views draw the newest settings, revision ",
            Decimal::of(u64::from(newest)).as_bytes(),
            b".",
        ]));
    }
    None
}

fn way(
    domain: &Domain,
    project: u32,
    facts: &reads::ProjectFacts,
    kind: jig_domain_core_vocabulary::people::Kind,
    name: &[u8],
) -> ways::View {
    let document = super::document(domain, project, facts, kind);
    for (at, entry) in document.ways.iter().enumerate() {
        if entry.name.eq_ignore_ascii_case(name) {
            return ways::View::Way {
                name: entry.name.clone(),
                line: entry.line.clone(),
                path: entry.path.clone(),
                current: document.current == u32::try_from(at).ok(),
            };
        }
    }
    not_drawn(&[b"no way ", name, b"; the ways are You approve, Agents review and Draft first."])
}

fn path(
    domain: &Domain,
    project: u32,
    facts: &reads::ProjectFacts,
    kind: jig_domain_core_vocabulary::people::Kind,
    name: &[u8],
    branch: Option<&[u8]>,
) -> ways::View {
    for repository in &domain.forge.readable_repositories(project) {
        if bytes::concat(&[&repository.owner, b"/", &repository.name]).as_ref() == name {
            return ways::View::Path(ways::derive(&super::inputs(
                domain,
                project,
                facts,
                kind,
                &[],
                Some(repository),
                branch,
            )));
        }
    }
    not_drawn(&[b"no repository ", name, b" in this project."])
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    answer: reads::Answer,
) {
    let token = reply.into_token();
    let flight = domain.view_reads.remove(&token).expect("project proposal view flight");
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
        | reads::Answer::Tasks(_)
        | reads::Answer::Waits(_)
        | reads::Answer::RunText(_)
        | reads::Answer::RelatedTaskText(_)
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
    let key = match &proposal.action {
        documents::ProposalAction::Settings { review, .. } => match review {
            Some(review) => review.key,
            None => None,
        },
        documents::ProposalAction::Batch(_)
        | documents::ProposalAction::Effect { .. }
        | documents::ProposalAction::ProcedureEffect { .. }
        | documents::ProposalAction::Amend { .. }
        | documents::ProposalAction::Widen { .. }
        | documents::ProposalAction::Release { .. } => None,
    };
    let Some(key) = key else { return decided(flight) };
    let kept = domain.forge.proposal_settings(key);
    if kept.is_empty() {
        return decided(flight);
    }
    let mut items = List::uncapped();
    for (key, edit) in &kept {
        if key.scope != flight.project {
            continue;
        }
        let edit = match edit {
            settings::Edit::Set(value) => ways::Edit::Set(value.value.clone()),
            settings::Edit::Remove | settings::Edit::Reset => ways::Edit::Remove,
        };
        items.push(ways::Item { kind: key.kind, scope: key.scope, number: key.number, edit }).expect("proposal items");
    }
    let Some(facts) = super::page_reads::project(domain, env, decision, flight.party, flight.project) else {
        return decided(flight);
    };
    let before = ways::derive(&super::inputs(domain, flight.project, &facts, flight.kind, &[], None, None));
    let after = ways::derive(&super::inputs(domain, flight.project, &facts, flight.kind, items.as_slice(), None, None));
    ways::View::Proposal { before, after }
}

fn proposal_name(flight: &Flight) -> Box<[u8]> {
    let (prefix, who) = match flight.proposer {
        Proposer::Task(who) => (b"t".as_slice(), who),
        Proposer::Party(who) => (b"p".as_slice(), who),
    };
    bytes::concat(&[prefix, Decimal::of(who).as_bytes(), b"/", Decimal::of(flight.number).as_bytes()])
}

fn decided(flight: &Flight) -> ways::View {
    not_drawn(&[b"proposal ", &proposal_name(flight), b" is decided; a decided proposal's paths aren't drawn yet."])
}

fn deliver(env: &Env<Limits>, decision: &mut Decision, reply: ReplyTo, view: ways::View) {
    super::super::emit(
        decision,
        &env.limits,
        crate::Delivery::ForgeRead { reply, answer: ForgeReadAnswer::View(Box::new(view)) },
    );
}
