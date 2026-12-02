//! Ways pages from the selected project facts and forge settings.
use alloc::boxed::Box;
use jig_domain_core::{documents, reads::ProjectFacts};
use jig_domain_core_vocabulary::people::{Kind, Proposer, TemplateExecutor};
use skein_lib::{Decimal, List, Map, Token, bytes};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_translate::project_ways::{self, not_drawn};
use temper_engine_domain_ways as ways;
mod address;
pub mod batch;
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

/// A view drawn from the available facts, or a proposal that needs a core read.
#[derive(Debug)]
pub enum ViewRead {
    Drawn(ways::View),
    Proposal { proposer: Proposer, number: u64 },
}

/// Draw a self-contained view or tell the root which proposal it needs to read.
#[must_use]
#[expect(clippy::too_many_arguments, reason = "the view uses the admitted reader and deployment drawing settings")]
pub fn draw(
    forge: &forge::Domain,
    connector: u16,
    charters: u32,
    project: u32,
    facts: &ProjectFacts,
    kind: Kind,
    stock: &[ways::StockWay],
    line: &[u8],
) -> ViewRead {
    let view = match parse(line) {
        Address::Way(name) => way(&project_ways::document(facts, forge, connector, project, kind, stock), &name),
        Address::Path { repository, branch, revision } => match old_revision(facts.settings.newest, revision) {
            Some(view) => view,
            None => path(forge, connector, project, facts, kind, &repository, branch.as_deref()),
        },
        Address::Charter { number, revision } => match old_revision(facts.settings.newest, revision) {
            Some(view) => view,
            None => project_ways::charter_card(facts, forge, connector, project, kind, number),
        },
        Address::Roles => draw_roles(forge, connector, charters, project, facts, kind),
        Address::Rule { kind: rule_kind, number } => {
            project_ways::rule_card(facts, forge, connector, project, kind, rule_kind, number)
        }
        Address::Proposal { proposer, number } => return ViewRead::Proposal { proposer, number },
        Address::Unknown => not_drawn(&[
            b"no view ",
            line,
            "; views: way NAME · path OWNER/NAME [BRANCH] · proposal tN/K · charter N · rule K/N.".as_bytes(),
        ]),
    };
    ViewRead::Drawn(view)
}

const ASKING_TEMPLATE: u32 = 5;
const DRAFTING_TEMPLATE: u32 = 6;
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
    let inputs = project_ways::inputs(facts, forge, connector, project, kind, &[], None, None);
    let path = ways::derive(&inputs);
    let coordinator = match inputs.start {
        ways::Start::Chat | ways::Start::Way(_) => None,
        ways::Start::Goal { charter, .. } => Some(charter),
    };
    let mut review = false;
    for stop in &path.stops {
        review |= stop.step == ways::Step::Review;
    }
    let copy_chat = project_ways::chat_charter(facts, connector);
    let mut roles = List::<(u32, ways::Card)>::with_capacity(charters);
    for (number, when, name) in [
        (template(facts, 1), b"For each chat".as_slice(), b"Chat".as_slice()),
        (template(facts, ASKING_TEMPLATE), b"When you ask", b"Ask temper"),
        (template(facts, DRAFTING_TEMPLATE), b"When you start a draft", b"Drafter"),
        (coordinator, b"For each goal", b"Coordinator"),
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
    for (_, follow) in forge.follows(project).as_ref() {
        let Some(producer) = &follow.producer else { continue };
        let Some(Some(number)) = settings::producer_charter(producer) else { continue };
        push(forge, facts, &mut roles, number, b"For each follow change", b"Follow's coding agent", false);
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
pub fn way(document: &ways::WaysDocument, name: &[u8]) -> ways::View {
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

#[must_use]
pub fn path(
    forge: &forge::Domain,
    connector: u16,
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
                connector,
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
        if key.scope != project {
            continue;
        }
        let edit = match edit {
            settings::Edit::Set(value) => ways::Edit::Set(value.value.clone()),
            settings::Edit::Remove | settings::Edit::Reset => ways::Edit::Remove,
        };
        items.push(ways::Item { kind: key.kind, scope: key.scope, number: key.number, edit }).expect("proposal items");
    }
    Some(items)
}

/// Draw the path before and after the pending project edits.
#[must_use]
pub fn draw_proposal(
    forge: &forge::Domain,
    connector: u16,
    facts: &ProjectFacts,
    flight: &Flight,
    items: &[ways::Item],
) -> ways::View {
    let before =
        ways::derive(&project_ways::inputs(facts, forge, connector, flight.project, flight.kind, &[], None, None));
    let after =
        ways::derive(&project_ways::inputs(facts, forge, connector, flight.project, flight.kind, items, None, None));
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
