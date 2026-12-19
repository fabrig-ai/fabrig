//! The project's page as a person reads it: the repositories it lists, the home among them.
use crate::D;
use jig_domain_core::{documents, reads};

/// A repository the project's page lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listed {
    /// Whether the page names it the project's home.
    pub home: bool,
    /// Whether the project owns it, rather than forking or reading it as context.
    pub owned: bool,
    /// The forge it is on and its number there.
    pub forge: u16,
    pub repository: u32,
}

impl D {
    /// The repositories the project's page lists, as the owner reads it.
    pub fn project_page_repositories(&mut self, project: u32) -> Vec<Listed> {
        let reads::Answer::Document(document) = self.world.party_read(reads::Read::Project { project }) else {
            panic!("the project {project} has no page")
        };
        let documents::Document::Project(page) = document.as_ref() else { panic!("the project {project}'s page") };
        page.resources
            .iter()
            .map(|resource| {
                let documents::PartKey::Path(path) = &resource.part.key else { panic!("a repository's path") };
                let [forge, repository] = path.as_slice() else { panic!("a repository is named by forge and number") };
                Listed {
                    home: resource.home,
                    owned: resource.role == documents::ResourceRole::Owned,
                    forge: u16::from_be_bytes(forge.as_ref().try_into().expect("a forge number")),
                    repository: u32::from_be_bytes(repository.as_ref().try_into().expect("a repository number")),
                }
            })
            .collect()
    }
}
