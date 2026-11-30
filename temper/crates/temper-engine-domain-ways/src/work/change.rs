//! A change task takes its recorded policy from its recipe (temper/docs/design/protocol/way-file.md, 7.1).
use crate::resolving::RECIPE_OFFERS;
use alloc::boxed::Box;
use skein_lib::List;
use temper_protocol_temper_dir as dir;

use forge::change_way::{ChangeShare, ChangeWay, LandingCombine, WayCharter, WayGate, WayPathRule, WayRequirements};
use jig_domain_core::Core;
use jig_domain_core_vocabulary::{Charter, ProjectCharter, ProjectCharters};
use jig_domain_tasks as tasks;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_forge_vocabulary as forge;
use temper_protocol_ways::Combine;

#[derive(Debug)]
pub struct RecordedChange {
    pub way: Box<ChangeWay>,
    pub route: forge_change::Route,
    pub producing_llm: Option<tasks::LlmChoice>,
}

#[must_use]
pub fn read(
    core: &Core,
    context: &tasks::RunContext,
    text: &[u8],
    producing_llm: Option<tasks::LlmChoice>,
    reviewer: u32,
) -> Option<RecordedChange> {
    let revision = context.work_charters.unwrap_or(core.project_charters(context.project));
    let mut charters = List::uncapped();
    for number in core.current.offered_charters() {
        if let Some(charter) = core.charter(number) {
            charters.push(charter.clone()).expect("bounded charter catalogue");
        }
    }
    let charters = charters.into_boxed();
    read_for(
        &Policy {
            charters: &charters,
            catalogue: &core.settings.models,
            set: core.project_charter_set(context.project, revision),
            way: match &context.recipes {
                Some(work) => Some(work.name.as_ref()),
                None => None,
            },
        },
        context,
        None,
        text,
        producing_llm,
        reviewer,
    )
}

/// A named offer supplies its exit for charter references. A legacy offer
/// instead uses its holder's recorded way. Models are resolved for the change.
#[must_use]
pub fn read_for(
    policy: &Policy<'_>,
    context: &tasks::RunContext,
    exit: Option<&[u8]>,
    text: &[u8],
    producing_llm: Option<tasks::LlmChoice>,
    reviewer: u32,
) -> Option<RecordedChange> {
    let raw = dir::read_change(text).ok()?;
    let route = match raw.questions {
        dir::Questions::None => forge_change::Route::None,
        dir::Questions::Up => forge_change::Route::Up,
    };
    let producer = match raw.producer {
        Some(producer) => Some(charter(policy, exit, producer)?),
        None => None,
    };
    let producing_llm = match producing_llm {
        Some(choice) => Some(choice),
        None => match &producer {
            Some(charter) => choice(policy, context, charter, raw.producer_llm.as_ref()),
            None => None,
        },
    };
    let mut gates = List::with_capacity(u32::try_from(raw.gates.len()).ok()?);
    let reviewer = policy.numbered(reviewer);
    for gate in raw.gates {
        let charter =
            gate_charter(policy, exit, reviewer, policy.set, gate.charter, gate.lens.is_some() || gate.llm.is_some())?;
        let llm = choice(policy, context, &charter, gate.llm.as_ref());
        gates
            .push(WayGate {
                name: gate.name,
                defaults: gate.from == dir::GateFrom::Defaults,
                charter,
                path_only: gate.path_only,
                llm,
                blocking: !gate.advisory,
                freshness: match gate.freshness {
                    dir::Freshness::Exact => forge_change::Freshness::Exact,
                    dir::Freshness::Clean => forge_change::Freshness::Clean,
                },
                lens: gate.lens,
            })
            .ok()?;
    }
    let mut rules = List::with_capacity(u32::try_from(raw.rules.len()).ok()?);
    for rule in raw.rules {
        rules
            .push(WayPathRule {
                patterns: rule.patterns,
                landing: landing(rule.ci, rule.up_to_date, rule.approvals),
                gates: rule.gates,
                unless_only: rule.unless_only,
            })
            .ok()?;
    }
    #[expect(clippy::manual_map, reason = "step code reads the recorded work without a closure")]
    let name = match &context.recipes {
        Some(work) => Some(work.name.clone()),
        None => None,
    };
    let way = ChangeWay {
        producer,
        landing: landing(raw.landing.ci, raw.landing.up_to_date, raw.landing.approvals),
        gates: gates.into_boxed(),
        rules: rules.into_boxed(),
        way: name,
        priority: raw.priority,
        share: match raw.share {
            Some(raw) => Some(ChangeShare {
                alone: raw.alone,
                with: raw.with,
                at_most: raw.at_most,
                combine: match raw.combine {
                    Some(Combine::Merge) => Some(LandingCombine::Merge),
                    Some(Combine::Squash) => Some(LandingCombine::Squash),
                    None => None,
                },
            }),
            None => None,
        },
    };
    Some(RecordedChange { way: Box::new(way), route, producing_llm })
}

/// Offered settings and retained recipe identity used to read a change's policy.
#[derive(Debug)]
pub struct Policy<'a> {
    pub charters: &'a [Charter],
    pub catalogue: &'a [jig_domain_core_vocabulary::Model],
    pub set: Option<&'a ProjectCharters>,
    pub way: Option<&'a [u8]>,
}

impl Policy<'_> {
    #[expect(clippy::manual_find, reason = "scan the offered charters without a closure")]
    fn numbered(&self, number: u32) -> Option<&Charter> {
        for charter in self.charters {
            if charter.number == number {
                return Some(charter);
            }
        }
        None
    }
    fn named(&self, name: &[u8]) -> Option<u32> {
        for charter in self.charters {
            if charter.name.as_deref() == Some(name) {
                return Some(charter.number);
            }
        }
        None
    }
}

fn choice(
    policy: &Policy<'_>,
    context: &tasks::RunContext,
    charter: &WayCharter,
    named: Option<&dir::WayLlm>,
) -> Option<tasks::LlmChoice> {
    let named = named?;
    let number = match charter {
        WayCharter::Deployment(number) => *number,
        WayCharter::Composed { way, recipe } => policy.named(&policy.set?.composed_named(way, recipe)?.settings)?,
        WayCharter::Project(name) => policy.named(&project_charter(policy.set?, name)?.settings)?,
    };
    super::models::offered_choice(policy.catalogue, policy.numbered(number)?, context.authority.models, named).0
}

#[expect(clippy::manual_find, reason = "step code scans the retained set without a closure")]
fn project_charter<'a>(set: &'a ProjectCharters, name: &[u8]) -> Option<&'a ProjectCharter> {
    for charter in &set.charters {
        if charter.name.as_ref() == name {
            return Some(charter);
        }
    }
    None
}

fn gate_charter(
    policy: &Policy<'_>,
    exit: Option<&[u8]>,
    reviewer: Option<&Charter>,
    set: Option<&ProjectCharters>,
    selected: dir::GateCharter,
    separate: bool,
) -> Option<WayCharter> {
    if let Some(reviewer) = reviewer
        && copies_reviewer(&selected, &ReviewerWords::of(reviewer), charter_files(set), separate)
    {
        return Some(WayCharter::Deployment(reviewer.number));
    }
    charter(policy, exit, selected)
}

pub(crate) struct ReviewerWords<'a> {
    pub name: Option<&'a [u8]>,
    pub instructions: &'a [u8],
    pub parts: &'a [jig_domain_core_vocabulary::CharterPart],
}

impl ReviewerWords<'_> {
    pub(crate) fn of(charter: &Charter) -> ReviewerWords<'_> {
        ReviewerWords {
            name: charter.name.as_deref(),
            instructions: &charter.policy.instructions,
            parts: &charter.parts,
        }
    }
}

pub(crate) fn charter_files(set: Option<&ProjectCharters>) -> &[ProjectCharter] {
    match set {
        Some(set) => &set.charters,
        None => &[],
    }
}

/// Compare the words as a project file binds them (temper/docs/design/domain/ways/README.md, 5 and 7).
pub(crate) fn copies_reviewer(
    selected: &dir::GateCharter,
    reviewer: &ReviewerWords<'_>,
    charters: &[ProjectCharter],
    separate: bool,
) -> bool {
    if separate || selected.scope != dir::CharterScope::Project {
        return false;
    }
    for project in charters {
        if project.name != selected.name {
            continue;
        }
        if reviewer.name != Some(&project.settings)
            || trim_outer_lfs(reviewer.instructions) != project.instructions.as_ref()
            || reviewer.parts.len() != project.parts.len()
        {
            return false;
        }
        for (deployment, project) in reviewer.parts.iter().zip(&project.parts) {
            if deployment.on != project.on || trim_outer_lfs(&deployment.instructions) != project.instructions.as_ref()
            {
                return false;
            }
        }
        return true;
    }
    false
}

// Match the project charter reader's trimming, not whitespace normalization.
fn trim_outer_lfs(words: &[u8]) -> &[u8] {
    let mut start = 0_usize;
    for byte in words {
        if *byte != b'\n' {
            break;
        }
        start = start.checked_add(1).expect("leading LF offset");
    }
    let body = words.get(start..).expect("words without leading LFs");
    let mut end = body.len();
    for byte in body.iter().rev() {
        if *byte != b'\n' {
            break;
        }
        end = end.checked_sub(1).expect("trailing LF offset");
    }
    body.get(..end).expect("words without outer LFs")
}

fn landing(ci: bool, up_to_date: bool, approvals: Box<[dir::Approval]>) -> WayRequirements {
    let mut rules = List::with_capacity(u32::try_from(approvals.len()).expect("bounded change text"));
    for approval in approvals {
        let freshness = match approval.freshness {
            dir::Freshness::Exact => forge::JudgeFreshness::Exact,
            dir::Freshness::Clean => forge::JudgeFreshness::Clean,
        };
        rules
            .push(forge::settings::RuleApproval { role: approval.role, people: approval.people, freshness })
            .expect("one rule per approval");
    }
    WayRequirements { ci, up_to_date, approvals: rules.into_boxed() }
}

#[must_use]
fn charter(policy: &Policy<'_>, exit: Option<&[u8]>, choice: dir::GateCharter) -> Option<WayCharter> {
    match choice.scope {
        dir::CharterScope::Project => Some(WayCharter::Project(choice.name)),
        dir::CharterScope::Deployment => Some(WayCharter::Deployment(policy.named(&choice.name)?)),
        dir::CharterScope::Composed => {
            let exit = match exit {
                Some(way) => way,
                None => policy.way?,
            };
            Some(WayCharter::Composed { way: exit.into(), recipe: choice.name })
        }
    }
}

/// The recipe supplies its own explicit charter, not a project override of the floor review.
#[must_use]
pub fn delegate(
    row: &forge::ChangeRow,
    kind: forge_change::Delegate,
) -> Option<(tasks::Executor, tasks::CharterScope, Option<tasks::CharterRef>)> {
    let way = row.way_policy.as_ref()?;
    match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. } => Some(way.producer.as_ref()?.delegate(row.producing_charter)),
        forge_change::Delegate::Gate { number, .. } => {
            if let Some(gate) = way.gate(number) {
                Some(gate.charter.delegate(row.review_charter))
            } else {
                for gate in &row.change.gates {
                    if gate.number == number && gate.kind == forge_change::GateKind::Check {
                        return Some(way.producer.as_ref()?.delegate(row.producing_charter));
                    }
                }
                None
            }
        }
        forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish => None,
    }
}

/// The pinned landing start for a chat's offer, or for a retained Pair.
#[must_use]
pub fn offer_recipe(core: &Core, task: u64) -> Option<&tasks::Recipe> {
    let work = core.work(task)?;
    let holder = work.named(core.tasks.task(task)?.recipe.as_deref()?)?;
    work.named(change_text(&holder.parameters, RECIPE_OFFERS)?)
}

#[must_use]
pub fn change_text(parameters: &[tasks::Parameter], name: u32) -> Option<&[u8]> {
    for parameter in parameters {
        if let tasks::Parameter::Bytes { name: number, value } = parameter
            && *number == name
        {
            return Some(value);
        }
    }
    None
}

/// Replace the held branch and recipe text with this change's chosen values.
#[expect(clippy::borrowed_box, reason = "clone_from reuses storage when replacing a retained parameter")]
pub fn rebase_parameters(
    values: Box<[tasks::Parameter]>,
    parameters: &mut List<tasks::Parameter>,
    base: &Box<[u8]>,
    text: Option<&Box<[u8]>>,
) -> Result<(), tasks::Refusal> {
    for mut parameter in values {
        if let tasks::Parameter::Bytes { name, value } = &mut parameter {
            if *name == 2 {
                value.clone_from(base);
            } else if *name == forge::WAY_CHANGE
                && let Some(text) = text
            {
                value.clone_from(text);
            }
        }
        parameters.push(parameter).or(Err(tasks::Refusal::Spec))?;
    }
    Ok(())
}
