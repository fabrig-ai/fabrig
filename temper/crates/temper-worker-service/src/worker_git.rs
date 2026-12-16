//! Git's records at the worker layer, with identity values below the root.
use crate::{settings, worker_settings::Limits};
use alloc::boxed::Box;
use jig_protocol_config::{Path, Problems, Segment, What};
use skein_io::kernel;
use skein_lib::{Queue, Writer};
use temper_worker_domain_checkout::git;
use temper_worker_protocol_git as component;

#[derive(Debug)]
pub(crate) struct Git {
    pub component: component::Component,
    pub out: component::Outputs,
    pub started: bool,
    pub ready: bool,
    pub refused: Option<Problems>,
}
impl Git {
    pub fn new(
        worker: &settings::Worker,
        own: &Limits,
        path: &[u8],
        root: kernel::Fd,
        seed: u64,
    ) -> Result<Self, Problems> {
        let mut home = Writer::new(path.len().checked_add(5).ok_or(problem(b"git", What::Bound))?);
        home.put(path).expect("home path");
        home.put(b"/home").expect("home suffix");
        let component = match component::Component::new(
            &crate::worker_settings::git_component(own.git_component),
            &crate::worker_settings::checkout(own.checkout),
            component::Settings {
                git: worker.git.clone(),
                cp: worker.cp.clone(),
                home: home.finish(),
                root,
                prefix: crate::tokens::git(0).ok_or(problem(b"git", What::Bound))?,
                serial: seed,
                largest_read: worker.jig.limits.as_ref().expect("checked worker limits").io.intake,
                largest_room: worker.jig.limits.as_ref().expect("checked worker limits").io.output,
            },
        ) {
            Ok(component) => component,
            Err(why) => return Err(unfit(why)),
        };
        Ok(Self {
            component,
            out: component::Outputs {
                events: Queue::uncapped(),
                io: Queue::uncapped(),
                kernel: Queue::with_capacity(component::KERNEL_SUBMISSIONS),
            },
            started: false,
            ready: false,
            refused: None,
        })
    }
}
pub(crate) fn problem(member: &[u8], what: What) -> Problems {
    let mut problems = Problems::empty();
    problems.push(Path::root().member(b"application").member(b"workers").child(Segment::Index(0)).member(member), what);
    problems
}
fn unfit(unfit: component::Unfit) -> Problems {
    let name: &[u8] = match unfit {
        component::Unfit::Operations => b"operations",
        component::Unfit::StdoutBytes => b"stdout_bytes",
        component::Unfit::StderrBytes => b"stderr_bytes",
        component::Unfit::ReadBytes => b"read_bytes",
        component::Unfit::SweepEntries => b"sweep_entries",
        component::Unfit::SweepBytes => b"sweep_bytes",
        component::Unfit::Memory => b"memory_bytes",
    };
    let mut problems = Problems::empty();
    problems.push(Path::root().member(b"limits").member(b"git_component").member(name), What::Bound);
    problems
}
#[must_use]
pub(crate) fn identity(op: &git::Op) -> Option<u32> {
    match op {
        git::Op::Base { operation, .. } => {
            let (identity, _) = operation.identity_and_account()?;
            Some(identity)
        }
        git::Op::Documents { operation, .. } => operation.identity(),
        git::Op::Store { identity, .. }
        | git::Op::CheckOut { identity, .. }
        | git::Op::Contents { identity, .. }
        | git::Op::Merge { identity, .. }
        | git::Op::Replay { identity, .. }
        | git::Op::Fetch { identity, .. }
        | git::Op::Counts { identity, .. }
        | git::Op::Create { identity, .. }
        | git::Op::ProjectHead { identity, .. }
        | git::Op::WriteFiles { identity, .. }
        | git::Op::Commit { identity, .. }
        | git::Op::Push { identity, .. }
        | git::Op::PushLeased { identity, .. } => Some(*identity),
        git::Op::ChatFiles { .. }
        | git::Op::Reds { .. }
        | git::Op::Reset { .. }
        | git::Op::Pack { .. }
        | git::Op::Point { .. }
        | git::Op::Clone { .. }
        | git::Op::CopyBase { .. }
        | git::Op::Keep { .. }
        | git::Op::Make { .. }
        | git::Op::Look { .. }
        | git::Op::DiffPaths { .. }
        | git::Op::Tracked { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::FinishHook { .. }
        | git::Op::Brings { .. }
        | git::Op::IsAncestor { .. } => None,
    }
}
/// Select only this operation's credential below the root (protocol/channel.md, 6).
#[expect(clippy::result_large_err, reason = "bounded git diagnostics stay inline")]
pub(crate) fn pick(
    value: Option<&crate::identities::Value>,
    op: &git::Op,
) -> Result<Option<component::Identity>, git::Done> {
    use crate::identities::Value;
    let Some(value) = value else { return Ok(None) };
    let (login, name, email, entries) = match value {
        Value::Forgejo(identity) => return Ok(Some(identity.clone())),
        Value::GitHub { login, name, email, entries } => (login, name, email, entries),
    };
    let (repository_name, account) = match op {
        git::Op::Base { operation, .. } => {
            let Some((_, account)) = operation.identity_and_account() else { return Ok(None) };
            (b"this repository".as_slice(), account)
        }
        git::Op::Documents { at, operation } => match operation.as_ref() {
            temper_worker_domain_checkout::documents::Operation::Prepare { account, .. }
            | temper_worker_domain_checkout::documents::Operation::Push { account, .. }
            | temper_worker_domain_checkout::documents::Operation::Tip { account, .. } => (at.name.as_ref(), *account),
            temper_worker_domain_checkout::documents::Operation::Commit { .. } => {
                return Ok(Some(component::Identity {
                    token: skein_lib::Secret::new(Box::default()),
                    login: login.clone(),
                    name: name.clone(),
                    email: email.clone(),
                }));
            }
            temper_worker_domain_checkout::documents::Operation::Empty
            | temper_worker_domain_checkout::documents::Operation::Scan => return Ok(None),
        },
        git::Op::Store { remote, account, .. } => (remote.as_ref(), *account),
        git::Op::CheckOut { at, account, .. }
        | git::Op::Contents { at, account, .. }
        | git::Op::ProjectHead { at, account, .. }
        | git::Op::WriteFiles { at, account, .. }
        | git::Op::Merge { at, account, .. }
        | git::Op::Replay { at, account, .. }
        | git::Op::Fetch { at, account, .. }
        | git::Op::Counts { at, account, .. }
        | git::Op::Create { at, account, .. }
        | git::Op::Push { at, account, .. }
        | git::Op::PushLeased { at, account, .. } => (at.repository.as_ref(), *account),
        git::Op::Commit { at, snapshot: Some(snapshot), .. } => (at.repository.as_ref(), snapshot.account),
        git::Op::Commit { snapshot: None, .. } => {
            return Ok(Some(component::Identity {
                token: skein_lib::Secret::new(Box::default()),
                login: login.clone(),
                name: name.clone(),
                email: email.clone(),
            }));
        }
        git::Op::ChatFiles { .. }
        | git::Op::Reds { .. }
        | git::Op::Reset { .. }
        | git::Op::Pack { .. }
        | git::Op::Point { .. }
        | git::Op::Clone { .. }
        | git::Op::CopyBase { .. }
        | git::Op::Keep { .. }
        | git::Op::Make { .. }
        | git::Op::Look { .. }
        | git::Op::DiffPaths { .. }
        | git::Op::Tracked { .. }
        | git::Op::Message { .. }
        | git::Op::CommitMessages { .. }
        | git::Op::FinishHook { .. }
        | git::Op::Brings { .. }
        | git::Op::IsAncestor { .. } => {
            return Ok(None);
        }
    };
    for entry in entries {
        if Some(entry.account) == account {
            return Ok(Some(component::Identity {
                token: entry.token.clone(),
                login: login.clone(),
                name: name.clone(),
                email: email.clone(),
            }));
        }
    }
    let prefix = b"temper's App is not installed on the account owning ";
    let mut output = Writer::new(prefix.len().checked_add(repository_name.len()).expect("bounded repository name"));
    output.put(prefix).expect("measured diagnostic");
    output.put(repository_name).expect("measured diagnostic");
    Err(git::Done::FailedWithOutput {
        fault: git::Fault::Refused,
        diagnostic: git::PushDiagnostic::new(&output.finish(), 0),
    })
}
impl crate::Worker {
    pub(crate) fn git_drain(&mut self) {
        for _ in 0..self.git.out.events.len() {
            match self.git.out.events.pop().expect("git events") {
                component::Event::Started => {
                    self.note_copies();
                    self.root.restore_workspaces(self.git.component.take_kept());
                    self.root.restore_bases(self.git.component.take_bases(), self.git.component.copies());
                    self.start_run_files();
                }
                component::Event::Unusable { .. } => self.git.refused = Some(problem(b"git", What::Form)),
                component::Event::Unswept { path, error } => {
                    self.notes().push(crate::worker_alone::Note::Unswept { path, error });
                }
                component::Event::Done { owner, done } => {
                    if self.aborted.is_none() {
                        self.events.push(temper_worker_domain::Event::Done { owner, done });
                    }
                }
            }
        }
        for _ in 0..self.git.out.io.len() {
            self.io.push(self.git.out.io.pop().expect("git io"));
        }
        for _ in 0..self.git.out.kernel.len() {
            self.submitted.push(self.git.out.kernel.pop().expect("git kernel"));
        }
    }
    /// Report the settled startup probe once (temper/docs/design/protocol/git-bases.md, 4).
    fn note_copies(&mut self) {
        use crate::worker_alone::Note;
        use temper_worker_domain_checkout::bases::Copies;
        let note = match self.git.component.copies() {
            Copies::Clone => Note::CopiesByClone,
            Copies::Bytes => Note::CopiesByBytes {
                why: Box::from(self.git.component.copies_why().expect("the bytes result names its reason")),
            },
        };
        self.notes().push(note);
    }

    pub(crate) fn git_request(&mut self, request: component::Request) {
        self.git.component.down(self.env.now, request, &mut self.git.out);
        self.git_drain();
    }
}
