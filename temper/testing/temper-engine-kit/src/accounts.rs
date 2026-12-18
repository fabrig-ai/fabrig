//! A person's model accounts, as the accounts page and the tools keep them: a key added under a name the act
//! may be sent again under, the rank, retry and forget acts, and the accounts the engine then shows, the
//! deployment's beside the person's. The account component is the world's scripted one, which grants each key.
use crate::{CHANNEL, D, Duration, Person, TICKS};
use jig_domain_accounts as accounts;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::documents::{self, Document, Watched, Window};
use jig_domain_core::{Carried, Carrying};
use jig_domain_host::LinkUp;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::protocol;

/// What kind a source of an account is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    SignIn,
    Key,
    Program,
}

/// A source of an account, in the order a run takes them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptSource {
    pub number: u32,
    pub kind: SourceKind,
    /// The name of a program's login.
    pub name: Option<String>,
}

/// An account as the accounts document shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kept {
    pub number: u32,
    pub provider: Option<u32>,
    /// Whether the deployment holds it: the person's own accounts are held by their party.
    pub deployment: bool,
    /// Whether the deployment's account waits for its limit to reset (the person's accounts are not told).
    pub limited: bool,
    pub sources: Vec<KeptSource>,
}

/// A provider the deployment offers its people to connect, as their frame shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Provider {
    pub number: u32,
    pub name: String,
    pub sign_in: bool,
    pub key: bool,
    /// The programs it offers a login for.
    pub programs: Vec<String>,
    /// The most bytes a key for it may have.
    pub key_bytes: u32,
}

fn kind(kind: accounts::Kind) -> Option<SourceKind> {
    match kind {
        accounts::Kind::SignIn => Some(SourceKind::SignIn),
        accounts::Kind::Key => Some(SourceKind::Key),
        accounts::Kind::Program => Some(SourceKind::Program),
        accounts::Kind::None => None,
    }
}

fn sources(lines: &[documents::SourceLine]) -> Vec<KeptSource> {
    lines
        .iter()
        .filter_map(|line| {
            Some(KeptSource {
                number: line.number,
                kind: kind(line.kind)?,
                name: line.name.as_deref().map(|name| String::from_utf8_lossy(name).into_owned()),
            })
        })
        .collect()
}

impl D {
    /// The person adds a key for `provider` (joining the account `join` where one is named), as the page and
    /// the tools send it: the act is keyed by `request`, so that sending it again is a replay of the first.
    /// The source it keeps, or the refusal's words.
    pub fn add_key(&mut self, person: Person, request: u8, provider: u32, join: Option<u32>) -> Result<u32, String> {
        let digest = [request; 32];
        let change = people::AccountChange::AddKey { provider, join, digest };
        let carried = Carried { number: (1_u64 << 63) + u64::from(request), digest };
        match self.account_act(person, request, ApplicationScope::Own, Some(carried), change)? {
            people::Outcome::AccountKeyKept { source } => Ok(source),
            other => Err(format!("no key was kept: {other:?}")),
        }
    }

    /// The person signs in to a plan of `provider`, and the issuer lets them: the source the sign-in made.
    pub fn sign_in_plan(&mut self, person: Person, request: u8, provider: u32) -> u32 {
        self.signing_in(person, request, provider, false)
    }

    /// Like `sign_in_plan`, but the component has not granted the plan's credential yet when it returns: the
    /// plan is signed in and awaits `grant_source`.
    pub fn sign_in_plan_awaiting_grant(&mut self, person: Person, request: u8, provider: u32) -> u32 {
        self.signing_in(person, request, provider, true)
    }

    /// The component grants the source its first credential.
    pub fn grant_source(&mut self, source: u32) {
        let form = jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer);
        let granted =
            accounts::FromComponent::Granted { account: source, generation: 1, valid: Duration::from_secs(60), form };
        self.world.protocol.defer_grant_for = None;
        self.world.send(engine::Event::Account(accounts::Event::Component(granted)));
        self.run_until_quiet();
    }

    fn signing_in(&mut self, person: Person, request: u8, provider: u32, defer: bool) -> u32 {
        let op = Op::AccountSignIn { holder: people::AccountHolder::Own, provider };
        let before = self.send_act(person, request, ApplicationScope::Own, None, op);
        let mut source = None;
        for _ in 0..TICKS {
            source = self.world.protocol.accounts.iter().find_map(|asked| match asked {
                accounts::Request::Signing(accounts::Signing::SignIn { source, provider: of }) if *of == provider => {
                    Some(*source)
                }
                _ => None,
            });
            if source.is_some() {
                break;
            }
            self.world.tick();
        }
        let source = source.expect("the sign-in reached its component");
        if defer {
            self.world.protocol.defer_grant_for = Some(source);
        }
        let address: Box<[u8]> = b"https://issuer/visit".as_slice().into();
        self.world.send(engine::Event::Account(accounts::Event::Visited { source, address }));
        let started = self.reply_to(before).expect("the sign-in started");
        assert!(matches!(started, people::Outcome::AccountSignInStarted { source: got, .. } if got == source));
        self.world.send(engine::Event::Account(accounts::Event::SignedIn {
            source,
            subject: b"subject".as_slice().into(),
            display: b"pat@example.com".as_slice().into(),
            declined: false,
            said: accounts::Said::default(),
        }));
        self.run_until_quiet();
        source
    }

    /// The person moves the source `source` of their account to the place `place` among its sources.
    pub fn rank_source(
        &mut self,
        person: Person,
        request: u8,
        account: u32,
        source: u32,
        place: u32,
    ) -> Result<(), String> {
        let change = people::AccountChange::MoveSource { account, source, place };
        self.account_act(person, request, ApplicationScope::Own, None, change).map(|_| ())
    }

    /// The person moves the account to the place `place` (counted from zero) among theirs.
    pub fn rank_account(&mut self, person: Person, request: u8, account: u32, place: u32) -> Result<(), String> {
        let change = people::AccountChange::MoveAccount { account, place };
        self.account_act(person, request, ApplicationScope::Own, None, change).map(|_| ())
    }

    /// The person resumes the source that reached its limit.
    pub fn retry_source(&mut self, person: Person, request: u8, source: u32) -> Result<(), String> {
        let change = people::AccountChange::Resume { source };
        self.account_act(person, request, ApplicationScope::Own, None, change).map(|_| ())
    }

    /// The person removes the account with every source it holds.
    pub fn forget_account(&mut self, person: Person, request: u8, account: u32) -> Result<(), String> {
        let change = people::AccountChange::Remove { account };
        self.account_act(person, request, ApplicationScope::Own, None, change).map(|_| ())
    }

    /// The person's accounts, in the order a run takes them.
    pub fn accounts_of(&mut self, person: Person) -> Vec<Kept> {
        let document = self.accounts_document(person);
        document
            .accounts
            .iter()
            .map(|line| Kept {
                number: line.number,
                provider: line.provider,
                deployment: line.holder == accounts::Holder::Deployment,
                limited: false,
                sources: sources(line.sources.as_slice()),
            })
            .collect()
    }

    /// Whether the person's accounts are settled: no sign-in of theirs is under way and no source made waits for
    /// its first grant.
    pub fn accounts_settled(&mut self, person: Person) -> bool {
        self.accounts_document(person).settled
    }

    fn accounts_document(&mut self, person: Person) -> Box<documents::Accounts> {
        let watcher = Token::new(9_000 + u64::from(self.next_key()));
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: person.sign_in,
            subject: Watched::Accounts,
            window: Window { rows: 8, after: None },
        }));
        self.world.until(Until::Ready);
        let found = self.world.documents.iter().rev().find_map(|(name, document)| match document {
            Document::Accounts(accounts) if *name == watcher => Some(accounts.clone()),
            _ => None,
        });
        let document = found.expect("the accounts were delivered to the watch");
        self.world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
        self.world.until(Until::Ready);
        document
    }

    /// The providers the person is offered to connect, as their frame shows them.
    pub fn providers_of(&mut self, person: Person) -> Vec<Provider> {
        let watcher = Token::new(9_000 + u64::from(self.next_key()));
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: person.sign_in,
            subject: Watched::Frame,
            window: Window { rows: 8, after: None },
        }));
        self.world.until(Until::Ready);
        let found = self.world.documents.iter().rev().find_map(|(name, document)| match document {
            Document::Frame(frame) if *name == watcher => Some(frame.clone()),
            _ => None,
        });
        let frame = found.expect("the frame was delivered to the watch");
        self.world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
        self.world.until(Until::Ready);
        frame
            .providers
            .iter()
            .map(|offer| Provider {
                number: offer.provider,
                name: String::from_utf8_lossy(&offer.name.bytes).into_owned(),
                sign_in: offer.sign_in,
                key: offer.key,
                programs: offer.programs.iter().map(|name| String::from_utf8_lossy(name).into_owned()).collect(),
                key_bytes: offer.key_bytes,
            })
            .collect()
    }

    /// The deployment's own accounts, as the owner sees them in its settings.
    pub fn deployment_accounts(&mut self) -> Vec<Kept> {
        let owner = self.owner();
        let watcher = Token::new(9_000 + u64::from(self.next_key()));
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: owner.sign_in,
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
        document
            .accounts
            .iter()
            .map(|line| Kept {
                number: line.number,
                provider: line.provider,
                deployment: line.holder == accounts::Holder::Deployment,
                limited: matches!(line.state, documents::AccountState::Later { .. }),
                sources: sources(line.sources.as_slice()),
            })
            .collect()
    }

    /// The worker tells the root that the run of `task` reached the limit of the source `source`, to reset after
    /// `reset` where it says when.
    pub fn worker_limited(&mut self, task: u64, source: u32, reset: Option<Duration>) {
        let run = self.world.assigned.iter().rev().find(|run| run.task == task).expect("the task has a run").clone();
        let limited =
            LinkUp::Limited { run: Token::new(run.task), attempt: Token::new(run.attempt), account: source, reset };
        self.world.send(protocol::up(CHANNEL, limited, engine::Parts::none()));
        self.run_until_quiet();
    }

    fn account_act(
        &mut self,
        person: Person,
        request: u8,
        scope: ApplicationScope,
        carried: Option<Carried>,
        change: people::AccountChange,
    ) -> Result<people::Outcome, String> {
        let op = Op::AccountChange { holder: people::AccountHolder::Own, change };
        self.act_carrying(person, request, scope, carried, op)
    }

    /// An act sent under the key `request`, carrying a key where one is named: its outcome, or the refusal's
    /// words. Sent again under the same key, it is the same act replayed.
    fn act_carrying(
        &mut self,
        person: Person,
        request: u8,
        scope: ApplicationScope,
        carried: Option<Carried>,
        op: Op,
    ) -> Result<people::Outcome, String> {
        let before = self.send_act(person, request, scope, carried, op);
        self.reply_to(before)
    }

    fn send_act(
        &mut self,
        person: Person,
        request: u8,
        scope: ApplicationScope,
        carried: Option<Carried>,
        op: Op,
    ) -> usize {
        let before = self.world.web_replies.len();
        let actor = Actor::Party {
            reply: ReplyTo::new(Token::new(u64::from(request))),
            sign_in: person.sign_in,
            key: [request; 16],
        };
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(actor, scope, op)),
            carrying: carried.map(Carrying::Key),
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        before
    }

    fn reply_to(&mut self, before: usize) -> Result<people::Outcome, String> {
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(outcome)) => {
                    let outcome = outcome.clone();
                    self.run_until_quiet();
                    return Ok(outcome);
                }
                Some(reply) => panic!("the act got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act got no outcome");
    }
}
