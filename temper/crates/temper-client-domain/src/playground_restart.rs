//! The initiating browser holds its rendered frame until the replacement's Home
//! (temper/docs/design/client/forge/family.md, 7; temper/docs/design/playground.md, 6).
use crate::{Domain, Limits, Request, forge, pages, route};
use jig_client::Link;
use skein_lib::{Env, Queue};

#[derive(Debug)]
pub(crate) struct Restart {
    intent: Intent,
    shown: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Intent {
    Idle,
    Hosted { party: u64, old: u32, stage: Stage },
    Replacement { party: Option<u64>, stage: Stage },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Ending,
    EndFailed,
    ReadyToStart,
    Starting,
    StartFailed,
    SigningIn,
    ReplacementFailed,
}

impl Restart {
    pub(crate) const fn new() -> Self {
        Self { intent: Intent::Idle, shown: 0 }
    }

    pub(crate) const fn shown(&self) -> u64 {
        self.shown
    }

    fn set(&mut self, intent: Intent) {
        if self.intent != intent {
            self.intent = intent;
            self.shown = self.shown.checked_add(1).expect("playground restart revisions fit");
        }
    }
}

impl Intent {
    const fn stage(self) -> Option<Stage> {
        match self {
            Self::Idle => None,
            Self::Hosted { stage, .. } | Self::Replacement { stage, .. } => Some(stage),
        }
    }

    const fn at(self, stage: Stage) -> Self {
        match self {
            Self::Idle => Self::Idle,
            Self::Hosted { party, old, .. } => Self::Hosted { party, old, stage },
            Self::Replacement { party, .. } => Self::Replacement { party, stage },
        }
    }
}

impl Domain {
    /// Whether this browser holds the previous frame, including an actionable failure.
    #[must_use]
    pub fn playground_restart_held(&self) -> bool {
        self.playground_restart.intent != Intent::Idle
    }

    /// Whether Start over is now a retry of the interrupted stage.
    #[must_use]
    pub fn playground_restart_failed(&self) -> bool {
        match self.playground_restart.intent.stage() {
            Some(Stage::EndFailed | Stage::StartFailed | Stage::ReplacementFailed) => true,
            Some(Stage::Ending | Stage::ReadyToStart | Stage::Starting | Stage::SigningIn) | None => false,
        }
    }

    /// The held foot uses the same failure words as Welcome. A failure without
    /// a start refusal (for example a refused link) uses its connection words.
    #[must_use]
    pub fn playground_restart_failure(&self) -> Option<&forge::playground::StartFailure> {
        if !self.playground_restart_failed() {
            return None;
        }
        if self.playground_restart.intent.stage() == Some(Stage::StartFailed) {
            return Some(self.forge.playground_failure().unwrap_or(&forge::playground::StartFailure::NotConnected));
        }
        Some(&forge::playground::StartFailure::NotConnected)
    }

    /// The worker owner has replaced the session, not the view. Seed the new
    /// draw revision beyond the old domain's, even before the printed link.
    pub fn hold_playground_replacement(&mut self, previous_shown: u64) {
        self.playground_restart.shown = previous_shown;
        self.playground_restart.intent = Intent::Idle;
        self.playground_restart.set(Intent::Replacement { party: None, stage: Stage::SigningIn });
    }

    /// The replacement worker (not a start in its signed-in session) needs retrying.
    #[must_use]
    pub fn playground_replacement_failed(&self) -> bool {
        self.playground_restart.intent.stage() == Some(Stage::ReplacementFailed)
    }

    /// A replacement worker or its printed sign-in could not be used. The
    /// worker owner, rather than a send to the interrupted world, retries it.
    pub fn fail_playground_replacement(&mut self) {
        if let intent @ Intent::Replacement { .. } = self.playground_restart.intent {
            self.playground_restart.set(intent.at(Stage::ReplacementFailed));
        }
    }

    /// Choose the ordinary start once the worker's welcome offer is ready.
    pub fn start_playground_replacement(&mut self, env: &Env<Limits>, out: &mut Queue<Request>) {
        let Intent::Replacement { party: Some(party), stage: Stage::SigningIn } = self.playground_restart.intent else {
            return;
        };
        if self.client.link().state == Link::Live && same_person(self, party) {
            self.playground_restart.set(Intent::Replacement { party: Some(party), stage: Stage::ReadyToStart });
            progress(self, env, out);
        }
    }
}

pub(crate) fn parked(root: &Domain) -> bool {
    match root.playground_restart.intent {
        Intent::Hosted { .. } => true,
        Intent::Idle | Intent::Replacement { .. } => false,
    }
}

pub(crate) fn begin(root: &mut Domain, env: &Env<Limits>, party: u64, old: u32, out: &mut Queue<Request>) {
    if root.client.link().state != Link::Live || !same_person(root, party) || root.pages.launchpad_enabled() {
        return;
    }
    let intent = Intent::Hosted { party, old, stage: Stage::Ending };
    root.playground_restart.set(intent);
    crate::playground::depart(root);
    route::park_playground(root, env, out);
    route::forge(root, env, forge::Event::Act { act: forge::Act::EndPlayground }, out);
}

pub(crate) fn reset(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) -> bool {
    let intent = root.playground_restart.intent;
    if let Intent::Hosted { stage: Stage::Ending | Stage::EndFailed, .. } = intent {
        root.playground_restart.set(intent.at(Stage::ReadyToStart));
        progress(root, env, out);
    }
    // Never open the setup exit on a late reset during the fresh start.
    intent != Intent::Idle
}

pub(crate) fn retry(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let intent = root.playground_restart.intent;
    let party = match intent {
        Intent::Hosted { party, .. } | Intent::Replacement { party: Some(party), .. } => party,
        Intent::Idle | Intent::Replacement { party: None, .. } => return,
    };
    if root.client.link().state != Link::Live || !same_person(root, party) {
        return;
    }
    if intent.stage() == Some(Stage::EndFailed) {
        root.playground_restart.set(intent.at(Stage::Ending));
        let mut child = Queue::uncapped();
        forge::playground::retry_end(&mut root.forge, env.limits.forge, &mut child);
        route::route_forge(root, env, &mut child, out);
    } else if intent.stage() == Some(Stage::StartFailed) {
        if root.forge.playground_start_accepted() {
            root.playground_restart.set(intent.at(Stage::Starting));
            let mut child = Queue::uncapped();
            forge::playground::read(&mut root.forge, &mut child);
            route::route_forge(root, env, &mut child, out);
        } else {
            root.playground_restart.set(intent.at(Stage::ReadyToStart));
            progress(root, env, out);
        }
    }
}

pub(crate) fn cancel(root: &mut Domain) {
    if root.playground_restart_held() {
        root.playground_restart.set(Intent::Idle);
        forge::playground::forget(&mut root.forge);
        crate::playground::depart(root);
    }
}

/// The link identifies a credential change before the new Me necessarily arrives.
pub(crate) fn credentials(root: &mut Domain, link_notice: Option<Link>) {
    let intent = root.playground_restart.intent;
    let link = root.client.link();
    let expected = match intent {
        Intent::Idle => return,
        Intent::Hosted { party, .. } | Intent::Replacement { party: Some(party), .. } => party,
        Intent::Replacement { party: None, stage } => {
            if let Some(party) = link.party {
                root.playground_restart.set(Intent::Replacement { party: Some(party), stage });
            }
            return;
        }
    };
    if root.signed_out
        || link_notice == Some(Link::SignedOut)
        || link.state == Link::SignedOut
        || (link.party.is_some() && link.party != Some(expected))
    {
        cancel(root);
    }
}

fn same_person(root: &Domain, party: u64) -> bool {
    match pages::accounts::current_me(&root.client) {
        Some(me) => me.party.number == party && root.client.link().party == Some(party),
        None => false,
    }
}

pub(crate) fn progress(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    credentials(root, None);
    let intent = root.playground_restart.intent;
    let (party, old, stage) = match intent {
        Intent::Idle => return,
        Intent::Hosted { party, old, stage } => (party, Some(old), stage),
        Intent::Replacement { party: Some(party), stage } => (party, None, stage),
        Intent::Replacement { party: None, .. } => {
            if root.client.link().not_signed_in.is_some() {
                root.fail_playground_replacement();
            }
            return;
        }
    };
    if root.client.link().state != Link::Live || !same_person(root, party) {
        return;
    }
    match stage {
        Stage::Ending => {
            if root.forge.playground_absent() && !root.forge.playground_read_pending() {
                root.playground_restart.set(intent.at(Stage::ReadyToStart));
                start(root, env, out);
            } else if !root.forge.playground_end_pending() && !root.forge.playground_read_pending() && !resetting(root)
            {
                root.playground_restart.set(intent.at(Stage::EndFailed));
            }
        }
        Stage::ReadyToStart => start(root, env, out),
        Stage::Starting => {
            if root.forge.playground_request().is_some() {
                return;
            }
            if root.forge.playground_failure().is_some() {
                root.playground_restart.set(intent.at(Stage::StartFailed));
            } else if root.forge.playground_running()
                && let Some(project) = project(root)
                && Some(project) != old
            {
                if pages::select_playground(&mut root.pages, &root.client, project) {
                    root.playground_restart.set(Intent::Idle);
                    route::playground_home(root, env, project, out);
                }
            } else if !root.forge.playground_read_pending() && !root.forge.playground_starting() {
                root.playground_restart.set(intent.at(Stage::StartFailed));
            }
        }
        Stage::EndFailed | Stage::StartFailed | Stage::SigningIn | Stage::ReplacementFailed => {}
    }
}

fn resetting(root: &Domain) -> bool {
    match root.forge.playground() {
        Some(answer) => answer.state == forge::PlaygroundState::Resetting,
        None => false,
    }
}

fn project(root: &Domain) -> Option<u32> {
    root.forge.playground()?.project
}

fn start(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let intent = root.playground_restart.intent;
    root.playground_restart.set(intent.at(Stage::Starting));
    route::forge(root, env, forge::Event::Act { act: forge::Act::StartPlayground }, out);
    if root.forge.playground_request().is_none() {
        root.playground_restart.set(intent.at(Stage::StartFailed));
    }
}
