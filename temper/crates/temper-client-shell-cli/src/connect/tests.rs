use super::*;
use crate::tests::fixtures::{
    Frame, TOKEN_BYTES,
    box_session::{BoxFiles, LINK_SECRET, ME, MINT, Script},
    charter::Case,
};
use jig_client_protocol_wire as w;
use skein_lib::{FixedStart, Wall};
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::PathBuf,
};
use temper_shell::box_connect::{Publisher, Reason};

const PARTY: u64 = 7;
const OLD_BEARER: [u8; 40] = [b'B'; 40];
const VERSION: &str = "9.9.9";
const COMMIT: &str = "abc123";
const EXPIRY: &str = "1970-01-02T00:00:00Z";
const KEPT: &[u8] = b"setup must not decode or replay this fixture store";

struct Fixture {
    files: BoxFiles,
    publication: Publisher,
    environment: Vec<EnvironmentEntry>,
    home: PathBuf,
    ctl: PathBuf,
    skill: PathBuf,
    clock: Clock,
}

impl Fixture {
    fn live() -> Self {
        let (files, publication, lease) = BoxFiles::live_at("selected\nBox");
        let home = files.data().parent().expect("fixture root").join("home");
        fs::create_dir(&home).expect("fixture home");
        let state = files.data().parent().expect("fixture root").join("state $Box's");
        let environment: Vec<_> = [
            (b"HOME".as_slice().into(), home.as_os_str().as_bytes().into()),
            (b"XDG_STATE_HOME".as_slice().into(), state.as_os_str().as_bytes().into()),
        ]
        .into();
        let binding = Binding::new(lease.data(), lease.deployment()).expect("fixture binding");
        let ctl = binding.path(&environment).expect("fixture ctl path");
        let skill = home.join(".claude/skills/temper/SKILL.md");
        let clock = Clock::fixed(&FixedStart { wall: Wall::EPOCH, seed: 1 });
        Self { files, publication, environment, home, ctl, skill, clock }
    }

    fn setup(&self) -> Setup<'_> {
        Setup {
            program: Program::Claude,
            data: self.files.data(),
            replace_skill: false,
            environment: &self.environment,
            version: VERSION,
            commit: COMMIT,
            clock: &self.clock,
        }
    }

    fn saved(&self) -> Option<Authorization> {
        BoundDirectory::classify(&self.ctl, temper_shell::directories::state_home(&self.environment))
            .expect("checked ctl directory")
            .expect("Box directory")
            .authorization()
            .expect("checked authorization")
    }

    fn seed(&self) {
        let lease = Lease::open(self.files.data()).expect("fixture lease");
        let binding = Binding::new(lease.data(), lease.deployment()).expect("fixture binding");
        let bound = BoundDirectory::setup(binding, &self.environment, &self.clock).expect("fixture ctl directory");
        bound
            .publish_authorization(&Authorization { party: PARTY, bearer: Some(Secret::new(Box::new(OLD_BEARER))) })
            .expect("seed synthetic authorization");
    }

    fn assert_bearer(&self, bytes: &[u8]) {
        let auth = self.saved().expect("durable authorization");
        assert_eq!(auth.party, PARTY);
        assert!(auth.bearer.as_ref().is_some_and(|bearer| bearer.expose() == bytes), "unexpected bearer");
    }

    fn assert_locked(&self) {
        let file = fs::File::open(&self.ctl).expect("open fixture lock");
        assert_eq!(
            rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive),
            Err(rustix::io::Errno::WOULDBLOCK)
        );
    }

    fn disk(&self) -> Case {
        let mut disk = Case::destination();
        disk.seed_directory(self.home.as_os_str().as_bytes());
        disk
    }

    fn checked_install(&self, skill: BoundInstall, disk: Case) -> Result<Box<[u8]>, String> {
        self.assert_locked();
        self.assert_bearer(TOKEN_BYTES);
        assert_eq!(skill.path(), self.skill);
        let disk = skill.install_scripted(disk)?;
        let path = self.skill.as_os_str().as_bytes();
        assert_eq!(disk.published, [path]);
        let bytes = disk.tree.get(path).expect("checked skill was written");
        let key = self.ctl.file_name().and_then(|leaf| leaf.to_str()).expect("binding key");
        assert!(temper_docs::skill::is_bound_to(bytes, key));
        let text = std::str::from_utf8(bytes).expect("skill text");
        assert!(text.contains("temper ctl \"$DIR\" me </dev/null"));
        assert_safe(text);
        Ok(bytes.as_slice().into())
    }
}

fn script<'a>() -> Script<'a> {
    let mut script = Script::new(Frame::act(&[b"help"]));
    script.at_time(FixedStart::NOW);
    script.name(b"name\n\x1b[2J");
    script
}

fn drive(lease: &Lease, deadline: Time, attempt: Attempt<'_>, script: &mut Script<'_>) -> Result<Verified, Error> {
    assert_eq!(deadline, FixedStart::NOW.saturating_add(limits::DEADLINE));
    match attempt {
        Attempt::Verify(bearer, party) => {
            let answer = crate::box_session::verify_with(lease, deadline, bearer, party, script).map(Verified::Saved);
            script.frame.refuse_token = false;
            answer
        }
        Attempt::Exchange(party) => crate::box_session::exchange(lease, deadline, party, script).map(Verified::New),
    }
}

fn assert_safe(text: &str) {
    for secret in [TOKEN_BYTES, LINK_SECRET.as_slice(), OLD_BEARER.as_slice()] {
        let clear = std::str::from_utf8(secret).expect("synthetic secret");
        assert!(!text.contains(clear), "fixture secret in setup output");
    }
    assert!(!text.contains("secret="), "link in setup output");
    assert!(!text.contains('\x1b'), "unescaped terminal control");
}

#[test]
fn setup_mints_verifies_keeps_and_installs_then_reuses_the_same_sign_in() {
    let fixture = Fixture::live();
    let mut first = script();
    let mut installed = None;
    let report = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| {
                fixture.assert_locked();
                assert!(fixture.saved().is_none());
                drive(lease, deadline, attempt, &mut first)
            },
            |skill| {
                installed = Some(fixture.checked_install(skill, fixture.disk())?);
                Ok(())
            },
        )
        .expect("setup completes");
    assert_eq!(first.routes(), [MINT, ME]);
    assert_safe(&report);
    assert!(report.lines().next().expect("Box line").contains("selected\\nBox"));
    let canonical = fixture.files.data().canonicalize().expect("canonical Box path");
    assert_eq!(
        report,
        format!(
            "Box: {}\nAddress: 127.0.0.1:4000\nParty: 7 · \"name\\n\\u{{1b}}[2J\"\nRole: deployment owner\nExpires: {EXPIRY} if unused; each use renews it\nctl directory: {}\nSkill: {}\nIn Claude Code, try: “Use Temper to show my open work.”\n",
            shown(&canonical),
            shown(&fixture.ctl),
            shown(&fixture.skill),
        )
    );
    let installed = installed.expect("skill installed");
    fs::create_dir_all(fixture.skill.parent().expect("skill folder")).expect("fixture skill folder");
    fs::write(&fixture.skill, &installed).expect("reflect scripted publication for next preflight");
    let mut disk = fixture.disk();
    disk.seed_file(fixture.skill.as_os_str().as_bytes(), &installed);
    let kept = fixture.ctl.join("box-store");
    let mut file = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&kept).expect("fixture store");
    std::io::Write::write_all(&mut file, KEPT).expect("fixture kept data");
    let mut rerun = script();
    let repeated = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| drive(lease, deadline, attempt, &mut rerun),
            |skill| fixture.checked_install(skill, disk).map(drop),
        )
        .expect("rerun reuses live sign-in");
    assert_eq!(repeated, report, "same sign-in and expiry");
    assert_eq!(rerun.routes(), [ME]);
    assert_eq!(fs::read(kept).expect("kept store still there"), KEPT);
}

#[test]
fn setup_renews_a_signed_out_bearer_only_for_the_bound_party() {
    for party in [PARTY, PARTY + 1] {
        let fixture = Fixture::live();
        fixture.seed();
        let mut script = script();
        script.frame.refuse_token = true;
        script.exchange_party(party);
        let result = fixture.setup().connect(
            |lease, deadline, attempt| drive(lease, deadline, attempt, &mut script),
            |skill| {
                assert_eq!(party, PARTY, "a different party must not install");
                fixture.checked_install(skill, fixture.disk()).map(drop)
            },
        );
        if party == PARTY {
            assert!(result.is_ok(), "{result:?}");
            assert_eq!(script.routes(), [ME, MINT, ME]);
            fixture.assert_bearer(TOKEN_BYTES);
        } else {
            let why = result.expect_err("cannot switch party");
            assert!(why.contains("different party"), "{why}");
            assert_safe(&why);
            assert_eq!(script.routes(), [ME, MINT]);
            fixture.assert_bearer(&OLD_BEARER);
        }
    }
}

#[test]
fn setup_does_not_replace_a_bearer_on_a_wrong_role() {
    let fixture = Fixture::live();
    fixture.seed();
    let mut script = script();
    script.owner(w::PartyKind::Person, Some(w::HeldRole::Maintainer));
    let why = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| drive(lease, deadline, attempt, &mut script),
            |_| panic!("a wrong role must not install"),
        )
        .expect_err("wrong role refused");
    assert!(why.contains("deployment owner access"), "{why}");
    assert_safe(&why);
    assert_eq!(script.routes(), [ME]);
    fixture.assert_bearer(&OLD_BEARER);
}

#[test]
fn setup_rechecks_lease_after_owner_verification_and_before_publication() {
    let fixture = Fixture::live();
    let mut script = script();
    let mut successor = None;
    let why = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| {
                let answer = drive(lease, deadline, attempt, &mut script)?;
                successor = Some(fixture.files.publish());
                Ok(answer)
            },
            |_| panic!("a changed lease must not install"),
        )
        .expect_err("stale verified lease refused");
    assert!(why.contains("no longer live"), "{why}");
    assert_eq!(script.routes(), [MINT, ME]);
    assert!(fixture.saved().is_none(), "never make authorization callable on the changed lease");
    assert!(successor.is_some());
}

#[test]
fn setup_with_an_authorization_write_failure_never_installs() {
    let fixture = Fixture::live();
    let mut script = script();
    let blocked = fixture.ctl.join("box-authorization");
    let why = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| {
                let answer = drive(lease, deadline, attempt, &mut script)?;
                fs::create_dir(&blocked).expect("block the authorization writer");
                Ok(answer)
            },
            |_| panic!("authorization was not durable, must not install"),
        )
        .expect_err("authorization write refused");
    assert!(why.contains("could not make the Box ctl authorization durable"), "{why}");
    assert_eq!(script.routes(), [MINT, ME]);
    fs::remove_dir(blocked).expect("remove test obstruction");
    assert!(fixture.saved().is_none());
}

#[test]
fn an_install_failure_preserves_durable_authorization_for_the_rerun() {
    let fixture = Fixture::live();
    let mut script_first = script();
    let mut disk = fixture.disk();
    disk.fail_skill_rename = true;
    let why = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| drive(lease, deadline, attempt, &mut script_first),
            |skill| fixture.checked_install(skill, disk).map(drop),
        )
        .expect_err("skill rename failure");
    assert!(why.contains("ctl is signed in, but setup did not finish"), "{why}");
    assert!(why.contains("rerun the same command to finish skill installation"), "{why}");
    assert_safe(&why);
    fixture.assert_bearer(TOKEN_BYTES);
    assert_eq!(script_first.routes(), [MINT, ME]);
    let mut rerun = script();
    fixture
        .setup()
        .connect(
            |lease, deadline, attempt| drive(lease, deadline, attempt, &mut rerun),
            |skill| fixture.checked_install(skill, fixture.disk()).map(drop),
        )
        .expect("rerun finishes installation");
    assert_eq!(rerun.routes(), [ME]);
}

#[test]
fn setup_does_not_report_success_when_the_lease_changes_during_installation() {
    let fixture = Fixture::live();
    let mut script = script();
    let mut successor = None;
    let why = fixture
        .setup()
        .connect(
            |lease, deadline, attempt| drive(lease, deadline, attempt, &mut script),
            |skill| {
                fixture.checked_install(skill, fixture.disk())?;
                successor = Some(fixture.files.publish());
                Ok(())
            },
        )
        .expect_err("final lease check refuses success");
    assert!(why.contains("no longer live"), "{why}");
    assert!(why.contains("ctl is signed in"), "{why}");
    assert!(successor.is_some());
}

#[test]
fn setup_checks_skill_conflicts_before_creating_a_binding_or_signing_in() {
    let fixture = Fixture::live();
    let edited = b"edited skill\n";
    fs::create_dir_all(fixture.skill.parent().expect("skill folder")).expect("fixture skill folder");
    fs::write(&fixture.skill, edited).expect("existing skill");
    let why = fixture
        .setup()
        .connect(
            |_, _, _| panic!("skill conflict must precede network"),
            |_| panic!("skill conflict must preclude install"),
        )
        .expect_err("existing skill conflicts");
    assert!(why.contains("--replace-skill replaces this program's one Temper skill"), "{why}");
    assert!(!fixture.ctl.exists());
    assert_eq!(fs::read(fixture.skill).expect("edited skill remains"), edited);
}

#[test]
fn setup_reports_absence_and_live_refusal_with_different_next_steps() {
    let fixture = Fixture::live();
    let denied = Publisher::ineligible(fixture.files.data(), Reason::PublicOrigin).expect("live refusal");
    let check = || {
        fixture
            .setup()
            .connect(|_, _, _| panic!("no eligible Box"), |_| panic!("no eligible Box"))
            .expect_err("setup refused without a lease")
    };
    let refused = check();
    assert!(refused.contains("has a public origin; use ordinary ctl sign-in"), "{refused}");
    drop(denied);
    let absent = check();
    assert!(
        absent.starts_with(&format!(
            "No live Box handoff at {}. If your Box is stopped, start it with temper box, then try again.",
            shown(fixture.files.data())
        )),
        "{absent}"
    );
    assert!(!fixture.ctl.exists());
    fixture.publication.withdraw().expect("superseded fixture publisher");
}
