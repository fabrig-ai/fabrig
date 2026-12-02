//! Gather a project's branch path in the answering decision
//! (temper/docs/design/domain/forge/change/branch-path.md; temper/docs/design/protocol/configuration/settings.md, 8).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use alloc::boxed::Box;
use jig_domain_core::reads::ProjectFacts;
use jig_domain_core_vocabulary::{ProjectCharter, people::TemplateExecutor};
use skein_lib::{Decimal, List, Map, bytes};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_ways::{self as ways, work::offers};
use temper_protocol_temper_dir::{FloorReviewer, Way, WaysToml};

mod agents;
mod charter;
mod gallery;
mod rule;
#[cfg(test)]
mod tests;
pub use agents::{agent, chat_charter, select};
pub use charter::charter_card;
pub use rule::rule_card;

/// Gather the branch path's inputs from the committed settings and any proposed edits.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "the projection reads both children and takes a branch and proposed edits"
)]
#[expect(clippy::manual_map, reason = "keep the repository projection explicit, without a closure in step code")]
pub fn inputs(
    facts: &ProjectFacts,
    forge: &forge::Domain,
    connector: u16,
    project: u32,
    kind: jig_domain_core_vocabulary::people::Kind,
    items: &[ways::Item],
    repository: Option<&forge::Repository>,
    branch: Option<&[u8]>,
) -> ways::Inputs {
    let repositories = forge.readable_repositories(project);
    let repository = match repository.or(forge.home(project)) {
        Some(home) => Some(home),
        None => repositories.first(),
    };
    let landing = match repository {
        Some(repository) => repository.landing.clone(),
        None => b"main".as_slice().into(),
    };
    let branch = match branch {
        Some(branch) => branch.into(),
        None => landing.clone(),
    };
    let other = branch != landing;
    let repository = match repository {
        Some(repository) => Some(repository_inputs(forge, project, repository, other)),
        None => None,
    };
    let held = forge.landing_rules(project);
    let rules = ways::laid(&held, forge.every_project_rules(), project, items);
    let charters = forge.charters();
    let start = if other { ways::Start::Chat } else { start(&facts.templates, forge, connector, project, items) };
    let mut by_number = Map::uncapped();
    for role in &facts.policy.roles {
        by_number
            .insert(
                role.number,
                ways::Role {
                    number: role.number,
                    name: role_name(role.number),
                    holders: holders(facts, role.number),
                    yours: facts.role.number() == role.number
                        && kind == jig_domain_core_vocabulary::people::Kind::Person,
                },
            )
            .expect("one policy role per number");
    }
    let mut ordered = List::uncapped();
    for (_, role) in &by_number {
        ordered.push(role.clone()).expect("bounded policy roles");
    }
    let mut agents = List::<ways::Agent>::uncapped();
    let goal = match start {
        ways::Start::Chat | ways::Start::Way(_) => None,
        ways::Start::Goal { charter, .. } => Some(charter),
    };
    for number in [Some(charters.change), Some(charters.review), goal].into_iter().flatten() {
        let mut held = false;
        for agent in &agents {
            held |= agent.charter == number;
        }
        if held {
            continue;
        }
        if let Some(agent) = agent(facts, number, false) {
            agents.push(agent).expect("three named charters at most");
        }
    }
    ways::Inputs {
        branch,
        repository,
        rules,
        sets: path_sets(forge, project, items),
        start,
        producer: charters.change,
        reviewer: charters.review,
        by: forge.landing_way(project),
        roles: ordered.into_boxed(),
        agents: agents.into_boxed(),
        card_charters: card_charters(forge, facts, project),
    }
}

fn card_charters(forge: &forge::Domain, facts: &ProjectFacts, project: u32) -> ways::CardCharters {
    let mut deployment = List::uncapped();
    for charter in &facts.charters {
        if let Some(name) = &charter.name {
            deployment
                .push(ways::CharterLine {
                    name: name.clone(),
                    line: ways::instruction_line(&charter.instructions.bytes),
                })
                .expect("settings bound the deployment's named charters");
        }
    }
    let mut files = List::uncapped();
    if let Some(revision) = forge.temper_revision(project) {
        for file in &revision.files {
            files.push((file.path.as_ref(), file.bytes.as_ref())).expect("the retained tree is bounded");
        }
    }
    ways::CardCharters {
        deployment: deployment.into_boxed(),
        project: read_card_lines(files.as_slice()),
        gallery: Box::default(),
    }
}

/// Card words from a tree's charter files. Fill the project or gallery source with these;
/// the gallery source identifies the entry's own charters, not the project's.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the shared project charter parser takes UTF-8 text")]
pub fn read_card_lines(files: &[(&[u8], &[u8])]) -> Box<[ways::CharterLine]> {
    let mut lines = List::uncapped();
    for &(path, body) in files {
        let Some(name) = path.strip_prefix(b".temper/charters/") else { continue };
        let Some(name) = name.strip_suffix(b".md") else { continue };
        if let Ok(text) = core::str::from_utf8(body)
            && let Ok(charter) = temper_protocol_temper_dir::read_charter_file(text)
        {
            let line = match charter.line {
                Some(line) => line.into_boxed_bytes(),
                None => ways::instruction_line(charter.instructions.as_bytes()),
            };
            lines.push(ways::CharterLine { name: name.into(), line }).expect("the tree bounds its charters");
        }
    }
    lines.into_boxed()
}

fn holders(facts: &ProjectFacts, role: u32) -> u32 {
    let mut count = 0_u32;
    for member in &facts.members {
        if member.role.number() == role && member.kind == jig_domain_core_vocabulary::people::Kind::Person {
            count = count.saturating_add(1);
        }
    }
    count
}

fn path_sets(forge: &forge::Domain, project: u32, items: &[ways::Item]) -> Box<[temper_protocol_reaches::PathSet]> {
    let mut classes = forge.project_classes(project);
    for item in items {
        if item.kind != 8 || item.scope != project || item.number != 1 {
            continue;
        }
        match &item.edit {
            ways::Edit::Remove => {
                classes = temper_protocol_reaches::Classes::stock(temper_protocol_reaches::Way::AgentsReview);
            }
            ways::Edit::Set(value) => match value {
                settings::Value::Classes(value) => classes = value.clone(),
                settings::Value::Rule(_)
                | settings::Value::Charter(_)
                | settings::Value::Goal(_)
                | settings::Value::Questions(_)
                | settings::Value::Ways(_)
                | settings::Value::CharterWords(_)
                | settings::Value::ProjectWords(_)
                | settings::Value::Dependency(_)
                | settings::Value::Follow(_)
                | settings::Value::ProjectAreas(_)
                | settings::Value::AgentFigures(_)
                | settings::Value::Landing(_)
                | settings::Value::Gates(_)
                | settings::Value::Limits(_)
                | settings::Value::Welcome(_)
                | settings::Value::ProjectTriager(_) => {}
            },
        }
    }
    classes.sets
}

fn repository_inputs(
    forge: &forge::Domain,
    project: u32,
    repository: &forge::Repository,
    other: bool,
) -> ways::Repository {
    let mut workflows = List::uncapped();
    let checks = forge.repository_gates(project, repository.provider);
    for workflow in &repository.workflows {
        let mut dispatched = false;
        if let Some(checks) = checks {
            for gate in &checks.gates {
                dispatched |= workflow == &gate.workflow;
            }
            for tier in &checks.tiers {
                dispatched |= workflow == &tier.workflow;
            }
        }
        if !dispatched {
            workflows.push(workflow.clone()).expect("repository workflows");
        }
    }
    let mut gates = List::uncapped();
    let mut tiers = List::uncapped();
    if let Some(checks) = checks {
        for gate in &checks.gates {
            gates.push(gate.name.clone()).expect("configured test gates");
        }
        for tier in &checks.tiers {
            if other && tier.follows == forge::Follows::Landing {
                continue;
            }
            tiers
                .push(ways::Tier {
                    name: tier.name.clone(),
                    follows: tier.follows.clone(),
                    description: tier.description.clone(),
                })
                .expect("configured tiers");
        }
    }
    ways::Repository {
        host: repository.host.clone(),
        owner: repository.owner.clone(),
        name: repository.name.clone(),
        ci: repository.ci,
        checks: repository.checks.clone(),
        contexts: match &repository.protection {
            forge::Protection::Rule(rule) => rule.contexts.clone(),
            forge::Protection::Unknown | forge::Protection::Absent => Box::default(),
        },
        workflows: workflows.into_boxed(),
        gates: gates.into_boxed(),
        tiers: tiers.into_boxed(),
    }
}

fn project_ways(forge: &forge::Domain, project: u32) -> Option<&settings::ProjectWays> {
    match forge.setting(7, project, 1) {
        Some(settings::SizedValue { value: settings::Value::Ways(value), .. }) => Some(value),
        Some(settings::SizedValue {
            value:
                settings::Value::Rule(_)
                | settings::Value::Charter(_)
                | settings::Value::Goal(_)
                | settings::Value::Questions(_)
                | settings::Value::CharterWords(_)
                | settings::Value::Classes(_)
                | settings::Value::ProjectAreas(_)
                | settings::Value::AgentFigures(_)
                | settings::Value::Landing(_)
                | settings::Value::Gates(_)
                | settings::Value::Limits(_)
                | settings::Value::Welcome(_)
                | settings::Value::ProjectTriager(_)
                | settings::Value::Dependency(_)
                | settings::Value::Follow(_)
                | settings::Value::ProjectWords(_),
            ..
        })
        | None => None,
    }
}

/// Read the start the project displays for its landing branch.
#[must_use]
pub fn start(
    templates: &[jig_domain_core::Template],
    forge: &forge::Domain,
    connector: u16,
    project: u32,
    items: &[ways::Item],
) -> ways::Start {
    let value = ways::laid_ways(project_ways(forge, project), project, items);
    if !value.goals {
        return ways::Start::Chat;
    }
    let mut chosen: Option<&jig_domain_core::Template> = None;
    for template in templates {
        if template.tracked.is_some()
            && template.flags.ended_by != jig_domain_core_vocabulary::tasks::EndedBy::Requester
            && ((value.way != 0 && template.number == value.way)
                || (value.way == 0
                    && match chosen {
                        Some(previous) => template.number < previous.number,
                        None => true,
                    }))
        {
            chosen = Some(template);
        }
    }
    if let Some(template) = chosen {
        for resource in &template.resources {
            if resource.connector == connector && resource.symbol == crate::GOAL_BRANCH_SYMBOL {
                return match template.executor {
                    TemplateExecutor::Charter(charter) => {
                        let goal = ways::laid_goal(forge.template_goal(template.number), template.number, items);
                        ways::Start::Goal { charter, design: goal.design, close_out: goal.close_out }
                    }
                    TemplateExecutor::Chosen => ways::Start::Chat,
                };
            }
        }
    }
    ways::Start::Chat
}

fn role_name(number: u32) -> Box<[u8]> {
    match number {
        0 => b"owner".as_slice().into(),
        1 => b"maintainer".as_slice().into(),
        2 => b"member".as_slice().into(),
        3 => b"observer".as_slice().into(),
        4.. => {
            let mut name = List::uncapped();
            for &byte in b"role ".iter().chain(Decimal::of(u64::from(number)).as_bytes()) {
                name.push(byte).expect("role number");
            }
            name.into_boxed()
        }
    }
}

/// Draw one offered way over the reader's branch and landing rules.
#[must_use]
#[expect(clippy::manual_map, reason = "step code projects optional paths and exits without closures")]
pub fn way_row(
    way: &Way,
    defaults: &WaysToml,
    reviewer: Option<&FloorReviewer>,
    charters: &[ProjectCharter],
    inputs: &ways::Inputs,
) -> ways::WayRow {
    let path = if let Some(start) = ways::candidate_start(way, defaults, reviewer, charters) {
        let with_start = ways::Inputs { start: ways::Start::Way(Box::new(start)), ..inputs.clone() };
        Some(ways::derive(&with_start))
    } else {
        None
    };
    let exit =
        if let Some(kind) = temper_protocol_ways::exit_kind(way) { Some(offers::exit_kind_view(kind)) } else { None };
    ways::WayRow {
        name: way.name.clone(),
        headline: way.headline.clone(),
        line: way.line.clone(),
        exit,
        takes: offers::exit_takes_view(&way.takes),
        path,
        faults: Box::default(),
    }
}

fn offered(forge: &forge::Domain, project: u32, inputs: &ways::Inputs) -> Box<[ways::WayRow]> {
    let Ok(catalog) = offers::catalog(forge.home(project), forge.temper_revision(project)) else {
        return Box::default();
    };
    let Ok(offered) = offers::read_offered(&catalog) else { return Box::default() };
    let stock;
    let (defaults, charters) = match &catalog {
        offers::Catalog::Stock => {
            stock = temper_protocol_ways::stock_ways_toml();
            (&stock, Box::default())
        }
        offers::Catalog::Own { ways, row, .. } => {
            let mut files = List::with_capacity(u32::try_from(row.files.len()).expect("bounded revision files"));
            for file in &row.files {
                files.push((file.path.as_ref(), file.bytes.as_ref())).expect("one entry per file");
            }
            (ways.as_ref(), forge::project_charters(files.as_slice()))
        }
    };
    let reviewer = forge.deployment_charters().reviewer.as_ref();
    let mut rows = List::with_capacity(u32::try_from(offered.len()).expect("bounded catalogue"));
    for way in &offered {
        rows.push(way_row(way, defaults, reviewer, &charters, inputs)).expect("one row per offered way");
    }
    rows.into_boxed()
}

/// Draw the project's path, its offered ways, the gallery and the paths of the stock presets.
#[must_use]
pub fn document(
    facts: &ProjectFacts,
    forge: &forge::Domain,
    connector: u16,
    project: u32,
    kind: jig_domain_core_vocabulary::people::Kind,
    stock: &[ways::StockWay],
) -> ways::WaysDocument {
    let mut entries = List::uncapped();
    let mut paths = List::uncapped();
    for way in stock {
        let items = ways::items(way, project, project_ways(forge, project));
        let path = ways::derive(&inputs(facts, forge, connector, project, kind, &items, None, None));
        paths.push(path.clone()).expect("stock ways");
        let mut roles = List::uncapped();
        for role in &way.roles {
            roles
                .push(ways::WayRoleEntry {
                    role: role.clone(),
                    running: forge.standing_task(project, role.charter).is_some(),
                })
                .expect("stock way roles");
        }
        entries
            .push(ways::WayEntry {
                name: way.name.clone(),
                headline: way.headline.clone(),
                line: way.line.clone(),
                path,
                items,
                roles: roles.into_boxed(),
                delegation: way.delegation && lacks_delegation(&facts.policy),
            })
            .expect("stock ways");
    }
    let own_inputs = inputs(facts, forge, connector, project, kind, &[], None, None);
    let own = ways::derive(&own_inputs);
    ways::WaysDocument {
        project,
        ways: entries.into_boxed(),
        current: ways::current(&paths.into_boxed(), &own),
        own,
        words: forge.project_words(project).cloned(),
        rules: ways::rules_by_path(&own_inputs),
        may_change: facts.role == jig_domain_core_vocabulary::people::Role::Owner,
        files: repository_files(forge, project),
        offered: offered(forge, project, &own_inputs),
        gallery: gallery::document(forge, project, &own_inputs),
        writing: None,
        own_ways: own_ways(forge, project),
    }
}

fn own_ways(forge: &forge::Domain, project: u32) -> bool {
    let Some(home) = forge.home(project) else { return false };
    let Some(row) = forge.temper_revision(project) else { return false };
    row.home == home.provider
        && row.number != 0
        && row.commit.is_some()
        && offers::file(row, offers::WAYS_TOML).is_some()
}

/// The pair set by the home's last good revision, if that file holds it.
pub(crate) fn file_combine(
    forge: &forge::Domain,
    project: u32,
) -> Option<(&forge::Repository, forge::ChecksRevision, temper_protocol_ways::ProjectCombine)> {
    use ways::work::offers::{Catalog, catalog};

    let home = forge.home(project)?;
    let Catalog::Own { ways, row, .. } = catalog(Some(home), forge.temper_revision(project)).ok()? else {
        return None;
    };
    Some((home, forge::ChecksRevision { number: row.number, commit: row.commit? }, ways.defaults.combine?))
}

pub(crate) fn landing_combine(method: temper_protocol_ways::Combine) -> forge::LandingCombine {
    match method {
        temper_protocol_ways::Combine::Merge => forge::LandingCombine::Merge,
        temper_protocol_ways::Combine::Squash => forge::LandingCombine::Squash,
    }
}

/// Report the same methods that a new prepare request would take from the file.
#[must_use]
pub fn held_combine(forge: &forge::Domain, project: u32) -> Option<Box<ways::HeldCombine>> {
    let (home, revision, combine) = file_combine(forge, project)?;
    Some(Box::new(ways::HeldCombine {
        home: repository_file_name(home),
        revision,
        main: landing_combine(combine.main),
        other: landing_combine(combine.other),
    }))
}

/// The inventory name as the client file-source records carry it.
#[must_use]
pub fn repository_file_name(repository: &forge::Repository) -> Box<[u8]> {
    text(&forge::routing::repository_name(repository), 256)
}

/// File sources shared by the ways panel and current landing and gates reads
/// (temper/docs/design/domain/landing-settings.md, 1.4).
#[must_use]
pub fn repository_files(forge: &forge::Domain, project: u32) -> Box<[ways::RepositoryFile]> {
    let mut files = List::with_capacity(16);
    for repository in forge.writable_repositories(project) {
        if files.len() == files.capacity() {
            break;
        }
        let key = repository.provider;
        let taken = forge.checks_revision(key);
        let revision = forge.repository_revision(key);
        let (stored, refused) = match revision {
            Some(row) => {
                let stored = match row.commit {
                    Some(commit) if row.number != 0 => {
                        let revision = forge::ChecksRevision { number: row.number, commit };
                        if row.ci().is_some() {
                            ways::FileState::Held(revision)
                        } else {
                            ways::FileState::Absent(revision)
                        }
                    }
                    Some(_) | None => ways::FileState::Unread,
                };
                (stored, row.refused.clone())
            }
            None => (ways::FileState::Unread, None),
        };
        if let ways::FileState::Unread | ways::FileState::Absent(_) = stored
            && taken.is_none()
            && refused.is_none()
        {
            continue;
        }
        files
            .push(ways::RepositoryFile {
                forge: key.forge,
                repository: key.repository,
                name: repository_file_name(repository),
                stored,
                taken,
                refused,
            })
            .expect("bounded file rows");
    }
    files.into_boxed()
}
/// Whether the deployment ceiling or owner role is missing delegation needed by a stock way.
#[must_use]
pub fn lacks_delegation(policy: &jig_domain_core_vocabulary::authority::Policy) -> bool {
    use jig_domain_core_vocabulary::authority::Executor;
    let mut owner = None;
    for role in &policy.roles {
        if role.number == 0 {
            owner = Some(&role.authority.delegation);
            break;
        }
    }
    let Some(owner) = owner else { return true };
    for delegation in [&policy.ceiling.delegation, owner] {
        for executor in
            [Executor::Charter(5), Executor::Procedure(6), Executor::Role(0), Executor::Job(3), Executor::Job(4)]
        {
            if !delegation.kinds.contains(&executor) {
                return true;
            }
        }
    }
    false
}

fn text(bytes: &[u8], limit: usize) -> Box<[u8]> {
    let mut end = bytes.len().min(limit);
    for _ in 0_u8..4 {
        if end == bytes.len() || bytes.get(end).expect("clipped byte") & 0xc0 != 0x80 {
            break;
        }
        end = end.saturating_sub(1);
    }
    bytes.get(..end).expect("bounded text").into()
}

fn fact(label: &[u8], value: &[u8]) -> ways::Fact {
    ways::Fact { label: label.into(), value: ways::cut_on_word(value, ways::VALUE) }
}
/// Give a bounded, single-line reason why a view was not drawn.
#[must_use]
pub fn not_drawn(parts: &[&[u8]]) -> ways::View {
    let mut words = bytes::concat(parts);
    for byte in &mut words {
        if *byte == b'\n' || *byte == b'\r' {
            *byte = b' ';
        }
    }
    ways::View::NotDrawn(text(&words, 512))
}
