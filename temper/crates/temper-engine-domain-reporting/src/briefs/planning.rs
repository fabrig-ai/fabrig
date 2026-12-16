//! Forge brief planning and its live bindings (jig/docs/design/domain/engine/briefs.md, 1.4).
use super::{
    DOCUMENT_KINDS, document_source, document_title, forge_brief_budget, forge_brief_kind, forge_brief_name,
    forge_kind_number,
};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, ops, parts, settings::Budgets};
use jig_domain_core_vocabulary::brief::{GatherMissing, GatherPlaced};
use skein_lib::{List, Map, Queue, Time, Token};
use temper_engine_domain_boundary::{
    BriefBody, BriefKind, BriefSection, ForgeBriefKind,
    routing::{PartNames, Work},
};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;

#[derive(Hash, Debug)]
pub struct BriefConnector {
    pub task: u64,
    pub kind: u16,
    pub gatherable: bool,
}

/// One preparation's borrowed connector state and work queue. The root owns the
/// names and routes the resulting work in the same order as the plan.
#[derive(Debug)]
pub struct Planning<'a> {
    pub connector: u16,
    pub limits: &'a Limits,
    pub name_limits: &'a Limits,
    pub budgets: Budgets,
    pub forge: &'a forge::Domain,
    pub bindings: &'a mut Map<Token, BriefConnector>,
    pub titles: &'a mut Map<u64, Box<[Box<[u8]>]>>,
    pub names: &'a mut PartNames,
    pub work: &'a mut Queue<Work>,
}

#[derive(Debug)]
pub struct AgentSections {
    pub start: Option<forge::BriefSource>,
    pub decided: Option<forge::BriefSource>,
}

impl Planning<'_> {
    fn bind_documents(&mut self, context: &parts::Preparation, plan: &mut List<parts::Section>) {
        if context.documents.is_empty() {
            return;
        }
        // Index titles by the preparation's document indices, even if another connector owns one.
        let mut titles = List::with_capacity(self.limits.tasks.charter_documents);
        for (index, document) in context.documents.iter().enumerate() {
            if document.connector != self.connector {
                titles.push(Box::<[u8]>::from([])).expect("charter document limit");
                continue;
            }
            let source = document_source(document);
            titles.push(document_title(document, source.as_ref())).expect("charter document limit");
            let index = u16::try_from(index).expect("bounded document index");
            let kind = DOCUMENT_KINDS.checked_add(index).expect("document kind");
            let token = self.bind(context.task, kind, source.is_some());
            if let Some(document) = source {
                self.work
                    .push(Work::Forge(forge::Event::PlanDocument { section: token, document: Box::new(document) }));
            }
            plan.push(parts::Section {
                token,
                kind,
                name: b"document",
                size: 0,
                limit: self.limits.brief.budgets.document,
                priority: parts::DOCUMENT_PRIORITY,
                required: false,
                document: Some(index),
            })
            .expect("one section per charter document");
        }
        drop(self.titles.insert(context.task, titles.into_boxed()).expect("one title list per live task"));
    }

    fn plan_home_access(
        &mut self,
        context: &parts::Preparation,
        parent: Option<u64>,
        design: Option<forge::DotGoal>,
        documents: Option<u64>,
        plan: &mut List<parts::Section>,
    ) {
        let Some(home) = self.forge.home(context.project) else { return };
        if let Some(parent) = parent
            && let Some(change) = self.forge.change(parent)
            && let Some((child, _)) = change.delegate
            && child == context.task
        {
            return;
        }
        if design.is_none()
            && temper_engine_domain_procedures::workspace::unheld_run_branch(
                self.forge,
                self.connector,
                self.name_limits,
                context.root,
                context.task,
                home,
            ) != Some(true)
        {
            return;
        }
        let source = forge::BriefSource::Home {
            repository: home.provider,
            design: design.is_some(),
            dot_goal: design.unwrap_or_default(),
            documents,
        };
        let limit = forge_brief_budget(&ForgeBriefKind::Home, &self.limits.brief);
        self.plan_forge_section(context.task, source, None, 5, limit, plan);
    }

    fn bind(&mut self, task: u64, kind: u16, gatherable: bool) -> Token {
        let token = self.names.fresh();
        self.bindings.insert(token, BriefConnector { task, kind, gatherable }).expect("one binding per planned token");
        token
    }

    fn plan_forge_section(
        &mut self,
        task: u64,
        source: forge::BriefSource,
        partner: Option<Token>,
        priority: u16,
        limit: u32,
        plan: &mut List<parts::Section>,
    ) -> Token {
        let kind = forge_kind_number(&forge_brief_kind(&source));
        // An owner can work without the guide, but a change needs to know its pinned input.
        let required = match &source {
            forge::BriefSource::ChatFiles { .. } | forge::BriefSource::DecidedItems { .. } => false,
            forge::BriefSource::Documents { from, .. } => match from {
                forge::DocumentsBrief::Chat | forge::DocumentsBrief::Work => false,
                forge::DocumentsBrief::Goal(_) | forge::DocumentsBrief::Handed(_) => true,
            },
            forge::BriefSource::Home { .. }
            | forge::BriefSource::Exits { .. }
            | forge::BriefSource::Ways { .. }
            | forge::BriefSource::Recipes { .. }
            | forge::BriefSource::Findings { .. }
            | forge::BriefSource::CopyLandingRepair { .. }
            | forge::BriefSource::Ci { .. }
            | forge::BriefSource::Reviews { .. }
            | forge::BriefSource::Change { .. }
            | forge::BriefSource::ChangeReviews { .. }
            | forge::BriefSource::ChangeLandingFailure { .. }
            | forge::BriefSource::Pull { .. }
            | forge::BriefSource::Document
            | forge::BriefSource::Request { .. } => true,
        };
        let token = self.bind(task, kind, true);
        self.work.push(Work::Forge(forge::Event::PlanBrief { section: token, source, partner }));
        plan.push(parts::Section {
            name: forge_brief_name(kind),
            kind,
            token,
            size: 0,
            limit,
            priority,
            required,
            document: None,
        })
        .expect("one section per planned source");
        token
    }

    pub fn plan(
        &mut self,
        context: &parts::Preparation,
        design: Option<forge::DotGoal>,
        documents: Option<forge::BriefSource>,
        agent: AgentSections,
    ) -> Box<[parts::Section]> {
        let parent = match context.requester {
            ops::Party::Task(parent) => Some(parent),
            ops::Party::Person(_) | ops::Party::Deployment { .. } => None,
        };
        let mut plan =
            List::with_capacity(u32::try_from(context.documents.len()).expect("bounded documents").saturating_add(7));
        if let ops::Executor::Agent { .. } = context.executor {
            // The copy holder identifies both a chat and a Pair from the previous build.
            if self.forge.copy(context.task).is_some() {
                let limit = forge_brief_budget(&ForgeBriefKind::Exits, &self.limits.brief);
                let directory = if let Some(forge::BriefSource::ChatFiles { documents, .. }) = &documents {
                    *documents
                } else if let Some(forge::BriefSource::Documents { directory, .. }) = &documents {
                    Some(*directory)
                } else {
                    None
                };
                let source =
                    forge::BriefSource::Exits { project: context.project, documents: directory, budgets: self.budgets };
                if let Some(repair) = self.forge.copy_repair_brief(context.task) {
                    let ci = forge_brief_budget(&ForgeBriefKind::Ci, &self.limits.brief);
                    self.plan_forge_section(context.task, repair, None, 1, ci, &mut plan);
                }
                self.plan_forge_section(context.task, source, None, 5, limit, &mut plan);
            } else if let Some(source) = agent.start {
                let limit = forge_brief_budget(&forge_brief_kind(&source), &self.limits.brief);
                self.plan_forge_section(context.task, source, None, 5, limit, &mut plan);
            }
            let mut home_documents = None;
            if let Some(source) = documents {
                let limit = if let forge::BriefSource::ChatFiles { .. } = &source {
                    forge::CHAT_FILES_SECTION_BYTES
                } else {
                    forge::DOCUMENTS_SECTION_BYTES
                };
                if let forge::BriefSource::Documents { directory, .. } = &source
                    && design.is_some()
                {
                    home_documents = Some(*directory);
                } else {
                    self.plan_forge_section(context.task, source, None, 5, limit, &mut plan);
                }
            }
            self.plan_home_access(context, parent, design, home_documents, &mut plan);
            self.bind_documents(context, &mut plan);
            if let Some(parent) = parent {
                self.plan_delegate(context, parent, false, &mut plan);
            }
            let limit = forge_brief_budget(&ForgeBriefKind::Findings, &self.limits.brief);
            if let Some(source) = self.forge.findings_brief(context.project, context.task, limit) {
                self.plan_forge_section(context.task, source, None, 5, limit, &mut plan);
            }
            // The preparation's slots already exclude the charter's documents.
            let mut slots = context.slots;
            for section in &plan {
                if section.document.is_none() {
                    slots = slots.saturating_sub(1);
                }
            }
            if slots != 0
                && let Some(source) = agent.decided
            {
                let limit = forge_brief_budget(&ForgeBriefKind::DecidedItems, &self.limits.brief);
                self.plan_forge_section(context.task, source, None, 6, limit, &mut plan);
            }
        } else if let ops::Executor::Person(_) = context.executor
            && let Some(parent) = parent
        {
            self.plan_delegate(context, parent, true, &mut plan);
        }
        plan.into_boxed()
    }

    fn plan_delegate(
        &mut self,
        context: &parts::Preparation,
        parent: u64,
        only_direct_gate: bool,
        plan: &mut List<parts::Section>,
    ) {
        let Some(row) = self.forge.change(parent) else { return };
        let Some((child, ref delegate)) = row.delegate else { return };
        if row.terminal() || child != context.task {
            return;
        }
        let (section, why) = if let Some(current) = self.forge.brief_change_head(row) {
            let (head, base) = if let forge_change::Delegate::Gate { head, .. } = delegate {
                (*head, forge::change_words::review_base_parameter(&context.spec.parameters))
            } else {
                if only_direct_gate {
                    return;
                }
                (current, None)
            };
            let head = forge::BriefCommit(head);
            (forge::BriefSource::Change { task: row.task, head, base }, direct_reason(row.task, head, delegate))
        } else {
            if only_direct_gate {
                return;
            }
            let Some((number, _, _, head)) = row.review_target() else { return };
            let item = forge::BriefItem { repository: row.repository.repository, number };
            let head = forge::BriefCommit(head);
            (forge::BriefSource::Pull { item, head }, pull_reason(item, head, delegate))
        };
        let mut pull_limit = self.limits.brief.budgets.pull;
        let mut reason = None;
        if let Some(why) = why {
            let limit = forge_brief_budget(&forge_brief_kind(&why), &self.limits.brief);
            let mut left = context.budget.saturating_sub(limit);
            for claim in &context.core {
                left = left.saturating_sub(claim.size.min(claim.limit));
            }
            // If the claims leave nothing, the sizes and priorities decide after gathering.
            if left > 0 {
                pull_limit = pull_limit.min(left);
            }
            reason = Some(self.plan_forge_section(context.task, why, None, 5, limit, plan));
        }
        self.plan_forge_section(context.task, section, reason, 6, pull_limit, plan);
    }
}

fn pull_reason(
    item: forge::BriefItem,
    head: forge::BriefCommit,
    delegate: &forge_change::Delegate,
) -> Option<forge::BriefSource> {
    match delegate {
        forge_change::Delegate::Repair(forge_change::Repair::Review { head: reviewed }) => {
            Some(forge::BriefSource::Request { item, head, reviewed: forge::BriefCommit(*reviewed) })
        }
        forge_change::Delegate::Repair(forge_change::Repair::Gate(_)) => {
            Some(forge::BriefSource::Reviews { item, head })
        }
        forge_change::Delegate::Repair(
            forge_change::Repair::Ci
            | forge_change::Repair::LandingAt { .. }
            | forge_change::Repair::Landing { .. }
            | forge_change::Repair::Semantic,
        ) => Some(forge::BriefSource::Ci { item, head }),
        forge_change::Delegate::Repair(
            forge_change::Repair::TemperDir { .. }
            | forge_change::Repair::Owner { .. }
            | forge_change::Repair::Approval { .. },
        )
        | forge_change::Delegate::Resolve { .. }
        | forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Produce
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Land { .. }
        | forge_change::Delegate::Finish
        | forge_change::Delegate::Gate { .. } => None,
    }
}

fn direct_reason(task: u64, head: forge::BriefCommit, delegate: &forge_change::Delegate) -> Option<forge::BriefSource> {
    match delegate {
        forge_change::Delegate::Repair(forge_change::Repair::Gate(_)) => {
            Some(forge::BriefSource::ChangeReviews { task, head })
        }
        forge_change::Delegate::Repair(
            forge_change::Repair::Landing { .. } | forge_change::Repair::LandingAt { .. },
        ) => Some(forge::BriefSource::ChangeLandingFailure { task, head }),
        forge_change::Delegate::Repair(
            forge_change::Repair::Review { .. }
            | forge_change::Repair::Ci
            | forge_change::Repair::Semantic
            | forge_change::Repair::TemperDir { .. }
            | forge_change::Repair::Owner { .. }
            | forge_change::Repair::Approval { .. },
        )
        | forge_change::Delegate::Resolve { .. }
        | forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Produce
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Land { .. }
        | forge_change::Delegate::Finish
        | forge_change::Delegate::Gate { .. } => None,
    }
}

#[must_use]
pub fn gather(
    bindings: &Map<Token, BriefConnector>,
    connector: u16,
    limits: &Limits,
    task: u64,
    section: Token,
    budget: u32,
    deadline: Time,
) -> Option<Work> {
    let row = bindings.get(&section)?;
    if row.task != task {
        return None;
    }
    if row.gatherable {
        Some(Work::Forge(forge::Event::GatherPlanned {
            task,
            section,
            parts: limits.brief.parts,
            bytes: budget,
            ci_budget: limits.brief.budgets.ci,
            deadline,
        }))
    } else {
        let failure = parts::Failure {
            fate: parts::Fate::Permanent,
            section: forge_brief_name(row.kind),
            words: Box::from(b"the connector cannot hold this section".as_slice()),
        };
        Some(Work::Connector(Connector(connector), Up::Parts(parts::Up::Failed { task, section, failure })))
    }
}

#[must_use]
pub fn cut(bindings: &Map<Token, BriefConnector>, task: u64, section: Token, size: u32) -> Option<Work> {
    if let Some(row) = bindings.get(&section)
        && row.task == task
    {
        Some(Work::Forge(forge::Event::CutBrief { section, bytes: size }))
    } else {
        None
    }
}

pub fn retire(bindings: &mut Map<Token, BriefConnector>, task: u64, section: Token) {
    if let Some(row) = bindings.get(&section)
        && row.task == task
    {
        bindings.remove(&section);
    }
}

/// Turn the engine's ordered brief into owned assignment sections, charging it once.
pub fn take_sections(
    forge: &mut forge::Domain,
    connector_number: u16,
    bindings: &mut Map<Token, BriefConnector>,
    titles: &mut Map<u64, Box<[Box<[u8]>]>>,
    task: u64,
    brief: Box<[GatherPlaced]>,
    dropped_design: bool,
) -> Box<[BriefSection]> {
    let mut sections = List::with_capacity(u32::try_from(brief.len()).expect("bounded brief sections"));
    for placed in brief {
        let section = match placed {
            GatherPlaced::Core { kind, text } => {
                BriefSection { kind: BriefKind::Core(kind), body: BriefBody::Text(text) }
            }
            GatherPlaced::CoreMissing { kind, why } => {
                BriefSection { kind: BriefKind::Core(kind), body: BriefBody::Missing(why) }
            }
            GatherPlaced::Connector { connector, kind, token, size } => {
                assert_eq!(connector, connector_number, "only the forge serves sections");
                retire(bindings, task, token);
                let body = match forge.take_brief(token) {
                    Some(bytes) if skein_lib::len_u64(bytes.len()) == u64::from(size) => BriefBody::Text(bytes),
                    Some(_) | None => BriefBody::Missing(GatherMissing::Failed),
                };
                BriefSection { kind: BriefKind::Forge(placed_brief_kind(titles, task, kind)), body }
            }
            GatherPlaced::Missing { connector, kind, why } => {
                assert_eq!(connector, connector_number, "only the forge serves sections");
                BriefSection {
                    kind: BriefKind::Forge(placed_brief_kind(titles, task, kind)),
                    body: BriefBody::Missing(why),
                }
            }
        };
        // The Home section from a design plan describes delivery, not inspection.
        if !dropped_design || section.kind != BriefKind::Forge(ForgeBriefKind::Home) {
            sections.push(section).expect("at most one section per placed input");
        }
    }
    drop(titles.remove(&task));
    sections.into_boxed()
}

fn placed_brief_kind(titles: &Map<u64, Box<[Box<[u8]>]>>, task: u64, kind: u16) -> ForgeBriefKind {
    let Some(index) = kind.checked_sub(DOCUMENT_KINDS) else { return numbered_brief_kind(kind) };
    let titles = titles.get(&task).expect("planned document titles");
    ForgeBriefKind::Document(titles.get(usize::from(index)).expect("document kind index").clone())
}

fn numbered_brief_kind(kind: u16) -> ForgeBriefKind {
    match kind {
        1 => ForgeBriefKind::Ci,
        2 => ForgeBriefKind::Reviews,
        3 => ForgeBriefKind::Pull,
        4 => ForgeBriefKind::Home,
        5 => ForgeBriefKind::Exits,
        6 => ForgeBriefKind::Documents,
        7 => ForgeBriefKind::Ways,
        8 => ForgeBriefKind::Recipes,
        9 => ForgeBriefKind::Findings,
        10 => ForgeBriefKind::DecidedItems,
        11 => ForgeBriefKind::Change,
        _ => unreachable!("unknown fixed forge section kind"),
    }
}
