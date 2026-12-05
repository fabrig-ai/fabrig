//! Admission at the standalone forge's store profile (temper/docs/design/protocol/setup/playground.md, 9).
use super::{forge, forge_document};
use skein_fake_forge_domain::{
    self as domain,
    api::{Answer, Created, Error, Git, Op, Permission, Pushed, Write},
};
use skein_fake_peers::forge::Forge;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};

const REPOSITORY: &[u8] = b"fake/widget";
const MAIN: &[u8] = b"main";

fn seeded() -> Forge {
    let (mut fake, _) = forge::Document::decode(&serde_json::to_vec(&forge_document()).unwrap()).unwrap().seed(23);
    domain::grant(&mut fake.domain, REPOSITORY, forge::OWNER, Permission::Write);
    fake
}

fn call(fake: &mut Forge, op: Op) -> Result<Answer, Error> {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: fake.config.clone() };
    let mut out = Queue::uncapped();
    domain::step(
        &mut fake.domain,
        &env,
        domain::Event::Call {
            reply_to: ReplyTo::new(Token::new(1)),
            user: forge::OWNER,
            repository: REPOSITORY.into(),
            op,
        },
        &mut out,
    );
    domain::fire(&mut fake.domain, &env, &mut out);
    let domain::Request::Reply { result, .. } = out.pop().expect("zero-latency answer") else { panic!("no hook") };
    assert!(out.is_empty());
    fake.domain.reclaim();
    result
}

#[test]
fn branches_and_full_refs_each_have_room_for_sixty_four() {
    const SLOTS: u32 = 64;
    let mut fake = seeded();
    let commit = fake.domain.branch(REPOSITORY, MAIN).unwrap();
    let create = |i| Op::Git(Git::Create { branch: format!("branch-{i}").into_bytes().into_boxed_slice(), commit });
    // The landing branch occupies the first slot.
    for i in 1..SLOTS {
        assert_eq!(call(&mut fake, create(i)), Ok(Answer::Branch(Created::Created)));
    }
    assert_eq!(call(&mut fake, create(SLOTS)), Err(Error::Full));

    let push = |i| {
        Op::Git(Git::PushRef {
            reference: format!("refs/temper/doc-{i}").into_bytes().into_boxed_slice(),
            commit,
            expected: None,
        })
    };
    for i in 0..SLOTS {
        assert_eq!(call(&mut fake, push(i)), Ok(Answer::Pushed(Pushed::Pushed)));
    }
    assert_eq!(call(&mut fake, push(SLOTS)), Err(Error::Full));
    assert_eq!(fake.domain.branches(REPOSITORY).len(), SLOTS);
}

#[test]
fn issues_and_pulls_share_sixty_four_slots() {
    const SLOTS: u64 = 64;
    let mut fake = seeded();
    let commit = fake.domain.branch(REPOSITORY, MAIN).unwrap();
    for head in [b"work".as_slice(), b"next"] {
        assert_eq!(
            call(&mut fake, Op::Git(Git::Create { branch: head.into(), commit })),
            Ok(Answer::Branch(Created::Created))
        );
    }
    let issue = || {
        Op::Write(Write::CreateIssue { title: b"Issue".as_slice().into(), body: Box::new([]), labels: Box::new([]) })
    };
    let pull = |head: &[u8]| {
        Op::Write(Write::OpenPull {
            title: b"Pull".as_slice().into(),
            body: Box::new([]),
            head: head.into(),
            base: MAIN.into(),
            opens_empty: true,
        })
    };
    for number in 1..SLOTS {
        assert_eq!(call(&mut fake, issue()), Ok(Answer::Created(number)));
    }
    assert_eq!(call(&mut fake, pull(b"work")), Ok(Answer::Created(SLOTS)));
    assert_eq!(call(&mut fake, issue()), Err(Error::Full));
    assert_eq!(call(&mut fake, pull(b"next")), Err(Error::Full));
}

#[test]
fn the_commit_store_refuses_the_next_commit_at_capacity() {
    const COMMITS: u64 = 256;
    let mut fake = seeded();
    let mut head = fake.domain.branch(REPOSITORY, MAIN).unwrap();
    for commit in 2..=COMMITS {
        head = domain::commit_tree(&mut fake.domain, &fake.config, Some(head), None, Box::new([]), b"").unwrap();
        assert_eq!(head, commit);
    }
    assert_eq!(fake.domain.room().commits, 0);
    assert_eq!(
        domain::commit_tree(&mut fake.domain, &fake.config, Some(head), None, Box::new([]), b""),
        Err(Error::Full)
    );
}
