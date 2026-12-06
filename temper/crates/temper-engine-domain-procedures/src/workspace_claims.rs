//! Destinations and chat files fenced by an attempt's workspace (temper/docs/design/domain/forge/writes.md, 2;
//! temper/docs/design/domain/copies/files.md, 3.4 and 4.1).
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::{List, Map};
use temper_engine_domain_boundary::{ForgeRepository, ForgeStart, ForgeWorkspace};
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::{branch_what, workspaces::documents};

pub mod files;
pub mod pushes;

#[derive(Clone, Copy, Debug)]
pub struct Attempt {
    pub task: u64,
    pub attempt: u64,
}

#[derive(Hash, Debug)]
pub struct Claims(Map<u64, Claim>);

#[derive(Hash, Debug)]
struct Claim {
    attempt: u64,
    destinations: Box<[Destination]>,
    documents: Option<forge::Name>,
    documents_directory: Option<Box<[u8]>>,
    copy: bool,
}

#[derive(Hash, Debug)]
struct Destination {
    tag: u64,
    repository: Repository,
    branch: Box<[u8]>,
    create_only: bool,
}

impl Claims {
    #[must_use]
    pub fn new(max: u32) -> Self {
        Self(Map::with_capacity(max))
    }

    /// Keep only the destinations given to this attempt, not a second workspace.
    /// Landing preparation names each prefix explicitly; a writable Base start
    /// also lets checkout create that base if it is absent.
    #[expect(clippy::manual_map, reason = "step code matches the optional assignment without closures")]
    pub fn keep(&mut self, task: u64, attempt: u64, workspace: &ForgeWorkspace, save: bool, bound: u32) {
        let mut destinations = List::uncapped();
        let mut copy = false;
        for item in &workspace.repositories {
            copy |= item.copy.is_some();
            if item.prefixes.is_empty() && item.push.is_none() {
                continue;
            }
            if item.prefixes.is_empty() {
                let push = item.push.as_ref().expect("writable item");
                add(&mut destinations, item, push, false);
                if let Some(copy) = &item.copy {
                    add(&mut destinations, item, &copy.offer, false);
                }
                if let ForgeStart::Base(base) = &item.start {
                    add(&mut destinations, item, base, true);
                }
            } else {
                for branch in &item.prefixes {
                    add(&mut destinations, item, branch, false);
                }
            }
            if save && let Some(branch) = &item.save {
                add(&mut destinations, item, branch, false);
            }
        }
        let documents = match &workspace.documents {
            Some(item) if item.writable => Some(
                documents::full_name(item.provider, item.destination.as_deref().unwrap_or(&item.reference), bound)
                    .expect("the assignment's full ref is bounded"),
            ),
            Some(_) | None => None,
        };
        if !destinations.is_empty() || documents.is_some() {
            let documents_directory = match &workspace.documents {
                Some(item) => Some(item.name.clone()),
                None => None,
            };
            self.0
                .insert(
                    task,
                    Claim { attempt, destinations: destinations.into_boxed(), documents, documents_directory, copy },
                )
                .expect("one workspace per live task");
        }
    }

    pub fn forget(&mut self, task: u64, attempt: u64) {
        if let Some(claim) = self.0.get(&task)
            && claim.attempt == attempt
        {
            drop(self.0.remove(&task));
        }
    }

    #[must_use]
    pub fn named(
        &self,
        connector: &forge::Domain,
        bound: u32,
        sender: Attempt,
        tag: u64,
        branch: &[u8],
        create: bool,
    ) -> Option<forge::Name> {
        let Attempt { task, attempt } = sender;
        if let Some(claim) = self.0.get(&task) {
            if claim.attempt == attempt {
                for destination in &claim.destinations {
                    if destination.tag == tag
                        && destination.branch.as_ref() == branch
                        && (!destination.create_only || create)
                    {
                        let Repository { forge, repository } = destination.repository;
                        return Some(forge::Name { forge, repository, what: branch_what(branch, bound)? });
                    }
                }
            }
            return None;
        }
        // A reattached attempt is not assigned again. Its durable connector hold
        // is evidence for this exact destination, not for any other branch in the repository.
        let (forge, repository) = forge::untag(tag)?;
        let name = forge::Name { forge, repository, what: branch_what(branch, bound)? };
        let hold = connector.hold(&name)?;
        if hold.writer == Some(forge::Writer::Run { task, attempt }) {
            return Some(name);
        }
        for writer in &hold.design_writers {
            if writer.task == task && writer.attempt == attempt && !writer.rereading {
                return Some(name);
            }
        }
        None
    }

    #[must_use]
    pub fn contains(&self, task: u64, attempt: u64) -> bool {
        if let Some(claim) = self.0.get(&task) { claim.attempt == attempt } else { false }
    }

    /// Only the holder's own copy, not a delegate's or a read-only copy.
    #[must_use]
    pub fn hand(&self, task: u64, attempt: u64, surviving: bool) -> bool {
        match self.0.get(&task) {
            Some(claim) => claim.attempt == attempt && claim.copy,
            // Reattached attempts have a live proof and the forge's durable copy turn.
            None => surviving,
        }
    }

    /// A reattached attempt keeps its files item in the copy's durable claim.
    #[must_use]
    pub fn files<'a>(&self, forge: &'a forge::Domain, task: u64, attempt: u64) -> Option<&'a [u64]> {
        if let Some(claim) = self.0.get(&task)
            && claim.attempt != attempt
        {
            return None;
        }
        forge.copy(task)?.file_assignment(attempt)
    }

    #[must_use]
    pub fn documents(
        &self,
        forge: &forge::Domain,
        bound: u32,
        task: u64,
        attempt: u64,
        restored_project: Option<u32>,
    ) -> Option<forge::Name> {
        match self.0.get(&task) {
            Some(claim) if claim.attempt == attempt => claim.documents.clone(),
            Some(_) => None,
            None => documents::reattached(forge, restored_project?, task, bound, attempt),
        }
    }

    /// "No claim" and "a live claim with no documents" differ: only the
    /// former can use workspace facts from a surviving attempt.
    #[must_use]
    pub fn documents_directory(&self, task: u64, attempt: u64) -> Option<Box<[u8]>> {
        let claim = self.0.get(&task)?;
        if claim.attempt != attempt {
            return None;
        }
        Some(match &claim.documents_directory {
            Some(directory) => directory.clone(),
            None => forge::routing::documents_directory(1),
        })
    }
}

fn add(destinations: &mut List<Destination>, item: &ForgeRepository, branch: &[u8], create_only: bool) {
    destinations
        .push(Destination { tag: item.tag, repository: item.provider, branch: branch.into(), create_only })
        .expect("destinations bounded by the assigned items");
}

#[must_use]
pub fn file_numbers(workspace: &ForgeWorkspace) -> Option<Box<[u64]>> {
    let files = workspace.files.as_ref()?;
    let mut numbers = List::with_capacity(u32::try_from(files.waiting.len()).expect("bounded files item"));
    for file in &files.waiting {
        numbers.push(file.number).expect("one number per waiting file");
    }
    Some(numbers.into_boxed())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_workspace(provider: Repository, tag: u64, branch: &[u8]) -> ForgeWorkspace {
        ForgeWorkspace {
            repositories: Box::new([ForgeRepository {
                copy: None,
                expected: None,
                prefixes: Box::new([]),
                delivers: false,
                save: None,
                tag,
                provider,
                name: b"repo".as_slice().into(),
                host: b"forge.example".as_slice().into(),
                owner: b"org".as_slice().into(),
                start: ForgeStart::Base(b"main".as_slice().into()),
                push: Some(branch.into()),
                landing: None,
                delivered: None,
                pin: None,
                identity: 1,
            }]),
            ..ForgeWorkspace::default()
        }
    }

    #[test]
    fn an_offer_destination_belongs_only_to_the_assigned_attempt() {
        let mut claims = Claims::new(1);
        let limits = temper_engine_step_kit::start::limits().forge;
        let bound = limits.name_bytes;
        let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
        let forge = forge::Domain::new(&limits, 7, config, &[], &[], false).expect("bounded forge fixture");
        let tag = 3;
        let task = 7;
        let attempt = 1;
        let offer = b"temper/7/o7";
        let mut workspace = test_workspace(Repository { forge: 1, repository: 2 }, tag, b"temper/7/p7");
        workspace.repositories[0].copy = Some(Box::new(forge::workspace::CopyCheckout {
            copy_head: [1; 32],
            offer: offer.as_slice().into(),
            offer_head: [2; 32],
            due: None,
        }));
        claims.keep(task, attempt, &workspace, true, bound);
        assert!(claims.named(&forge, bound, Attempt { task, attempt }, tag, offer, false).is_some());
        assert!(claims.named(&forge, bound, Attempt { task, attempt: attempt + 1 }, tag, offer, false).is_none());
        assert!(claims.named(&forge, bound, Attempt { task: task + 1, attempt }, tag, offer, false).is_none());
    }
}
