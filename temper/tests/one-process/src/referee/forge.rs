//! Outside branch moves and completed shell writes, independent of either root
//! (temper/docs/design/domain/forge/change/gates.md, 2).
use crate::{
    fixtures,
    world::{Proc, Pushed, Story},
};
use skein_fake_forge_domain::{Observation, api};
use std::collections::BTreeMap;
use temper_playground::programs::{Harness, Process};

#[derive(Clone, Copy)]
enum Subject {
    World(Story),
    WhiteboardArrival,
}

pub(crate) struct Forge {
    transport: temper_fake_git_hosted::Typed,
    ledger: Option<Vec<Observation>>,
    tree: BTreeMap<Vec<u8>, Vec<u8>>,
    pub(crate) pushed: Vec<Pushed>,
    merged: Vec<(u64, u64)>,
    subject: Subject,
    edited: bool,
    prepared: bool,
    hooks: Option<std::net::SocketAddr>,
    hook_pushed: bool,
}
impl Forge {
    pub(crate) fn new(transport: temper_fake_git_hosted::Typed, story: Story) -> Self {
        Self::for_subject(transport, Subject::World(story))
    }

    pub(crate) fn whiteboard_arrival(transport: temper_fake_git_hosted::Typed) -> Self {
        Self::for_subject(transport, Subject::WhiteboardArrival)
    }

    fn for_subject(transport: temper_fake_git_hosted::Typed, subject: Subject) -> Self {
        let content: &[u8] = if matches!(subject, Subject::World(Story::Merge)) { b"topic\n" } else { b"base\n" };
        let mut tree = BTreeMap::from([(b"conflict.txt".to_vec(), content.to_vec())]);
        if crate::stories::recovery::merge_granted() {
            tree.insert(b"README.md".to_vec(), crate::stories::recovery::README.to_vec());
        } else if let Subject::World(story) = subject
            && crate::stories::repository_walk()
        {
            tree.extend(crate::stories::walk_files(story));
        }
        Self {
            transport,
            ledger: None,
            tree,
            pushed: Vec::new(),
            merged: Vec::new(),
            subject,
            edited: false,
            prepared: false,
            hooks: None,
            hook_pushed: false,
        }
    }
    fn is_playground(&self) -> bool {
        match self.subject {
            Subject::World(story) => story.is_playground(),
            Subject::WhiteboardArrival => true,
        }
    }

    pub(crate) fn keeping_ledger(mut self) -> Self {
        self.ledger = Some(Vec::new());
        self
    }
    pub(crate) fn take_ledger(&mut self) -> Vec<Observation> {
        std::mem::take(self.ledger.as_mut().expect("ledger enabled"))
    }
    pub(crate) fn hand_hooks(&mut self, bound: std::net::SocketAddr) {
        if self.is_playground() {
            return;
        }
        if self.hooks != Some(bound) {
            self.transport.forge.borrow_mut().hooks = Some(skein_fake_forge_forgejo::delivery::Endpoint {
                forge: 1,
                host: bound.to_string().into_bytes().into(),
                secret: skein_lib::Secret::new(fixtures::HOOK_SECRET.into()),
            });
            self.hooks = Some(bound);
        }
    }
    /// Move the hooked branch once, with no agent or pull-open event in this story.
    pub(crate) fn push_hook(&mut self, now: skein_lib::Time) -> Result<(), String> {
        if self.hooks.is_none() || self.hook_pushed {
            return Ok(());
        }
        let mut forge = self.transport.forge.borrow_mut();
        let env = skein_lib::Env { now, wall: skein_lib::Wall::EPOCH, limits: forge.config.clone() };
        skein_fake_forge_domain::advance(
            &mut forge.domain,
            &env,
            b"acme/app",
            b"main",
            b"conflict.txt",
            b"other\n",
            fixtures::MOVING_USER,
        )
        .map_err(|why| format!("outside push: {why:?}"))?;
        self.hook_pushed = true;
        Ok(())
    }
    pub(crate) fn adopted(&mut self) {
        if matches!(self.subject, Subject::World(Story::Merge)) && !self.prepared {
            crate::stories::prepare_merge_branch(&self.transport);
            self.prepared = true;
        }
    }
    pub(crate) fn observe<H: Harness>(&mut self, procs: &[Process<H>]) -> Result<(), String> {
        for proc in procs {
            if let Process::Forge(peer) = proc
                && ((peer.address().is_some()) && (peer.address() != Some(fixtures::FORGE)))
            {
                return Err(String::from("forge binds the configured address"));
            }
            if let Process::Shell(shell) = proc
                && !shell.written.is_empty()
            {
                self.tree.insert(shell.target.clone(), shell.written.clone());
                self.edited = true;
            }
        }
        let mut forge = self.transport.forge.borrow_mut();
        while let Some(observed) = forge.domain.pop_observation() {
            if let Some(ledger) = &mut self.ledger {
                ledger.push(observed.clone());
            }
            if let Observation::Merged { repository, head, commit, .. } = &observed {
                green(&forge, repository, *head)?;
                if commit != head {
                    self.merged.push((*head, *commit));
                }
            }
            let Observation::Moved { repository, branch, from, to, by } = observed else { continue };
            if by != 1 && !self.is_playground() {
                continue;
            }
            let metadata = forge.domain.metadata(&repository).map_err(|why| format!("observed repository: {why:?}"))?;
            if branch == metadata.default_branch && !self.merged.iter().any(|&(_, commit)| commit == to) {
                green(&forge, &repository, to)?;
            }
            if self.is_playground() {
                // Keep the landing branch's move too: a queue may land the
                // pushed head as a merge commit (temper/docs/design/domain/forge/change/gates.md, 2).
                let landed_push = self
                    .merged
                    .iter()
                    .any(|&(head, commit)| commit == to && self.pushed.iter().any(|push| push.commit == head));
                if from != Some(to) && (branch != metadata.default_branch || landed_push) {
                    let object = forge.domain.object(to).ok_or_else(|| String::from("pushed object"))?;
                    self.pushed.push(Pushed {
                        branch,
                        commit: to,
                        parents: object.parent.into_iter().chain(object.merge_parent).collect(),
                    });
                }
                continue;
            }
            // Git may create the remote branch at the editor's first committed change.
            // Earlier preparation has no completed agent write.
            if !self.edited || from == Some(to) || branch == metadata.default_branch {
                continue;
            }
            let object = forge.domain.object(to).ok_or_else(|| String::from("observed pushed object"))?;
            let tree: BTreeMap<_, _> =
                object.tree.iter().map(|(path, bytes)| (path.to_vec(), bytes.to_vec())).collect();
            match (&(tree), &(self.tree)) {
                (left, right) if left != right => {
                    let finding = String::from("pushed tree is the completed agent edits");
                    return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                }
                _ => {}
            }
            let parents = object.parent.into_iter().chain(object.merge_parent).collect();
            self.pushed.push(Pushed { branch, commit: to, parents });
        }

        Ok(())
    }
    pub(crate) fn hooks_complete(procs: &[Proc]) -> bool {
        use skein_fake_peers::forge::{Delivery, Observation};
        procs.iter().any(|proc| {
            let Proc::Forge(peer) = proc else { return false };
            let mut deliveries =
                peer.observations().iter().filter(|record| matches!(record, Observation::Delivery { .. }));
            // A pull-open hook can arrive alongside the push hook in one iteration.
            // The story needs the setup's missed hook, then the written push.
            if let (
                Some(Observation::Delivery { post: None, outcome: Delivery::NoAddress }),
                Some(Observation::Delivery { post: Some(post), outcome: Delivery::Written }),
            ) = (deliveries.next(), deliveries.next())
            {
                skein_lib::bytes::find(&post.head, b"\r\nX-Forgejo-Event: push\r\n").is_some()
            } else {
                false
            }
        })
    }
    pub(crate) fn signed_push(procs: &[Proc], change: Option<&Pushed>) -> bool {
        use skein_fake_peers::forge::{Delivery, Observation};
        procs.iter().any(|proc| {
            let Proc::Forge(peer) = proc else { return false };
            peer.observations().iter().any(|record| {
                let Observation::Delivery { post: Some(post), outcome: Delivery::Written } = record else {
                    return false;
                };
                post.head.starts_with(b"POST /hooks/1 HTTP/1.1\r\n")
                    && skein_lib::bytes::find(&post.head, b"\r\nX-Forgejo-Event: push\r\n").is_some()
                    && skein_lib::bytes::find(&post.head, b"\r\nX-Forgejo-Signature: ").is_some()
                    && change.is_none_or(|push| {
                        let body: serde_json::Value = serde_json::from_slice(&post.body).expect("signed push body");
                        let after = skein_fake_forge_forgejo::routes::object(push.commit).bytes;
                        body["ref"].as_str().and_then(|name| name.as_bytes().strip_prefix(b"refs/heads/"))
                            == Some(push.branch.as_ref())
                            && body["after"].as_str().map(str::as_bytes)
                                == Some(temper_engine_domain_forge::commit_text(&after).as_ref())
                    })
            })
        })
    }
    pub(super) fn saved_head(&self, task: u64) -> Option<u64> {
        let marker = if matches!(self.subject, Subject::World(story) if story.is_copy_chat()) { 'p' } else { 's' };
        let suffix = format!("/{marker}{task}");
        self.transport
            .forge
            .borrow()
            .domain
            .branches(b"acme/app")
            .iter()
            .find_map(|(branch, head)| branch.ends_with(suffix.as_bytes()).then_some(*head))
    }
    /// Judge the laid history by the forge's retained pull and commit facts,
    /// not by push and merge events that never happened in this visit.
    pub(crate) fn laid_whiteboard(&self, log: &temper_engine_domain_forge::LandingLog) -> Result<(), String> {
        let forge = self.transport.forge.borrow();
        let repository = b"playground/whiteboard";
        let main = forge.domain.branch(repository, b"main").ok_or("Whiteboard has no main")?;
        let on_main = log.landings.iter().filter(|row| row.branch.as_ref() == b"main");
        if on_main.clone().max_by_key(|row| row.at).and_then(|row| skein_fake_forge_domain::commit_count(&row.commit))
            != Some(main)
        {
            return Err("main is not at the last laid landing".into());
        }
        let mut pulls = std::collections::BTreeSet::new();
        for landing in on_main {
            let commit = skein_fake_forge_domain::commit_count(&landing.commit).ok_or("laid commit id")?;
            if !forge.domain.is_ancestor(commit, main) {
                return Err(format!("laid landing {commit} is not in main"));
            }
            for change in &landing.changes {
                let number = change.pull.ok_or("laid landing has no pull request")?;
                if !pulls.insert(number) {
                    return Err(format!("pull {number} is listed twice"));
                }
                let Ok(api::Answer::Pull(pull)) =
                    forge.domain.inspect(&forge.config, repository, &api::Read::Pull { number })
                else {
                    return Err(format!("laid pull {number} is missing from the forge"));
                };
                if pull.base.as_ref() != b"main"
                    || pull.merged != Some(commit)
                    || pull.statuses.is_empty()
                    || pull.statuses.iter().any(|status| status.state != api::Check::Passed)
                {
                    return Err(format!("pull {number} did not land green on main at {commit}"));
                }
            }
        }
        if pulls.len() != 7 {
            return Err(format!("expected seven laid landings on main, found {}", pulls.len()));
        }
        Ok(())
    }

    pub(crate) fn complete(&self) -> bool {
        if matches!(self.subject, Subject::World(Story::PlaygroundA)) && crate::world::playground_answers() != 3 {
            return false;
        }
        self.forge_complete()
    }
    /// Completion judged from the forge alone; the terminal person's replies belong to `complete`.
    pub(crate) fn forge_complete(&self) -> bool {
        if self.is_playground() {
            let outcome = crate::stories::playground::outcome(&self.transport);
            let landed = self.pushed.iter().any(|push| {
                push.commit == outcome.main
                    || self.merged.iter().any(|&(head, commit)| head == push.commit && commit == outcome.main)
            });
            return outcome.csv && outcome.green && landed;
        }
        self.pushed.iter().any(|push| {
            !matches!(self.subject, Subject::World(Story::Merge))
                || push.parents == [fixtures::BRANCH_HEAD, fixtures::MOVED_BASE]
        })
    }
}
fn green(forge: &skein_fake_peers::forge::Forge, repository: &[u8], head: u64) -> Result<(), String> {
    let api::Answer::Checks(checks) = forge
        .domain
        .inspect(&forge.config, repository, &api::Read::Checks { commit: head })
        .map_err(|why| format!("landing CI statuses: {why:?}"))?
    else {
        return Err(String::from("CI status answer"));
    };
    if checks.is_empty() && checks.iter().all(|check| check.status.state == api::Check::Passed) {
        return Err(format!(
            "nothing lands on a default branch without green CI: repository {repository:?}, head {head}, checks {checks:?}"
        ));
    }

    Ok(())
}
