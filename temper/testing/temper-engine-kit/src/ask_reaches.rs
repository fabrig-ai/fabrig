//! Where an asking chat's proposal reaches: the run the chat was given, the proposals Needs you holds, and a
//! proposal of a project's own settings that the owners of the deployment decide.
use crate::D;
use jig_domain_core::documents::InboxObject;
use jig_domain_core::reads::{Answer, Filter, Group, PageRow, Read};

impl D {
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
