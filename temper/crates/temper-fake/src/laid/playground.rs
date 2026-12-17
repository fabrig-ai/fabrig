//! Lay Whiteboard on the host's fake forge (temper/docs/design/protocol/setup/playground-laying.md, 3.2 and 5.3).
use super::forge;
use crate::{
    Refusal, read, transcript,
    whiteboard::{self, Screenplay},
};
use alloc::boxed::Box;
use core::ops::Deref;
use jig_domain_core_vocabulary::numbers::Deployment;
use jig_protocol_config::Path;
use skein_fake_forge_domain::{Config, Domain, api as raw};
use skein_forge::api;
use skein_lib::{Env, List, Wall, bytes::concat};
use temper_engine_domain_forge::{AdoptionFacts, Protection, workflow_names};
use temper_engine_domain_forge_vocabulary::playground_story::Seed;
use temper_engine_domain_settings::playground::laying::{self, Forged, Numbers, Site};
use temper_engine_service_vocabulary::Laid;

/// Expand and number the seed, lay the forge, then build the service's commit rows.
/// The host discards the fake's image if the laying fails.
pub fn playground(
    domain: &mut Domain,
    env: &Env<Config>,
    deployment: &Deployment,
    site: Site,
    now: Wall,
) -> Result<Laid, Refusal> {
    if is_widget(&site) {
        return widget(domain, env, deployment, site, now);
    }
    run(Playground::new(*deployment, site, now), domain, env)
}

/// `playground` from a screenplay the caller already holds: the same `Laid` for the same deployment, site and
/// time, without expanding the constant Whiteboard again. The Widget fixture takes no screenplay.
pub fn playground_from(
    screenplay: &Screenplay,
    domain: &mut Domain,
    env: &Env<Config>,
    deployment: &Deployment,
    site: Site,
    now: Wall,
) -> Result<Laid, Refusal> {
    if is_widget(&site) {
        return widget(domain, env, deployment, site, now);
    }
    run(Playground::from_screenplay(screenplay, *deployment, site, now), domain, env)
}

/// Whether the site is the explicit Widget fixture, which is laid with no screenplay.
#[must_use]
pub fn is_widget(site: &Site) -> bool {
    site.owner.as_ref() == b"playground" && site.name.as_ref() == b"widget"
}

fn run(mut laying: Playground<'_>, domain: &mut Domain, env: &Env<Config>) -> Result<Laid, Refusal> {
    for _ in 0..Playground::STEPS {
        if let Some(laid) = laying.advance(domain, env)? {
            return Ok(laid);
        }
    }
    unreachable!("every layer advances the laying")
}

// The explicit Widget fixture has an adoption but no arrival history.
fn widget(
    domain: &Domain,
    env: &Env<Config>,
    deployment: &Deployment,
    mut site: Site,
    now: Wall,
) -> Result<Laid, Refusal> {
    let repository = concat(&[&site.owner, b"/", &site.name]);
    site.adoption_facts = Some(adoption(domain, env, &repository, &site)?);
    let head = domain.branch(&repository, &site.landing).expect("adoption found the home head");
    let seed = Seed { chats: Box::new([]), pieces: Box::new([]), triager: None, brief: None };
    let numbers = laying::number(&seed, deployment).at_site(site);
    let home = skein_fake_forge_domain::commit_bytes(head);
    let forged = Forged { home, landing: home, method_files: Box::new([]), changes: Box::new([]) };
    Ok(Laid { rows: laying::seed_rows(&seed, &numbers, &forged, now), deployment: numbers.deployments().1 })
}

/// The same steps used by `playground`, exposed for the service's timing diagnostic.
#[doc(hidden)]
#[derive(Debug)]
pub struct Playground<'a> {
    now: Wall,
    step: Option<Step<'a>>,
}

/// The screenplay a laying reads: expanded by its own first layer, or held by the caller.
#[derive(Debug)]
enum Held<'a> {
    Expanded(Box<Screenplay>),
    Lent(&'a Screenplay),
}

impl Deref for Held<'_> {
    type Target = Screenplay;
    fn deref(&self) -> &Screenplay {
        match self {
            Self::Expanded(screenplay) => screenplay,
            Self::Lent(screenplay) => screenplay,
        }
    }
}

#[derive(Debug)]
enum Step<'a> {
    Expand { deployment: Deployment, site: Box<Site> },
    Number { screenplay: Held<'a>, deployment: Deployment, site: Box<Site> },
    Forge { screenplay: Held<'a>, numbers: Numbers, site: Box<Site> },
    Conversations { screenplay: Held<'a>, numbers: Numbers, forged: Forged, model: transcript::Model },
    Rows { seed: Box<Seed>, numbers: Numbers, forged: Forged },
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Layer {
    Expansion,
    Numbering,
    Forge,
    Conversations,
    Rows,
}

impl Playground<'static> {
    /// A laying that expands the Whiteboard screenplay as its first layer.
    #[must_use]
    pub fn new(deployment: Deployment, site: Site, now: Wall) -> Self {
        Self { now, step: Some(Step::Expand { deployment, site: Box::new(site) }) }
    }
}

impl<'a> Playground<'a> {
    const STEPS: u8 = 5;

    /// A laying from a screenplay the caller holds, which starts at numbering: no expansion layer.
    #[must_use]
    pub fn from_screenplay(screenplay: &'a Screenplay, deployment: Deployment, site: Site, now: Wall) -> Self {
        let step = Step::Number { screenplay: Held::Lent(screenplay), deployment, site: Box::new(site) };
        Self { now, step: Some(step) }
    }

    #[must_use]
    pub fn layer(&self) -> Option<Layer> {
        Some(match self.step.as_ref()? {
            Step::Expand { .. } => Layer::Expansion,
            Step::Number { .. } => Layer::Numbering,
            Step::Forge { .. } => Layer::Forge,
            Step::Conversations { .. } => Layer::Conversations,
            Step::Rows { .. } => Layer::Rows,
        })
    }

    pub fn advance(&mut self, domain: &mut Domain, env: &Env<Config>) -> Result<Option<Laid>, Refusal> {
        let Some(step) = self.step.take() else { return Ok(None) };
        let step = match step {
            Step::Expand { deployment, site } => {
                Step::Number { screenplay: Held::Expanded(Box::new(whiteboard::load()?)), deployment, site }
            }
            Step::Number { screenplay, deployment, site } => {
                let numbers = laying::number(screenplay.arrival(), &deployment);
                Step::Forge { screenplay, numbers, site }
            }
            Step::Forge { screenplay, numbers, mut site } => {
                let repository = concat(&[&site.owner, b"/", &site.name]);
                let forged = forge(domain, env, &repository, screenplay.arrival(), &numbers)?;
                site.adoption_facts = Some(adoption(domain, env, &repository, &site)?);
                // The scripted provider (protocol/configuration/providers.md, 4).
                let model = transcript::Model {
                    endpoint: Box::from(b"demo".as_slice()),
                    name: Box::from(b"demo".as_slice()),
                    dialect: 3,
                    account: site.transcript_source,
                    affinity: numbers.deployments().0.id,
                };
                Step::Conversations { screenplay, numbers: numbers.at_site(*site), forged, model }
            }
            Step::Conversations { screenplay, numbers, forged, model } => {
                let seed = Box::new(screenplay.conversations(screenplay.arrival(), &numbers, &forged, &model)?);
                Step::Rows { seed, numbers, forged }
            }
            Step::Rows { seed, numbers, forged } => {
                let rows = laying::seed_rows(&seed, &numbers, &forged, self.now);
                return Ok(Some(Laid { rows, deployment: numbers.deployments().1 }));
            }
        };
        self.step = Some(step);
        Ok(None)
    }
}

/// Use the facts of the repository the restore will reconnect to. The bot's
/// write grant is made by reconcile; the peer need not be serving yet.
#[doc(hidden)]
pub fn adoption(domain: &Domain, env: &Env<Config>, repository: &[u8], site: &Site) -> Result<AdoptionFacts, Refusal> {
    let path = Path::root().member(b"forge").member(repository);
    let Ok(raw::Answer::Located { id }) = domain.inspect(&env.limits, repository, &raw::Read::Locate) else {
        return Err(read::why(&path, b"could not locate the laid repository"));
    };
    if id != site.repository.repository {
        return Err(read::why(&path, b"the laid repository has a different number"));
    }
    let Ok(raw::Answer::Settings(settings)) = domain.inspect(&env.limits, repository, &raw::Read::Settings) else {
        return Err(read::why(&path, b"could not read repository settings"));
    };
    let Some(head) = domain.branch(repository, &site.landing) else {
        return Err(read::why(&path, b"the landing branch has no head"));
    };
    let protection = match domain.inspect_protection(repository, &site.landing) {
        Some(rule) => Protection::Rule(api::Protection {
            queue: rule.queue,
            signatures: false,
            linear: rule.linear,
            code_owners: rule.code_owners,
            bypass: api::Bypass::Never,
            branch: rule.branch.clone(),
            contexts: rule.contexts.clone(),
            approvals: rule.approvals,
            dismiss_stale: rule.dismiss_stale,
        }),
        None => Protection::Absent,
    };
    Ok(AdoptionFacts {
        permission: api::Permission::Write,
        protection,
        settings: api::Settings {
            default_branch: settings.default,
            merge: settings.merge,
            squash: settings.squash,
            rebase: settings.rebase,
        },
        workflows: workflows(domain, &env.limits, repository, head, &path)?,
    })
}

fn workflows(
    domain: &Domain,
    config: &Config,
    repository: &[u8],
    head: u64,
    path: &Path,
) -> Result<Box<[Box<[u8]>]>, Refusal> {
    for directory in [b".forgejo/workflows".as_slice(), b".github/workflows"] {
        match domain.inspect(config, repository, &raw::Read::File { commit: head, path: Box::from(directory) }) {
            Ok(raw::Answer::Directory(entries)) => {
                let mut out = List::allocated(u32::try_from(entries.len()).expect("bounded forge directory"));
                for entry in entries {
                    let kind = match entry.kind {
                        raw::EntryKind::Directory => api::EntryKind::Directory,
                        raw::EntryKind::File => api::EntryKind::File,
                        raw::EntryKind::Link => api::EntryKind::Link,
                    };
                    out.push(api::Entry { name: entry.name, kind }).expect("one per entry");
                }
                return Ok(workflow_names(out.as_slice()));
            }
            Ok(raw::Answer::File(_)) | Err(raw::Error::Missing(raw::What::File)) => {}
            Ok(_) | Err(_) => return Err(read::why(path, b"could not read the workflow directory")),
        }
    }
    Ok(Box::new([]))
}
