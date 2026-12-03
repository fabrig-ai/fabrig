//! Settings kind 12 resolves an offered change start with no role grant (temper/docs/design/domain/forge/follows.md, 2 and 4).
use super::{
    Decision, Domain, Env, Limits, Refusal, Resolved, Selection, StartRecipe, WorkValues, catalog, resolution,
};
use alloc::boxed::Box;
use jig_domain_contract::settings::Roster;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_ways::work::offers::{self, Catalog, StartExecutor, start_executor, start_recipe};
use temper_protocol_temper_dir::{self as method, Way};

pub(in crate::route) struct FollowWay<'a> {
    pub project: u32,
    pub person: u64,
    pub name: Option<&'a [u8]>,
    pub roster: Option<&'a Roster>,
}

pub(in crate::route) fn resolve(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    input: FollowWay<'_>,
) -> Result<Resolved, Refusal> {
    let FollowWay { project, person, name, roster } = input;
    let catalog = catalog(domain, project)?;
    let label = bytes::concat(&[b"project ", Decimal::of(u64::from(project)).as_bytes()]);
    let way = select(&label, &catalog, name)?;
    let executor = start_executor(start_recipe(&way));
    if executor != StartExecutor::Change {
        return Err(Refusal::Words(bytes::concat(&[
            b"way `",
            &way.name,
            b"` starts with ",
            executor.subject(),
            b"; a follow's changes start a way whose start is a change",
        ])));
    }
    offers::check_start(&way)?;
    let selection = Selection { person, start: StartRecipe::Way(way), origin: catalog.origin(), grant: None, roster };
    resolution(domain, env, decision, project, &selection, &WorkValues::EMPTY)
}

fn select(project: &[u8], catalog: &Catalog<'_>, name: Option<&[u8]>) -> Result<Way, Refusal> {
    let result = offers::select(project, catalog, name);
    // As with the default, landing exits are not alternatives for this start.
    if let Some(name) = name
        && let Err(Refusal::Words(_)) = &result
    {
        let offered = offers::read_offered(catalog)?;
        let mut names: List<&[u8]> = List::uncapped();
        for way in &offered {
            if method::exit_kind(way) != Some(method::ExitKind::Landing) {
                if !names.is_empty() {
                    names.push(b", ").expect("separator per offered way");
                }
                names.push(&way.name).expect("one name per offered way");
            }
        }
        let listed = bytes::concat(names.as_slice());
        return Err(Refusal::Words(bytes::concat(&[
            b"way `",
            name,
            b"` isn't offered in ",
            project,
            b"; it offers ",
            if listed.is_empty() { b"none".as_slice() } else { &listed },
        ])));
    }
    result
}

pub(in crate::route) fn refusal_words(domain: &mut Domain, project: u32, why: Refusal) -> Box<[u8]> {
    match why {
        Refusal::Unread => {
            bytes::concat(&[b"project ", Decimal::of(u64::from(project)).as_bytes(), b"'s ways are not read yet"])
        }
        Refusal::Unresolved(why) => super::unresolved(why),
        Refusal::Words(words) | Refusal::Approval(words) => words,
        Refusal::Damaged { revision, fault } => damaged(domain, project, revision, fault),
        Refusal::Core(_) => unreachable!("way selection and resolution do not admit tasks"),
    }
}

#[expect(clippy::disallowed_methods, reason = "the way parser gives UTF-8 diagnostics")]
fn damaged(domain: &mut Domain, project: u32, revision: u64, fault: method::Fault) -> Box<[u8]> {
    let words = bytes::concat(&[b"the way does not resolve: ", &offers::fault_words(&fault)]);
    crate::route::diagnostics::emit(
        domain,
        crate::Fact::ProjectCharters(crate::ProjectChartersDiagnostic {
            project,
            revision,
            fault: crate::ProjectChartersFault::Unreadable {
                path: fault.path,
                line: fault.line,
                why: core::str::from_utf8(&fault.why).unwrap_or("not UTF-8").into(),
            },
        }),
    );
    words
}
