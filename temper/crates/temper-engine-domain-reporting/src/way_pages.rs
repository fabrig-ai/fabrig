//! Ways pages from the selected project facts and forge settings (temper/docs/design/domain/copies/ways.md, 4).
use alloc::boxed::Box;
use jig_domain_contract::{ops::Party, requests};
use jig_domain_core::{documents, reads::ProjectFacts};
use jig_domain_core_vocabulary::people::{Kind, Proposer, TemplateExecutor};
use skein_lib::{Decimal, List, Map, Token, bytes};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_translate::project_ways::{self, not_drawn};
use temper_engine_domain_ways as ways;
mod address;
pub mod batch;
mod composition;
pub mod copy;
pub mod take;
pub mod written;
pub use address::{Address, parse};
#[derive(Hash, Debug)]
pub struct Flight {
    pub project: u32,
    pub party: u64,
    pub kind: Kind,
    pub reply: Token,
    pub proposer: Proposer,
    pub number: u64,
}

#[derive(Hash, Debug)]
pub struct Views {
    reading: Map<Token, Flight>,
}
impl Views {
    #[must_use]
    pub fn new(capacity: u32) -> Self {
        Self { reading: Map::with_capacity(capacity) }
    }
    pub fn begin(&mut self, token: Token, flight: Flight) -> bool {
        self.reading.insert(token, flight).is_ok()
    }
    pub fn take(&mut self, token: &Token) -> Option<Flight> {
        self.reading.remove(token)
    }
    #[must_use]
    pub fn contains_key(&self, token: &Token) -> bool {
        self.reading.contains_key(token)
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.reading.is_empty()
    }
}

/// A view drawn from the available facts, or a view that needs another read.
#[derive(Debug)]
pub enum ViewRead {
    Drawn(ways::View),
    Proposal { proposer: Proposer, number: u64 },
    CopyWay { task: u64, name: Box<[u8]> },
}

/// Resolve the person a run serves (temper/docs/design/domain/agent/tools-ways.md, 5).
#[must_use]
pub fn run_reader(caller: &requests::Caller) -> Option<u64> {
    if let Some(person) = person(caller.delegation.requester) {
        return Some(person);
    }
    for ancestor in &caller.context.lineage {
        if let Some(person) = person(ancestor.requester) {
            return Some(person);
        }
    }
    None
}

fn person(party: Party) -> Option<u64> {
    match party {
        Party::Person(person) => Some(person),
        Party::Task(_) | Party::Deployment { .. } => None,
    }
}

/// Draw a self-contained view or tell the root which proposal it needs to read.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "the view uses the reader's project facts and the project's display name"
)]
pub fn draw(
    forge: &forge::Domain,
    connector: u16,
    charters: u32,
    project: u32,
    facts: &ProjectFacts,
    kind: Kind,
    line: &[u8],
    project_name: Option<&[u8]>,
) -> ViewRead {
    let view = match parse(line) {
        Address::Way { name, task: None } => way_now_named(forge, project, facts, kind, &name, project_name),
        Address::Path { repository, branch, revision } => match old_revision(facts.settings.newest, revision) {
            Some(view) => view,
            None => path(forge, project, facts, kind, &repository, branch.as_deref()),
        },
        Address::Charter { number, revision } => match old_revision(facts.settings.newest, revision) {
            Some(view) => view,
            None => project_ways::charter_card(facts, forge, connector, project, kind, number),
        },
        Address::Roles => draw_roles(forge, connector, charters, project, facts, kind),
        Address::Rule { kind: rule_kind, number } => {
            project_ways::rule_card(facts, forge, project, kind, rule_kind, number)
        }
        Address::Proposal { proposer, number } => return ViewRead::Proposal { proposer, number },
        Address::Way { name, task: Some(task) } => return ViewRead::CopyWay { task, name },
        Address::Unknown => not_drawn(&[
            b"no view ",
            line,
            "; views: way NAME [tN] · path OWNER/NAME [BRANCH] · proposal tN/K · charter N · rule K/N.".as_bytes(),
        ]),
    };
    ViewRead::Drawn(view)
}

/// Draw the project's offered way from held facts, without a forge read.
/// The project number stands in for its display name in a missing-way reason.
#[must_use]
fn way_now(forge: &forge::Domain, project: u32, facts: &ProjectFacts, kind: Kind, name: &[u8]) -> ways::View {
    way_now_named(forge, project, facts, kind, name, None)
}

fn way_now_named(
    forge: &forge::Domain,
    project: u32,
    facts: &ProjectFacts,
    kind: Kind,
    name: &[u8],
    project_name: Option<&[u8]>,
) -> ways::View {
    use ways::work::Refusal;
    // The existing client wire's WayView line bound; a way file normally reads at most 160 bytes.
    const LINE_BYTES: usize = 256;
    match project_ways::offered_way(facts, forge, project, kind, name) {
        Ok(Some(row)) => {
            let Some(path) = row.path else { return not_drawn(&[b"way ", name, b" lands nothing; it has no path"]) };
            let line = row.line.unwrap_or_default();
            let line = if line.len() > LINE_BYTES { bytes::utf8_prefix(&line, LINE_BYTES).into() } else { line };
            ways::View::Way(ways::WayView { name: row.name, line, path, current: true })
        }
        Err(Refusal::Unread) => not_drawn(&[b".temper/: the home's tree isn't read yet"]),
        Ok(None)
        | Err(
            Refusal::Damaged { .. }
            | Refusal::Unresolved(_)
            | Refusal::Approval(_)
            | Refusal::Words(_)
            | Refusal::Core(_),
        ) => {
            let number = Decimal::of(u64::from(project));
            not_drawn(&[project_name.unwrap_or(number.as_bytes()), b" offers no way ", name])
        }
    }
}

const ASKING_TEMPLATE: u32 = 5;
const STATUS_CHARTER: u32 = 9;
#[must_use]
pub fn draw_roles(
    forge: &forge::Domain,
    connector: u16,
    charters: u32,
    project: u32,
    facts: &ProjectFacts,
    kind: Kind,
) -> ways::View {
    let inputs = project_ways::inputs(facts, forge, project, kind, &[], None, None);
    let path = ways::derive(&inputs);
    let mut review = false;
    for stop in &path.stops {
        review |= stop.step == ways::Step::Review;
    }
    let copy_chat = project_ways::chat_charter(facts, connector);
    let mut roles = List::<(u32, ways::Card)>::with_capacity(charters);
    for (number, when, name) in [
        (template(facts, 1), b"For each chat".as_slice(), b"Chat".as_slice()),
        (template(facts, ASKING_TEMPLATE), b"When you ask", b"Ask temper"),
        (Some(inputs.producer), b"For each change", b"Coding agent"),
        (if review { Some(inputs.reviewer) } else { None }, b"For each change", b"Reviewer"),
        (Some(STATUS_CHARTER), b"When you look at Home after landings or findings", b"Status agent"),
    ] {
        let Some(number) = number else { continue };
        push(forge, facts, &mut roles, number, when, name, copy_chat == Some(number));
    }
    for charter in &facts.charters {
        if forge.standing_task(project, charter.number).is_some() {
            push(forge, facts, &mut roles, charter.number, b"For each standing role", b"Standing role", false);
        }
    }
    ways::View::Roles(roles.into_boxed())
}

fn push(
    forge: &forge::Domain,
    facts: &ProjectFacts,
    roles: &mut List<(u32, ways::Card)>,
    number: u32,
    when: &[u8],
    name: &[u8],
    in_copy: bool,
) {
    for (charter, _) in &*roles {
        if *charter == number {
            return;
        }
    }
    if let Some(agent) = project_ways::agent(facts, number, in_copy) {
        let does = forge.charter_words(number).unwrap_or(&agent.asked);
        let who = ways::role_who(when, does);
        roles.push((number, ways::role_card(&agent, &who, name))).expect("one role per configured charter");
    }
}

fn template(facts: &ProjectFacts, number: u32) -> Option<u32> {
    for template in &facts.templates {
        if template.number == number {
            return match template.executor {
                TemplateExecutor::Charter(charter) => Some(charter),
                TemplateExecutor::Chosen => None,
            };
        }
    }
    None
}

#[must_use]
pub fn old_revision(newest: u32, revision: Option<u32>) -> Option<ways::View> {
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

#[must_use]
pub fn path(
    forge: &forge::Domain,
    project: u32,
    facts: &ProjectFacts,
    kind: Kind,
    name: &[u8],
    branch: Option<&[u8]>,
) -> ways::View {
    for repository in &forge.readable_repositories(project) {
        if bytes::concat(&[&repository.owner, b"/", &repository.name]).as_ref() == name {
            return ways::View::Path(ways::derive(&project_ways::inputs(
                facts,
                forge,
                project,
                kind,
                &[],
                Some(repository),
                branch,
            )));
        }
    }
    not_drawn(&[b"no repository ", name, b" in this project."])
}

/// Edits kept for the pending proposal, projected onto this project's path inputs.
#[must_use]
pub fn proposal_items(forge: &forge::Domain, project: u32, proposal: &documents::Proposal) -> Option<List<ways::Item>> {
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
    let key = key?;
    let kept = forge.proposal_settings(key);
    if kept.is_empty() {
        return None;
    }
    let mut items = List::uncapped();
    for (key, edit) in &kept {
        if !proposal_scope(key, project) {
            continue;
        }
        let edit = match edit {
            settings::Edit::Set(value) => ways::Edit::Set(value.value.clone()),
            settings::Edit::Reset if key.kind == 1 && key.scope == 0 => {
                match forge.default_deployment_rule(key.number) {
                    Some(rule) => ways::Edit::Set(settings::Value::Rule(rule.clone())),
                    None => ways::Edit::Remove,
                }
            }
            settings::Edit::Remove | settings::Edit::Reset => ways::Edit::Remove,
        };
        items.push(ways::Item { kind: key.kind, scope: key.scope, number: key.number, edit }).expect("proposal items");
    }
    Some(items)
}

fn proposal_scope(key: &settings::SettingKey, project: u32) -> bool {
    key.scope == project || (key.kind == 1 && key.scope == 0)
}

/// Draw the path before and after the pending project edits.
#[must_use]
pub fn draw_proposal(forge: &forge::Domain, facts: &ProjectFacts, flight: &Flight, items: &[ways::Item]) -> ways::View {
    let before = ways::derive(&project_ways::inputs(facts, forge, flight.project, flight.kind, &[], None, None));
    let after = ways::derive(&project_ways::inputs(facts, forge, flight.project, flight.kind, items, None, None));
    ways::View::Proposal { before, after }
}

#[must_use]
pub fn proposal_name(flight: &Flight) -> Box<[u8]> {
    let (prefix, who) = match flight.proposer {
        Proposer::Task(who) => (b"t".as_slice(), who),
        Proposer::Party(who) => (b"p".as_slice(), who),
    };
    bytes::concat(&[prefix, Decimal::of(who).as_bytes(), b"/", Decimal::of(flight.number).as_bytes()])
}

#[must_use]
pub fn decided(flight: &Flight) -> ways::View {
    not_drawn(&[b"proposal ", &proposal_name(flight), b" is decided; a decided proposal's paths aren't drawn yet."])
}

#[cfg(test)]
mod proposal_tests {
    use super::{proposal_scope, settings};

    #[test]
    fn proposal_preview_keeps_deployment_rules_but_not_other_projects_edits() {
        let key = |kind, scope| settings::SettingKey { kind, scope, number: 1, slot: settings::SettingSlot::Change };
        assert!(proposal_scope(&key(1, 0), 5));
        assert!(proposal_scope(&key(14, 5), 5));
        assert!(!proposal_scope(&key(14, 6), 5));
        assert!(!proposal_scope(&key(3, 0), 5));
    }
}
