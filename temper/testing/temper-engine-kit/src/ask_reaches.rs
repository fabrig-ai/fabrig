//! Where an asking chat's proposal reaches: the run the chat was given, the proposals Needs you holds for a
//! project, and a proposal of a project's own settings that the owners of the deployment decide.
use crate::D;
use jig_domain_core::documents::InboxObject;
use jig_domain_core::reads::{Answer, Filter, Group, PageRow, Read};
use jig_domain_core::settings as s;
use temper_engine_domain::Tool;
use temper_engine_domain_forge::settings;
use temper_engine_domain_world::kinds;

/// The settings item that gives project `project` one area, `tests`, owned by its role 0.
#[must_use]
pub fn project_areas_item(project: u32) -> s::Item {
    let area = settings::Area {
        name: b"tests".as_slice().into(),
        words: b"Tests and fixtures".as_slice().into(),
        owner: settings::AreaOwner::Role(0),
    };
    let areas = settings::Value::ProjectAreas(settings::ProjectAreas { areas: Box::new([area]) });
    kinds::item(14, project, 1, &areas)
}

impl D {
    /// The call that proposes `items` of the project kinds, against the revision `against`: the kinds are
    /// declared as the client declares them.
    #[must_use]
    pub fn propose_kinded(against: u32, items: Vec<s::Item>, reason: &str) -> Tool {
        let items: Box<[s::Item]> = items.into();
        let kinds = kinds::decoded(&items);
        Tool::ProposeSettings { against, items, reason: reason.as_bytes().into(), kinds, more: false }
    }

    /// The charter and the repositories the chat's first run was given, none where it has had no run.
    #[must_use]
    pub fn first_run(&self, chat: u64) -> Option<(u32, usize)> {
        let run = self.world.assigned.iter().find(|run| run.task == chat)?;
        Some((run.charter, run.workspace.repositories.len()))
    }

    /// The numbers of the proposals Needs you holds for the project, as its page reads them.
    pub fn waiting_proposals(&mut self, project: u32) -> Vec<u64> {
        let page = self.world.party_read(Read::Inbox {
            group: Group::Needs,
            filter: Filter { project: Some(project), goal: None },
            from: None,
        });
        let Answer::Page(page) = page else { panic!("Needs you is no page: {page:?}") };
        page.rows
            .iter()
            .filter_map(|row| match row {
                PageRow::Inbox(entry) => match entry.object {
                    InboxObject::Proposal { number, .. } => Some(number),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// The projects a proposal of the deployment's settings names, as the proposals inbox lists them.
    pub fn proposal_projects(&mut self, proposal: u64) -> Vec<u32> {
        let page = self.world.party_read(Read::Inbox {
            group: Group::Needs,
            filter: Filter { project: None, goal: None },
            from: None,
        });
        let Answer::Page(page) = page else { panic!("Needs you is no page: {page:?}") };
        let named = page.rows.iter().find_map(|row| match row {
            PageRow::Inbox(entry) if matches!(entry.object, InboxObject::Proposal { number, .. } if number == proposal) => {
                Some(entry.projects.as_slice().to_vec())
            }
            _ => None,
        });
        named.unwrap_or_else(|| panic!("Needs you holds no proposal {proposal}"))
    }
}
