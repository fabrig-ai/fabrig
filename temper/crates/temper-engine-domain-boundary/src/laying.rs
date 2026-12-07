//! The root’s playground laying site (temper/docs/design/protocol/setup/playground-laying.md, 5.2).
use alloc::boxed::Box;
use jig_domain_core as jig;
use temper_engine_domain_forge as forge;

/// The ordinary project and active settings the composition lays the seed into.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Site {
    /// Number of the playground's fake forge.
    pub forge: u16,
    /// Number of the kept scripted account.
    pub account: u32,
    /// The fake forge's API host, as furnished to an ordinary adoption.
    pub host: Box<[u8]>,
    /// The owner of the repository named in the forge's document.
    pub owner: Box<[u8]>,
    /// The repository's name under that owner.
    pub name: Box<[u8]>,
    /// Filled by the forge's part with the answers the bot would read at connection.
    pub adoption_facts: Option<forge::AdoptionFacts>,
    pub repository: skein_forge::api::Repository,
    pub project: u32,
    pub landing: Box<[u8]>,
    pub person: u64,
    pub connector: u16,
    pub settings: u32,
    pub charters: u64,
    pub authority: jig::tasks::Authority,
    pub funding: jig::tasks::FundingRecord,
    pub last_decision: u32,
    pub ask: jig::Template,
    /// Deployment template, charter wake policy and person's funding pool for a standing Triager.
    pub triager: Option<Standing>,
    /// Deployment endpoint used to render the seed's conversation windows.
    pub transcript_endpoint: u32,
    /// Source selected for the scripted account, if it can serve the project.
    pub transcript_source: Option<u32>,
    pub limits: jig::tasks::Limits,
    pub ways: Box<[temper_engine_domain_ways::Resolved]>,
    pub checking: Option<Box<forge::change_way::ChangeWay>>,
    /// Deployment reviewer for the landing floor, as on ordinary change rows.
    pub review_charter: u32,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Standing {
    pub template: jig::Template,
    pub wake: jig::tasks::WakePolicy,
    pub funding: PersonPool,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum PersonPool {
    Kept(jig::tasks::FundingRecord),
    /// The deployment's allotment for the person's pool if this is its first task.
    Unopened {
        budget: u64,
    },
}
