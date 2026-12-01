//! Project visibility (jig/docs/design/domain/people/public-reading.md, 2).
use crate::Core;
use skein_lib::Map;

/// Which projects are public (jig/docs/design/domain/people/public-reading.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Visibility {
    public: Map<u32, ()>,
}

impl Visibility {
    pub(crate) fn new(projects: u32) -> Self {
        Self { public: Map::with_capacity(projects) }
    }

    pub(crate) fn contains(&self, project: u32) -> bool {
        self.public.contains_key(&project)
    }

    pub(crate) fn publish(&mut self, project: u32) -> bool {
        self.public.insert(project, ()).is_ok()
    }

    pub(crate) fn withdraw(&mut self, project: u32) {
        let _previous = self.public.remove(&project);
    }
}

impl Core {
    /// Public, open and not being deleted: the one test every public read and `me` makes.
    pub(crate) fn public_project(&self, project: u32) -> bool {
        self.open_project(project) && self.projects.visibility().contains(project)
    }
}
