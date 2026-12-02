//! Facts taken at the settings decision (jig/docs/design/domain/engine/peers.md, 5.2).
use super::application::{self, Kept};
use super::{Edit, Item, Setting, Value, catalogue, charters, check};
use crate::engine::Request;
use crate::{Core, Limits, Output};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_contract::settings::{Application, CharterFacts, Facts, Follows, Member, Project, Roster, Values};
use skein_lib::{List, Map, Queue, Set};

/// The jig-owned settings an edit is judged against, and what its jig items would leave.
/// A project charter set is independent of settings revisions and is the same in both views.
pub(crate) fn settings(core: &Core, items: &[Item], limits: &Limits) -> Facts {
    let completed = super::returns::completed(core.settings.current(), items);
    let items = completed.as_deref().unwrap_or(items);
    let mut projects = List::with_capacity(core.projects.numbers().len());
    for &number in core.projects.numbers() {
        let staged_template_overrides = match check::edit(items, Setting::ProjectPolicy { project: number }) {
            Some(Edit::Set(Value::Policy(policy))) => Some(policy.templates.clone()),
            Some(
                Edit::Set(
                    Value::Overlay(_)
                    | Value::Charter(_)
                    | Value::Template(_)
                    | Value::Provider(_)
                    | Value::Worker(_)
                    | Value::Model(_)
                    | Value::Rules(_)
                    | Value::Limits(_)
                    | Value::Application(_),
                )
                | Edit::Removed
                | Edit::Reset,
            ) => unreachable!("checked project policy"),
            None => None,
        };
        #[expect(clippy::manual_map, reason = "step code copies the optional project charter set without a closure")]
        let charter_set = match core.project_charter_set(number, core.project_charters(number)) {
            Some(set) => Some(Box::new(set.clone())),
            None => None,
        };
        #[expect(clippy::manual_map, reason = "step code copies the optional project name without a closure")]
        let name = match core.project_name(number) {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        projects
            .push(Project {
                number,
                name,
                open: core.open_project(number),
                template_overrides: core.projects.overrides(number).unwrap_or_default().into(),
                staged_template_overrides,
                charter_set,
                older_charter_sets: core.older_project_charter_sets(number),
            })
            .expect("one entry per project");
    }
    Facts {
        against: core.settings.current.newest(),
        projects: projects.into_boxed(),
        rosters: Box::default(),
        tasks: Box::default(),
        current: values(core, &[], limits),
        staged: if staged_values(items) { Some(Box::new(values(core, items, limits))) } else { None },
        applications: Box::default(),
    }
}

fn staged_values(items: &[Item]) -> bool {
    for item in items {
        match item.setting {
            Setting::Template(_) | Setting::Charter(_) | Setting::Model(_) | Setting::Rules | Setting::Limits => {
                return true;
            }
            Setting::Policy(_)
            | Setting::ProjectPolicy { .. }
            | Setting::Application { .. }
            | Setting::Worker(_)
            | Setting::Provider(_) => {}
        }
    }
    false
}

fn values(core: &Core, items: &[Item], limits: &Limits) -> Values {
    let current = &core.settings.current;
    let catalogue = catalogue::overlay(current, false, items);
    let Some(Value::Rules(rules)) = check::overlay_value(current, false, items, Setting::Rules) else {
        unreachable!("checked settings always offer rules");
    };
    let overrides = match check::overlay_value(current, false, items, Setting::Limits) {
        Some(value) => Box::from(value.as_limits().expect("checked limit overrides")),
        None => Box::default(),
    };
    Values {
        templates: check::templates(current, items),
        charters: charter_facts(core, items, &catalogue, limits, false),
        catalogue,
        rules: rules.as_ref().clone(),
        limits: overrides,
    }
}

/// The revision's charter facts as a preview: only offer charters resolved with these limits.
pub(crate) fn preview_charters(
    core: &Core,
    limits: &Limits,
) -> (Box<[CharterFacts]>, Box<[contract::settings::CatalogueModel]>) {
    if !core.config.application_judges_entrances() {
        return (Box::new([]), Box::new([]));
    }
    let catalogue = catalogue::entries(&core.settings.current);
    (charter_facts(core, &[], &catalogue, limits, true), catalogue)
}

fn charter_facts(
    core: &Core,
    items: &[Item],
    catalogue: &[contract::settings::CatalogueModel],
    limits: &Limits,
    strict: bool,
) -> Box<[CharterFacts]> {
    let current = &core.settings.current;
    let mut charters = List::with_capacity(limits.tasks.charters);
    for setting in check::offered(current, false, items).into_boxed() {
        let Setting::Charter(number) = setting else { continue };
        let made = current.made_charter(number, false, items).expect("an offered charter can be assembled");
        let overlay = match check::overlay_value(current, false, items, setting) {
            Some(Value::Overlay(overlay)) => Some(overlay.clone()),
            Some(Value::Charter(_)) => None,
            Some(
                Value::Application(_)
                | Value::Limits(_)
                | Value::Model(_)
                | Value::Rules(_)
                | Value::Policy(_)
                | Value::Provider(_)
                | Value::Template(_)
                | Value::Worker(_),
            )
            | None => {
                unreachable!("checked offered charter value")
            }
        };
        let offered = if strict {
            charters::resolved(&made, catalogue, limits)
        } else if items.is_empty() {
            core.charter(number).cloned()
        } else {
            match charters::resolved(&made, catalogue, limits) {
                None if overlay.is_none() && !current.inherits_capabilities(number) => Some(made.clone()),
                resolved => resolved,
            }
        };
        #[expect(clippy::manual_map, reason = "step code boxes the optional offered charter without a closure")]
        let offered = match offered {
            Some(charter) => Some(Box::new(charter)),
            None => None,
        };
        charters.push(CharterFacts { made, offered, overlay }).expect("checked charter count");
    }
    charters.into_boxed()
}

pub(crate) fn scoped(core: &Core, connector: u16, scopes: &Set<u32>, kept: &[Kept], facts: &mut Facts) {
    scope_facts(core, scopes, facts);
    facts.applications = follows(core, connector, kept);
}

fn scope_facts(core: &Core, scopes: &Set<u32>, facts: &mut Facts) {
    let rosters = if scopes.contains(&0) {
        let mut rosters =
            List::with_capacity(core.projects.numbers().len().checked_add(1).expect("deployment and projects"));
        rosters.push(roster(core, 0)).expect("deployment roster");
        for &project in core.projects.numbers() {
            rosters.push(roster(core, project)).expect("one roster per project");
        }
        rosters
    } else {
        let mut rosters = List::with_capacity(scopes.len());
        for &scope in scopes {
            rosters.push(roster(core, scope)).expect("one roster per scope");
        }
        rosters
    };
    facts.rosters = rosters.into_boxed();
    facts.tasks = core.tasks.settings_tasks(scopes);
}

/// Tell every kind owner and every declared follower once, in connector number order.
pub(crate) fn revision(core: &Core, limits: &Limits, out: &mut Queue<Output>) {
    let capacity = u32::try_from(core.settings.kinds.len())
        .expect("declared kinds")
        .checked_add(u32::try_from(core.config.declarations().len()).expect("declared connectors"))
        .expect("kind owners and followers");
    let mut connectors = Set::with_capacity(capacity);
    for kind in &core.settings.kinds {
        connectors.insert(kind.connector).expect("one connector per kind");
    }
    for declaration in core.config.declarations() {
        if declaration.settings_revisions {
            connectors.insert(declaration.connector.0).expect("one connector per declaration");
        }
    }
    let Some(&last) = connectors.last() else { return };
    let mut scopes = Set::with_capacity(1);
    scopes.insert(0).expect("deployment scope");
    let mut facts = settings(core, &[], limits);
    scope_facts(core, &scopes, &mut facts);
    for &connector in &connectors {
        if connector == last {
            tell(core, connector, facts, out);
            break;
        }
        tell(core, connector, facts.clone(), out);
    }
}

fn tell(core: &Core, connector: u16, mut facts: Facts, out: &mut Queue<Output>) {
    facts.applications = follows(core, connector, &[]);
    out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Settings(contract::settings::Ask::Revision { facts: Box::new(facts) }),
    )));
}

pub(crate) fn roster(core: &Core, scope: u32) -> Roster {
    people_roster(&core.people, scope)
}

pub(crate) fn people_roster(people: &jig_domain_people::Domain, scope: u32) -> Roster {
    let holders = people.project_members(scope).unwrap_or_default();
    let mut members = List::with_capacity(u32::try_from(holders.len()).expect("bounded roster"));
    for holder in holders {
        let kind = people.kind(holder.person).expect("each kept role belongs to a party");
        let identity = &people.identity(holder.person).expect("each kept role has an identity").key;
        members
            .push(Member { number: holder.person, kind, role: holder.role, identity: identity.clone() })
            .expect("one entry per member");
    }
    Roster { scope, members: members.into_boxed() }
}

fn follows(core: &Core, connector: u16, kept: &[Kept]) -> Box<[Application]> {
    let room = core
        .settings
        .current
        .applications
        .len()
        .checked_add(u32::try_from(kept.len()).expect("bounded edits"))
        .expect("retained and kept entries");
    let mut entries = Map::<(u32, u32, u32), Follows>::with_capacity(room);
    for (&setting, state) in &core.settings.current.applications {
        let Setting::Application { kind, scope, number } = setting else { unreachable!("application state") };
        if application::kind_of(&core.settings.kinds, kind).expect("declared kind").connector == connector {
            entries.insert((kind, scope, number), state.follows.clone()).expect("retained entries");
        }
    }
    for accepted in kept {
        let item = &accepted.item;
        if application::kind_of(&core.settings.kinds, item.kind).expect("declared kind").connector == connector {
            entries.insert((item.kind, item.scope, item.number), accepted.state.follows.clone()).expect("kept entries");
        }
    }
    let mut rows = List::with_capacity(entries.len());
    for (&(kind, scope, number), follows) in &entries {
        rows.push(Application { kind, scope, number, follows: follows.clone() }).expect("one row per entry");
    }
    rows.into_boxed()
}
