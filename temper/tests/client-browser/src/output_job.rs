//! A close job on the browser tier's box (temper/docs/design/client/web/testing.md, 6, story 19).
use crate::{Tier, WITHIN, configuration, scripted, temper};
use serde_json::json;
use skein_fake_peers::forge::Peer;
use skein_fake_person_browser::{Command, Script, Stdin, Step};
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    os::{
        fd::{AsRawFd, IntoRawFd},
        unix::fs::{PermissionsExt, symlink},
    },
    path::Path,
};

const GOAL_WORDS: &str = "Close the output fixture's goal";
const PROJECT: &str = "Hook-output";
const OWNER: &str = "work";
const REPOSITORY: &str = "output";
const LANDING: &str = "main";
const FORGE: &str = "1";
const HOOK_PATH: &str = ".temper/hooks/close";
const RELEASE: &str = "read-output";
const ADMIN: &str = "output-forge-admin";
// The digest of the empty task-list page (client/ctl/tools-waiting.md, 1).
const NO_LIVE_DELEGATES: &str = "832c124041f0d04e";

// A fresh project has no other tasks: the goal, its closer, its close-step change, then its job.
const GOAL: &str = "1";
const CHANGE: &str = "3";
pub const JOB: &str = "4";
pub const LAST_LINE: u8 = 20;

impl Tier {
    /// A stock goal that waits without delegates, and a loopback forge whose main holds the close hook.
    #[must_use]
    pub fn output_job() -> (Self, Peer, SocketAddr) {
        let tier = Self::demo("job-output");
        let root = tier.scratch.path();
        scripted::write(
            root,
            &json!({"cued":[{"cue":format!("## Task\n\n{GOAL_WORDS}"),"turns":[
                {"lines":[{"call":"wait","arguments":{}}],"finish":"tool_calls","tokens":2}
            ]}]}),
        );
        install_git(root);
        let [listener] = temper_box_kit::reserve_listeners(&[]);
        let address = listener.local_addr().expect("loopback forge address");
        let peer = forge(root, listener, address);
        (tier, peer, address)
    }

    /// Sign in as owner, adopt the repository with its fixture git, and start the goal.
    #[must_use]
    pub fn ctl_output_job(&self, address: SocketAddr) -> Script {
        let token = self.scratch.path().join(ADMIN);
        let git = self.scratch.path().join("checkout-git");
        let mut steps = Vec::from(self.ctl(&["project", "make", PROJECT, "--key", "output-project"]));
        steps.extend(self.ctl(&[
            "forge",
            "connect",
            "forgejo-admin",
            token.to_str().expect("admin file path"),
            "--api",
            &address.to_string(),
            "--git",
            &format!("http://{address}"),
            "--git-program",
            git.to_str().expect("fixture git path"),
            "--key",
            "output-forge",
        ]));
        // The repository and its hook are already on the forge; adopt rather than create it.
        steps.extend(self.ctl(&["forge", "list", "--until", &format!("connected:{FORGE}")]));
        steps.extend(self.ctl(&[
            "repository",
            "adopt",
            "--project",
            PROJECT,
            "--forge",
            FORGE,
            "--owner",
            OWNER,
            "--name",
            REPOSITORY,
            "--landing",
            LANDING,
            "--key",
            "output-home",
        ]));
        steps.extend(self.ctl(&[
            "work",
            "start",
            "--project",
            PROJECT,
            "--way",
            "goal",
            "--as-allowed",
            "--model",
            "demo",
            "--key",
            "output-goal",
            GOAL_WORDS,
        ]));
        // Wait for the close change to have a job before opening the job's URL.
        steps.extend(self.ctl(&[
            "task",
            "list",
            "--project",
            PROJECT,
            "--parent",
            CHANGE,
            "--since",
            NO_LIVE_DELEGATES,
        ]));
        steps.extend(self.ctl(&["task", "show", JOB, "--until", "phase:running"]));
        self.ctl_face(steps)
    }

    /// Wait for the closer to report after the hook settles no files.
    #[must_use]
    pub fn wait_for_output_goal(&self) -> [Step; 2] {
        self.ctl(&["task", "show", GOAL, "--until", "ended"])
    }

    /// Let the hook print the next group, starting at `first`, once the reader is ready.
    #[must_use]
    pub fn release_output_from(&self, first: u8) -> [Step; 2] {
        [
            Step::Run(Command {
                program: "/bin/sh".into(),
                args: vec![
                    "-c".into(),
                    ": > \"$1\"".into(),
                    "release-close-hook".into(),
                    self.scratch.path().join(format!("{RELEASE}-{first}")).into(),
                ],
                env: vec![],
                stdin: Stdin::Closed,
                opens: None,
                within: WITHIN,
            }),
            Step::Exited { code: 0, within: WITHIN },
        ]
    }
}

fn install_git(root: &Path) {
    let fake = root.join("fake");
    fs::create_dir(&fake).expect("fake git directory");
    symlink(temper(), fake.join("git")).expect("the box's fake git");
    let wrapper = root.join("checkout-git");
    fs::write(&wrapper, include_bytes!("output_job/checkout-git.sh")).expect("fixture git");
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).expect("executable fixture git");
}

fn forge(root: &Path, listener: TcpListener, address: SocketAddr) -> Peer {
    let release = root.join(RELEASE);
    let release = release.to_str().expect("release path").replace('\'', "'\\''");
    let hook = include_str!("output_job/close.sh").replace("@release@", &release);
    let document = json!({
        "listen":{"socket":address}, "admin_token":root.join(ADMIN), "owner":OWNER,
        "repositories":[{"name":REPOSITORY,"landing":LANDING,"ci":null,"tree":[
            {"path":"README.md","content":"# Hook output\n"},
            {"path":HOOK_PATH,"content":hook}
        ]}]
    });
    let bytes = serde_json::to_vec(&document).expect("forge document");
    let document = temper_fake::forge::Document::decode(&bytes).expect("admitted forge document");
    // Disposable fake admin admitted by this peer alone.
    let token = [b'7'; 40];
    configuration::private(&root.join(ADMIN), &token);
    let (mut peer, _) = temper_fake::forge::peer(&document, &token, 19).expect("output forge");
    peer.adopt_listener(skein_io::kernel::Fd::new(listener.as_raw_fd()), address).expect("held forge listener");
    let _ = listener.into_raw_fd();
    peer
}
