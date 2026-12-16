//! The root's person screen and translation of jig's admitted answers
//! (temper/docs/design/domain/forge/temper-dir.md, 5.2–5.3).
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_core as core;
use jig_domain_core_vocabulary::people;
use skein_lib::Env;
use temper_engine_domain_procedures::approval_tasks as approval;

use crate::{Domain, Limits, Work};

/// Refuse like jig when a person task isn't addressed to the party. Jig still
/// authenticates the act and checks the address, revision and approval state.
pub(in crate::route) fn refusal(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    act: &Act,
) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    for op in &act.ops {
        if let Op::TakePerson { task } | Op::AnswerPerson { task, .. } = op {
            let Some((project, change, key)) = approval::address(&domain.forge, *task) else { continue };
            let party = crate::route::page_reads::frame(domain, env, decision, sign_in).ok()?.party;
            let connector = jig_domain_contract::Connector(domain.config.forge_connector);
            let roster = super::project_roster(&mut domain.engine, env, connector, project)?;
            if !approval::eligible(&roster, party, key) {
                return Some(people::Refusal::Unknown);
            }
            if approval::already_approved(&domain.forge, change, key, party) {
                return Some(people::Refusal::Recipe {
                    words: b"you have approved this head already".as_slice().into(),
                });
            }
        }
    }
    None
}

pub(in crate::route) fn saved(domain: &mut Domain, record: &core::Record) {
    if let Some(event) = approval::ended(&domain.forge, record) {
        domain.work.push(Work::Forge(event));
    }
}
