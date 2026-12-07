//! Copy ways on the root's task admission and forge read lanes.
use super::*;
use crate::route::ways::copy_ways::{self, Ask, Asker, Reader};
use crate::tests::documents;
use crate::ways::View;
use jig_domain_core::reads::{Answer as TaskAnswer, Why};
use skein_forge::api::{Answer, Error, Op, Read};
use skein_lib::{Decimal, ReplyTo};
use temper_protocol_temper_dir::Reading;

const SCOPE: ApplicationScope = ApplicationScope::Project(PROJECT);
const ASKED: &[u8] = b"missing";
const ROOT: &[u8] = b".temper";
const SECOND: ReplyTo = ReplyTo::new(Token::new(94));

fn query(task: u64) -> crate::ForgeRead {
    crate::ForgeRead::View {
        project: PROJECT,
        address: skein_lib::bytes::concat(&[b"way ", ASKED, b" t", Decimal::of(task).as_bytes()]),
    }
}

fn not_drawn(reply: ReplyTo, words: &[u8]) -> Delivery {
    Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::View(Box::new(View::NotDrawn(words.into()))) }
}

fn restore_forge(domain: &mut Domain, env: &Env<RootLimits>, record: forge::Stored) {
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restore { record },
        &mut Queue::uncapped(),
    );
}

#[test]
fn a_copy_way_checks_the_view_and_task_before_the_home_or_forge() {
    let (mut domain, env, holder, _) = paired(Some(Role::Observer), IMMEDIATE);
    let denied = Delivery::Read { reply: READ_REPLY, answer: TaskAnswer::None(Why::Unknown) };
    assert_eq!(read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Own, query(holder)), denied);
    let unknown = holder.saturating_add(32);
    let show = read_forge(
        &mut domain,
        &env,
        READ_SIGN_IN,
        SCOPE,
        crate::ForgeRead::Documents { task: unknown, query: crate::DocumentsRead::Show { at: None } },
    );
    let Delivery::Read { answer: TaskAnswer::None(_), .. } = &show else { panic!("the task read refuses") };
    assert_eq!(read_forge(&mut domain, &env, READ_SIGN_IN, SCOPE, query(unknown)), show);
    assert!(domain.task_forge_reading.is_empty());
}

#[test]
fn a_copy_way_checks_closed_then_copy_then_home_before_forge() {
    let (mut domain, env, holder, without_copy) = paired(Some(Role::Observer), IMMEDIATE);
    let closed = skein_lib::bytes::concat(&[
        b"chat ",
        Decimal::of(holder).as_bytes(),
        b" is closed; How work runs shows what landed",
    ]);
    // The closed answer wins even while the old copy record is still held and the home is unread.
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let ask = Ask {
        project: PROJECT,
        task: holder,
        asker: Asker::View { name: ASKED.into(), reader: Reader { party: 1, kind: jig_domain_people::Kind::Person } },
    };
    copy_ways::read_visible(&mut domain, &env, &mut decision, READ_REPLY, ask, false);
    accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    assert_eq!(
        changes_output(&mut domain, &env),
        crate::Request::Party(crate::PartyRequest::Deliver(not_drawn(READ_REPLY, &closed)))
    );

    let no_copy = skein_lib::bytes::concat(&[b"task ", Decimal::of(without_copy).as_bytes(), b" holds no copy"]);
    assert_eq!(
        read_forge(&mut domain, &env, READ_SIGN_IN, SCOPE, query(without_copy)),
        not_drawn(READ_REPLY, &no_copy)
    );
    let unread = not_drawn(READ_REPLY, b".temper/: the home's tree isn't read yet");
    assert_eq!(read_forge(&mut domain, &env, READ_SIGN_IN, SCOPE, query(holder)), unread);
    let mut other = owned_repository(1);
    other.project = PROJECT;
    other.home = false;
    restore_forge(&mut domain, &env, forge::Stored::Repository(other));
    let nowhere = not_drawn(READ_REPLY, b".temper/: this project has no home repository");
    assert_eq!(read_forge(&mut domain, &env, READ_SIGN_IN, SCOPE, query(holder)), nowhere);
    assert!(domain.task_forge_reading.is_empty());
}

fn chat() -> (Domain, Env<RootLimits>, u64) {
    let (mut domain, env, task) = changes_chat(&copy_limits(IMMEDIATE), None);
    let row = forge::DotTemperRevision {
        project: PROJECT,
        home: owned_repository(1).provider,
        number: 1,
        commit: Some(BASE),
        method: false,
        delivery_hook: false,
        files: Box::default(),
        roles: Box::default(),
        observed: 1,
        refused: None,
    };
    restore_forge(&mut domain, &env, forge::Stored::DotTemperRevision(row));
    (domain, env, task)
}

fn ask(domain: &mut Domain, env: &Env<RootLimits>, task: u64, reply: ReplyTo) {
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::ForgeRead {
            reply,
            sign_in: READ_SIGN_IN,
            scope: SCOPE,
            query: query(task),
        }),
    )
    .expect("the root takes the view read");
}

fn tree_call(domain: &mut Domain, env: &Env<RootLimits>) -> Token {
    let request = changes_output(domain, env);
    let crate::Request::Forge { call, repository, op: Op::Read(Read::File { head, path, .. }) } = request else {
        panic!("expected a tree read, got {request:?}");
    };
    assert_eq!((repository, head, path.as_ref()), (owned_repository(1).provider, HEAD, ROOT));
    call
}

#[test]
fn two_copy_ways_join_one_tree_read() {
    let (mut domain, env, task) = chat();
    ask(&mut domain, &env, task, READ_REPLY);
    let call = tree_call(&mut domain, &env);
    ask(&mut domain, &env, task, SECOND);
    assert!(documents::settle_documents(&mut domain, &env).is_empty(), "the second view waits without a second read");
    assert_eq!(domain.task_forge_reading.len(), 1);
    answer_forge_read(&mut domain, &env, call, Err(Error::Missing));
    let answers = documents::settle_documents(&mut domain, &env);
    assert_eq!(answers.len(), 2);
    for (answer, expected) in answers.iter().zip([READ_REPLY, SECOND]) {
        let crate::Request::Party(crate::PartyRequest::Deliver(Delivery::ForgeRead {
            reply,
            answer: crate::ForgeReadAnswer::View(view),
        })) = answer
        else {
            panic!("expected one view per asker: {answer:?}")
        };
        let View::NotDrawn(words) = view.as_ref() else { panic!("the name is not offered") };
        assert_eq!(*reply, expected);
        assert!(words.starts_with(&skein_lib::bytes::concat(&[
            b"chat ",
            Decimal::of(task).as_bytes(),
            b"'s copy offers no way missing; its ways:"
        ])));
    }
    assert!(domain.task_forge_reading.is_empty());
    assert!(domain.copy_ways_waiting.is_empty());
}

#[test]
fn the_ninth_copy_tree_evicts_the_least_recently_read() {
    const NINTH: u8 = 8;
    let (mut domain, _, _) = chat();
    let repository = owned_repository(1).provider;
    let key = |n, repository| forge::CopyTree { repository, commit: [n; 32] };
    let keep = |domain: &mut Domain, key: forge::CopyTree| {
        let mut tree = Reading::new(key.commit, 1024, temper_protocol_temper_dir::Workflows::Forgejo);
        tree.take(&Err(Error::Missing)).expect("the root is absent");
        domain.forge.keep_copy_tree(key, tree);
    };
    for n in 0..NINTH {
        keep(&mut domain, key(n, repository));
    }
    assert!(domain.forge.kept_copy_tree(key(0, repository)).is_some(), "refresh the oldest");
    // Same head, different repository: it must consume its own slot.
    let second_home = owned_repository(2).provider;
    keep(&mut domain, key(0, second_home));
    assert!(domain.forge.kept_copy_tree(key(1, repository)).is_none(), "the second oldest now leaves");
    assert!(domain.forge.kept_copy_tree(key(0, second_home)).is_some());
    assert!(domain.forge.kept_copy_tree(key(0, repository)).is_some());
    for n in 2..NINTH {
        assert!(domain.forge.kept_copy_tree(key(n, repository)).is_some());
    }
}

#[test]
fn a_copy_way_names_the_forge_error_and_does_not_keep_a_failed_tree() {
    let (mut domain, env, task) = chat();
    for (answer, why) in [
        (Err(Error::Forbidden), "forge refused permission"),
        (
            Ok(Answer::Directory { head: BASE, path: ROOT.into(), entries: Box::default(), truncated: false }),
            "invalid forge answer",
        ),
    ] {
        ask(&mut domain, &env, task, READ_REPLY);
        let call = tree_call(&mut domain, &env);
        answer_forge_read(&mut domain, &env, call, answer);
        let words = skein_lib::bytes::concat(&[
            b"chat ",
            Decimal::of(task).as_bytes(),
            b"'s copy couldn't be read at 040404040404: ",
            why.as_bytes(),
        ]);
        assert_eq!(
            changes_output(&mut domain, &env),
            crate::Request::Party(crate::PartyRequest::Deliver(not_drawn(READ_REPLY, &words)))
        );
        assert!(domain.task_forge_reading.is_empty());
        assert!(domain.copy_ways_waiting.is_empty());
    }
}
