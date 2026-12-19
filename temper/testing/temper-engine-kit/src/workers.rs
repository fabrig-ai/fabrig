//! The workers an owner configures in the deployment's settings, and what the deployment's document says of them
//! beside its accounts and the hosts that have joined: a worker added, revised and removed by number, and refused where its name
//! can't be one.
use crate::{D, Kept};
use jig_domain_contract::ops::{Act as Acting, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::documents::{Document, Watched, Window};
use jig_domain_core::settings as core_settings;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::kinds;

/// A worker as the deployment's settings keep it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkerLine {
    pub number: u32,
    pub name: String,
    pub places: u32,
    pub digest: Option<[u8; 32]>,
    /// Whether the owner removed it: it stays listed, and its number is free for the same name again.
    pub withdrawn: bool,
    /// Whether a host has joined as this worker.
    pub linked: bool,
}

/// A host that has joined, as the deployment's document shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HostLine {
    pub channel: u64,
    pub name: Option<String>,
    pub connected: bool,
}

/// The deployment document as its owner reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DeploymentShown {
    /// The deployment's own accounts and the people's, as the settings show them.
    pub accounts: Vec<Kept>,
    /// The workers the settings keep.
    pub workers: Vec<WorkerLine>,
    /// The hosts that joined.
    pub hosts: Vec<HostLine>,
}

impl D {
    /// The owner sets worker `number` by `name`, with `places` and the digest of its secret, as the Workers tab's
    /// Add and its places field do: the refusal's words where it is refused.
    pub fn set_worker(&mut self, number: u32, name: &str, places: u32, digest: [u8; 32]) -> Result<(), String> {
        let worker = core_settings::WorkerSetting {
            number,
            name: name.as_bytes().into(),
            places,
            digest: Some(digest),
            withdrawn: false,
        };
        self.change_worker(number, core_settings::Edit::Set(core_settings::Value::Worker(Box::new(worker))))
    }

    /// The owner removes worker `number`, as its Remove button does.
    pub fn remove_worker(&mut self, number: u32) -> Result<(), String> {
        self.change_worker(number, core_settings::Edit::Removed)
    }

    fn change_worker(&mut self, number: u32, edit: core_settings::Edit) -> Result<(), String> {
        let key = self.next_key();
        let before = self.world.web_replies.len();
        let against = kinds::revision(&self.world.store.rows);
        let items = Box::new([core_settings::Item { setting: core_settings::Setting::Worker(number), edit }]);
        let change = Box::new(core_settings::Change { against, items, running: core_settings::Running::Stays });
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Acting::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                ApplicationScope::Deployment,
                Op::ChangeSettings {
                    against,
                    digest: [key; 32],
                    projects: core_settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        self.world.until(Until::Ready);
        self.run_until_quiet();
        match self.world.web_replies.get(before) {
            Some(people::Reply::Outcome(people::Outcome::SettingsChanged { .. })) => Ok(()),
            Some(reply) => Err(format!("{reply:?}")),
            None => panic!("the settings act got no reply"),
        }
    }

    /// The deployment document as its owner reads it: the accounts it keeps, the workers the settings keep, and the
    /// hosts that joined.
    pub fn deployment_shown(&mut self) -> DeploymentShown {
        let watcher = Token::new(9_000 + u64::from(self.next_key()));
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            subject: Watched::Deployment,
            window: Window { rows: 8, after: None },
        }));
        self.world.until(Until::Ready);
        let found = self.world.documents.iter().rev().find_map(|(name, document)| match document {
            Document::Deployment(deployment) if *name == watcher => Some(deployment.clone()),
            _ => None,
        });
        let document = found.expect("the deployment was delivered to the watch");
        self.world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
        self.world.until(Until::Ready);
        let workers = document
            .worker_settings
            .iter()
            .map(|worker| WorkerLine {
                number: worker.number,
                name: String::from_utf8_lossy(&worker.name).into_owned(),
                places: worker.places,
                digest: worker.digest,
                withdrawn: worker.withdrawn,
                linked: worker.linked,
            })
            .collect();
        let hosts = document
            .hosts
            .iter()
            .map(|host| HostLine {
                channel: host.channel,
                name: host.name.as_ref().map(|name| String::from_utf8_lossy(name).into_owned()),
                connected: host.connected,
            })
            .collect();
        DeploymentShown { accounts: crate::accounts::deployment_kept(document.accounts.as_slice()), workers, hosts }
    }
}
