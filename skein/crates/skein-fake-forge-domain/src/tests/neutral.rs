//! Drive the typed boundary and its shared raw timers.

mod contents;

use skein_forge::api::{
    Answer, Bypass, Collaborator, Error, Excess, Op, Permission, Protection, Read, Repository, Settings, UserPermission,
};

use super::{ADMIN, ENGINE, Harness, MAIN, MAINTAINER, PERSON, REPOSITORY, STRANGER, calm, names, setup};
use crate::api as raw;
use crate::{Config, neutral};
use neutral::{Bounds, Event, Face, Request};
use skein_lib::bytes::copy_of;
use skein_lib::{Duration, Queue, ReplyTo, Time, Token};

pub(crate) const FACE: Face = Face { forge: 11, bounds: Bounds { rows: 3, answer_bytes: 4096, signatures: false } };
pub(crate) const ADDRESS: Repository = Repository { forge: FACE.forge, repository: 2 };
const LOCATOR: Repository = Repository { forge: FACE.forge, repository: 0 };

impl Harness {
    fn send_neutral(
        &mut self,
        face: &Face,
        repository: Repository,
        user: u64,
        op: Op,
        out: &mut Queue<Request>,
    ) -> Token {
        self.calls = self.calls.checked_add(1).expect("few calls");
        let token = Token::new(self.calls);
        let event = Event::Call { reply_to: ReplyTo::new(token), user, repository, op };
        neutral::step(&mut self.domain, &self.env, face, event, out);
        token
    }

    fn fire_neutral(&mut self, out: &mut Queue<Request>) {
        neutral::fire(&mut self.domain, &self.env, out, &mut self.out);
    }

    /// Sends one neutral call with no other replies pending and waits for its terminal.
    /// Any intervening hooks go to the raw harness's hook queue.
    pub(crate) fn call_neutral(
        &mut self,
        face: &Face,
        repository: Repository,
        user: u64,
        op: Op,
    ) -> Result<Answer, Error> {
        let mut out = Queue::uncapped();
        let token = self.send_neutral(face, repository, user, op, &mut out);
        for _ in 0_u32..256 {
            if let Some(Request::Reply { to, result }) = out.pop() {
                assert_eq!(to.into_token(), token, "the answer to this call");
                assert!(out.is_empty(), "one terminal per call");
                self.domain.reclaim();
                return result;
            }
            self.env.now = self.next_fire().expect("the call's timer is armed");
            self.fire_neutral(&mut out);
            if let Some(raw) = self.out.pop() {
                match raw {
                    hook @ crate::Request::Hook { .. } => self.hooks.push(hook),
                    crate::Request::Reply { .. } => unreachable!("no raw reply pending"),
                }
            }
        }
        unreachable!("the call is answered");
    }
}

fn locate(owner: &[u8], name: &[u8]) -> Op {
    Op::Read(Read::Locate { owner: copy_of(owner), name: copy_of(name) })
}

fn settings(branch: &[u8], merge: bool, rebase: bool, squash: bool) -> Answer {
    Answer::Settings(Settings { default_branch: copy_of(branch), merge, rebase, squash })
}

#[test]
fn neutral_locate_and_settings_use_live_repository_ids() {
    let mut first = setup();
    first.id = 37;
    let mut h = Harness::with(calm(), first);
    let second_name = b"other/project";
    let second_branch = b"develop";
    let second = raw::Setup { id: 52, name: copy_of(second_name), default: copy_of(second_branch), ..setup() };
    crate::repository(&mut h.domain, &h.env.limits, second);
    crate::grant(&mut h.domain, second_name, PERSON, raw::Permission::Read);
    crate::settings(
        &mut h.domain,
        REPOSITORY,
        raw::Settings { default: copy_of(MAIN), merge: true, rebase: false, squash: true },
    );
    crate::settings(
        &mut h.domain,
        second_name,
        raw::Settings { default: copy_of(second_branch), merge: false, rebase: true, squash: false },
    );

    for (owner, name, id, expected) in [
        (b"ai".as_slice(), b"kit".as_slice(), 37, settings(MAIN, true, false, true)),
        (b"other", b"project", 52, settings(second_branch, false, true, false)),
    ] {
        let result = h.call_neutral(&FACE, LOCATOR, PERSON, locate(owner, name)).unwrap();
        let Answer::Located { repository } = result else { panic!("a located repository: {result:?}") };
        assert_eq!(repository, id);
        let addressed = Repository { repository, ..ADDRESS };
        assert_eq!(h.call_neutral(&FACE, addressed, PERSON, Op::Read(Read::Settings)), Ok(expected));
        assert_eq!(h.call_neutral(&FACE, addressed, PERSON, locate(owner, name)), Err(Error::Missing));
    }
    let wrong = Repository { forge: 12, repository: 37 };
    assert_eq!(h.call_neutral(&FACE, wrong, PERSON, Op::Read(Read::Settings)), Err(Error::Missing));
    assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)), Err(Error::Missing));

    crate::delete_repository(&mut h.domain, second_name).unwrap();
    let deleted = Repository { repository: 52, ..ADDRESS };
    assert_eq!(h.call_neutral(&FACE, deleted, PERSON, Op::Read(Read::Settings)), Err(Error::Missing));
}

#[test]
fn neutral_protection_projects_the_actor_and_signatures() {
    let rule = raw::Protection {
        branch: copy_of(MAIN),
        contexts: names(&[b"ci"]),
        approvals: 2,
        dismiss_stale: true,
        linear: true,
        code_owners: true,
        bypassing_users: Box::from([ADMIN]),
        queue: false,
    };
    let mut h = Harness::with(calm(), raw::Setup { protection: Some(rule), ..setup() });
    crate::grant(&mut h.domain, REPOSITORY, MAINTAINER, raw::Permission::Admin);
    for (actor, bypass, signatures) in [(ADMIN, Bypass::Always, true), (MAINTAINER, Bypass::Never, false)] {
        let face = Face { bounds: Bounds { signatures, ..FACE.bounds }, ..FACE };
        let read = Op::Read(Read::Protection { branch: copy_of(MAIN) });
        let expected = Protection {
            branch: copy_of(MAIN),
            contexts: names(&[b"ci"]),
            approvals: 2,
            dismiss_stale: true,
            linear: true,
            code_owners: true,
            queue: false,
            signatures,
            bypass,
        };
        assert_eq!(h.call_neutral(&face, ADDRESS, actor, read), Ok(Answer::Protection(Some(expected))));
    }
    let absent = Op::Read(Read::Protection { branch: copy_of(b"absent") });
    assert_eq!(h.call_neutral(&FACE, ADDRESS, ADMIN, absent.clone()), Ok(Answer::Protection(None)));
    assert_eq!(h.call_neutral(&FACE, ADDRESS, ENGINE, absent), Err(Error::Forbidden));
}

#[test]
fn neutral_collaborator_pages_and_permission_keep_the_raw_grants() {
    let mut h = Harness::new(calm());
    let collaborator = |user, permission| Collaborator { user, permission };
    let first: Box<[Collaborator]> = Box::from([
        collaborator(ENGINE, Permission::Write),
        collaborator(PERSON, Permission::Read),
        collaborator(super::CI, Permission::Write),
    ]);
    let second = Box::from([collaborator(ADMIN, Permission::Admin), collaborator(MAINTAINER, Permission::Write)]);
    for (page, collaborators, more) in [(1, first, true), (2, second, false), (3, Box::new([]), false)] {
        let read = Op::Read(Read::Collaborators { page });
        assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, read), Ok(Answer::Collaborators { collaborators, more }));
    }
    for (user, permission) in [(ADMIN, Permission::Admin), (STRANGER, Permission::None)] {
        let read = Op::Read(Read::Permission { user });
        let expected = Answer::Permission(UserPermission { user, login: Box::new([]), permission });
        assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, read), Ok(expected));
    }
}

#[test]
fn neutral_full_slab_and_webhooks_keep_raw_and_neutral_terminals_separate() {
    let mut config = calm();
    config.limits.calls = 2;
    config.hook_min = Duration::ZERO;
    config.hook_max = Duration::ZERO;
    let mut h = Harness::new(config);
    let mut out = Queue::uncapped();
    let first = h.send_neutral(&FACE, LOCATOR, PERSON, locate(b"ai", b"kit"), &mut out);
    // The raw caller may use the same token bits: its terminal goes to a different queue.
    let raw = crate::Event::Call {
        reply_to: ReplyTo::new(first),
        user: ENGINE,
        repository: copy_of(REPOSITORY),
        op: super::create(b"one", b"body", &[]),
    };
    crate::step(&mut h.domain, &h.env, raw, &mut h.out);
    assert!(h.out.is_empty());
    assert!(out.is_empty());
    let refused = h.send_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings), &mut out);
    assert_eq!(out.pop(), Some(Request::Reply { to: ReplyTo::new(refused), result: Err(Error::Unavailable) }));
    assert_eq!(h.domain.calls(), 2);
    h.fire_neutral(&mut out);
    let Some(crate::Request::Hook { number, change, .. }) = h.out.pop() else { panic!("forwarded raw hook") };
    assert_eq!(number, Some(1));
    assert_eq!(change, raw::Change::Issue);
    assert!(out.is_empty(), "a hook is not a neutral terminal");

    h.env.now = Time::ZERO.saturating_add(Duration::from_secs(1));
    while h.domain.is_due(h.env.now) {
        h.fire_neutral(&mut out);
    }
    assert_eq!(
        out.pop(),
        Some(Request::Reply {
            to: ReplyTo::new(first),
            result: Ok(Answer::Located { repository: ADDRESS.repository })
        })
    );
    assert_eq!(
        h.out.pop(),
        Some(crate::Request::Reply { to: ReplyTo::new(first), result: Ok(raw::Answer::Created(1)) })
    );
    assert!(out.is_empty() && h.out.is_empty(), "one terminal on each call's face");
    h.domain.reclaim();
    assert_eq!(h.domain.calls(), 0);
}

#[test]
fn neutral_fire_drives_a_late_write_without_a_second_terminal() {
    let span = Duration::from_secs(3);
    let mut h = Harness::new(Config { landing: 1000, land_min: span, land_max: span, ..calm() });
    let mut out = Queue::uncapped();
    assert_eq!(h.call(ENGINE, super::create(b"late", b"body", &[])), Err(raw::Error::Timeout));
    let read = raw::Read::Item { number: 1, after: 0, since: None };
    assert_eq!(h.inspect(&read), Err(raw::Error::Missing(raw::What::Item)), "not made at the reply");
    h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)).unwrap();
    h.env.now = h.env.now.saturating_add(span);
    while h.domain.is_due(h.env.now) {
        h.fire_neutral(&mut out);
    }
    let raw::Answer::Item { item, .. } = h.inspect(&read).expect("the delayed write landed") else {
        panic!("the delayed write made an item");
    };
    assert_eq!(item.number, 1);
    assert!(out.is_empty() && h.out.is_empty(), "landing is not a terminal");
    h.domain.reclaim();
    assert_eq!(h.domain.calls(), 0);
    h.env.now = h.env.now.saturating_add(Duration::from_secs(2));
    h.fire_neutral(&mut out);
    let Some(crate::Request::Hook { number, .. }) = h.out.pop() else { panic!("landed write's hook") };
    assert_eq!(number, Some(1));
    assert!(out.is_empty());
}

#[test]
fn neutral_rate_reset_is_relative_to_delivery_on_the_forge_clock() {
    let window = Duration::from_secs(10);
    let mut h = Harness::new(Config {
        rate_limit: 1,
        rate_window: window,
        skew: crate::Skew::Ahead(Duration::from_secs(20)),
        ..calm()
    });
    // Restoring into a new world keeps the forge's timestamp floor, not its rate window.
    h.wait(Duration::from_secs(60));
    h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)).unwrap();
    let image = h.domain.image().unwrap();
    h.domain = crate::Domain::from_image(&h.env.limits, &image).unwrap();
    h.env.now = Time::ZERO;
    h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)).unwrap();
    let after = Duration::from_secs(8);
    assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)), Err(Error::RateLimited { after }));
}

#[test]
fn neutral_read_faults_and_refusals_translate_at_the_step() {
    let mut h = Harness::new(calm());
    assert_eq!(h.call_neutral(&FACE, LOCATOR, PERSON, locate(b"ai", b"absent")), Err(Error::Missing));
    assert_eq!(h.call_neutral(&FACE, LOCATOR, STRANGER, locate(b"ai", b"kit")), Err(Error::Forbidden));
    assert_eq!(
        h.call_neutral(&FACE, LOCATOR, PERSON, locate(b"long-owner", b"long-repository")),
        Err(Error::TooLarge(Excess::unnamed()))
    );
    h.env.limits.unavailable = 1000;
    assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)), Err(Error::Unavailable));
    h.env.limits.unavailable = 0;
    h.env.limits.timeouts = 1000;
    h.env.limits.late = 1000;
    let before = h.env.now;
    assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Settings)), Err(Error::Timeout));
    assert_eq!(h.env.now, before.saturating_add(h.env.limits.late_min), "waited for the drawn late latency");
}
