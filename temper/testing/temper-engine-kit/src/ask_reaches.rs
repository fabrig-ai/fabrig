//! Where an asking chat's proposal reaches: the run the chat was given, the proposals Needs you holds, and a
//! proposal of a project's own settings that the owners of the deployment decide.
use crate::D;
use jig_domain_core::documents::InboxObject;
use jig_domain_core::reads::{Answer, Filter, Group, PageRow, Read};
use jig_domain_core::settings as s;
use temper_engine_domain::Tool;
use temper_engine_domain_forge::settings;
use temper_engine_domain_world::kinds;

impl D {
    /// The call that proposes, against the revision `against`, that project `project` has one area, `tests`, owned
    /// by its role 0: the item is of the project kinds, and the kinds are declared as the client declares them.
    #[must_use]
    pub fn propose_areas(against: u32, project: u32, reason: &str) -> Tool {
        let area = settings::Area {
            name: b"tests".as_slice().into(),
            words: b"Tests and fixtures".as_slice().into(),
            owner: settings::AreaOwner::Role(0),
        };
        let areas = settings::Value::ProjectAreas(settings::ProjectAreas { areas: Box::new([area]) });
        let items: Box<[s::Item]> = Box::new([kinds::item(14, project, 1, &areas)]);
        let kinds = kinds::decoded(&items);
        Tool::ProposeSettings { against, items, reason: reason.as_bytes().into(), kinds, more: false }
    }

    /// The charter and the repositories the chat's first run was given, none where it has had no run.
    #[must_use]
    pub fn first_run(&self, chat: u64) -> Option<(u32, usize)> {
        let run = self.world.assigned.iter().find(|run| run.task == chat)?;
        Some((run.charter, run.workspace.repositories.len()))
    }

    /// The proposals Needs you holds, as (number, projects it names) in the order the page lists them: those of the
    /// project, or all of the deployment's where `project` is none.
    pub fn waiting_proposals(&mut self, project: Option<u32>) -> Vec<(u64, Vec<u32>)> {
        let page = self.world.party_read(Read::Inbox {
            group: Group::Needs,
            filter: Filter { project, goal: None },
            from: None,
        });
        let Answer::Page(page) = page else { panic!("Needs you is no page: {page:?}") };
        page.rows
            .iter()
            .filter_map(|row| match row {
                PageRow::Inbox(entry) => match entry.object {
                    InboxObject::Proposal { number, .. } => Some((number, entry.projects.as_slice().to_vec())),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}
