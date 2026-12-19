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
    query_of(task, ASKED)
}

fn query_of(task: u64, name: &[u8]) -> crate::ForgeRead {
    crate::ForgeRead::View {
        project: PROJECT,
        address: skein_lib::bytes::concat(&[b"way ", name, b" t", Decimal::of(task).as_bytes()]),
    }
}

fn not_drawn(reply: ReplyTo, words: &[u8]) -> Delivery {
    Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::View(Box::new(View::NotDrawn(words.into()))) }
}

#[test]
fn a_copy_way_checks_the_view_and_task_before_the_home_or_forge() {
    let (mut domain, env, holder, _) = paired(Some(Role::Observer), IMMEDIATE);
    let denied = task_read_refused(Why::Unknown);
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
    restore_fixture_forge(&mut domain, &env, forge::Stored::Repository(other));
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
    restore_fixture_forge(&mut domain, &env, forge::Stored::DotTemperRevision(row));
    (domain, env, task)
}

fn ask(domain: &mut Domain, env: &Env<RootLimits>, task: u64, reply: ReplyTo) {
    ask_way(domain, env, task, ASKED, reply);
}

fn ask_way(domain: &mut Domain, env: &Env<RootLimits>, task: u64, name: &[u8], reply: ReplyTo) {
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::ForgeRead {
            reply,
            sign_in: READ_SIGN_IN,
            scope: SCOPE,
            query: query_of(task, name),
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

const MOVED: [u8; 32] = [7; 32];
const RUN_READ: Token = Token::new(90);
const GALLERY_WAY: &[u8] = b"second-opinion";
const FROM: u32 = 1;

fn tree_at(domain: &mut Domain, env: &Env<RootLimits>, head: [u8; 32]) -> Token {
    let request = changes_output(domain, env);
    let crate::Request::Forge { call, repository, op: Op::Read(Read::File { head: read, path, .. }) } = request else {
        panic!("expected a tree read, got {request:?}");
    };
    assert_eq!((repository, read, path.as_ref()), (owned_repository(1).provider, head, ROOT));
    call
}

/// The chat's run asks for its copy's ways or a take, as `read_ways` does once it holds the run's reader.
fn run_asks(domain: &mut Domain, env: &Env<RootLimits>, task: u64, asker: Asker) {
    let key = crate::CallKey { task, attempt: 1, completion: 1, position: 0 };
    let flight = crate::route::host_route::Flight::new(
        key,
        b"call".as_slice().into(),
        b"read_ways".as_slice().into(),
        crate::route::host_route::FlightRender::Plain,
    );
    domain.host_calls.begin_render(RUN_READ, flight).expect("one render flight");
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let ask = Ask { project: PROJECT, task, asker };
    copy_ways::read_visible(domain, env, &mut decision, ReplyTo::new(RUN_READ), ask, true);
    accept_test_decision(domain, &env.limits.journal, decision, false);
}

fn person() -> Reader {
    Reader { party: 1, kind: jig_domain_people::Kind::Person }
}

fn answered_ways(request: crate::Request) -> crate::WaysAnswer {
    let crate::Request::Worker(crate::WorkerRequest::Deliver(Delivery::Host(delivery))) = request else {
        panic!("expected the run's host answer, got {request:?}");
    };
    let crate::HostDelivery::Ways { to, from, answer, .. } = *delivery else { panic!("expected a ways answer") };
    assert_eq!((to, from), (ReplyTo::new(RUN_READ), FROM));
    answer
}

fn drawn(request: crate::Request) -> crate::ways::WayView {
    let crate::Request::Party(crate::PartyRequest::Deliver(Delivery::ForgeRead {
        answer: crate::ForgeReadAnswer::View(view),
        ..
    })) = request
    else {
        panic!("expected a view answer, got {request:?}");
    };
    let View::Way(way) = *view else { panic!("expected a drawn way: {view:?}") };
    way
}

#[test]
fn a_saved_head_is_read_once_for_its_view_its_read_and_its_take_until_the_copy_moves() {
    let (mut domain, env, task) = chat();
    ask_way(&mut domain, &env, task, b"land", READ_REPLY);
    let call = tree_at(&mut domain, &env, HEAD);
    answer_forge_read(&mut domain, &env, call, Err(Error::Missing));
    assert_eq!(drawn(changes_output(&mut domain, &env)).name.as_ref(), b"land");

    // The same head answers a second view, the run's read and its take from the tree already kept.
    ask_way(&mut domain, &env, task, b"change", READ_REPLY);
    let change = drawn(changes_output(&mut domain, &env));
    assert_eq!(change.name.as_ref(), b"change");
    assert!(!change.path.stops.is_empty(), "the stock way the copy does not hold is composed and drawn");
    run_asks(&mut domain, &env, task, Asker::Copy { from: FROM, reader: person() });
    let crate::WaysAnswer::Copy { task: judged_task, judged } = answered_ways(changes_output(&mut domain, &env)) else {
        panic!("the run reads its copy's judgement")
    };
    assert_eq!((judged_task, judged.commit), (task, HEAD));
    run_asks(&mut domain, &env, task, Asker::Take { name: GALLERY_WAY.into(), from: FROM });
    let crate::WaysAnswer::Take(stock) = answered_ways(changes_output(&mut domain, &env)) else {
        panic!("the run takes the gallery way")
    };
    assert_eq!((stock.commit, stock.task, stock.name.as_ref()), (HEAD, task, GALLERY_WAY));
    assert!(domain.task_forge_reading.is_empty() && domain.copy_ways_waiting.is_empty());

    // A save moves the copy's head: the next asker reads the tree again, at that head.
    let mut moved = domain.forge.copy(task).expect("the chat's copy").clone();
    moved.copy_head = MOVED;
    restore_fixture_forge(&mut domain, &env, forge::Stored::Copy(Box::new(moved)));
    ask_way(&mut domain, &env, task, b"land", READ_REPLY);
    let call = tree_at(&mut domain, &env, MOVED);
    answer_forge_read(&mut domain, &env, call, Err(Error::Missing));
    assert_eq!(drawn(changes_output(&mut domain, &env)).name.as_ref(), b"land");
}

#[test]
fn a_take_gives_the_gallery_files_and_says_what_the_deployment_cannot_give() {
    const WORDS: &[u8] = b"the deployment has no charter ";
    let (mut domain, env, task) = chat();
    ask_way(&mut domain, &env, task, b"land", READ_REPLY);
    let call = tree_at(&mut domain, &env, HEAD);
    answer_forge_read(&mut domain, &env, call, Err(Error::Missing));
    drop(changes_output(&mut domain, &env));
    // The copy holds none of `.temper`, and the root holds no deployment charter.
    for (name, kind, files) in [
        (
            GALLERY_WAY,
            crate::StockKind::Way,
            [
                (b".temper/ways/second-opinion.toml".as_slice(), true),
                (b".temper/charters/data-safety-reviewer.md", true),
                (b".temper/charters/implementer.md", false),
                (b".temper/charters/reviewer.md", false),
            ]
            .as_slice(),
        ),
        (b"land", crate::StockKind::Way, [(b".temper/ways/land.toml".as_slice(), true)].as_slice()),
    ] {
        run_asks(&mut domain, &env, task, Asker::Take { name: name.into(), from: FROM });
        let crate::WaysAnswer::Take(stock) = answered_ways(changes_output(&mut domain, &env)) else {
            panic!("the run takes {name:?}")
        };
        assert_eq!((stock.name.as_ref(), stock.kind), (name, kind));
        assert_eq!(stock.files.len(), files.len());
        for (file, &(path, given)) in stock.files.iter().zip(files) {
            assert_eq!(file.path.as_ref(), path);
            match &file.content {
                Ok(_) => assert!(given, "{path:?} is given"),
                Err(words) => {
                    let charter = path.strip_prefix(b".temper/charters/").expect("a charter path");
                    let charter = charter.strip_suffix(b".md").expect("a charter file");
                    assert_eq!((given, words.as_ref()), (false, skein_lib::bytes::concat(&[WORDS, charter]).as_ref()));
                }
            }
        }
    }
    run_asks(&mut domain, &env, task, Asker::Take { name: b"implementer".as_slice().into(), from: FROM });
    let crate::WaysAnswer::Refused(words) = answered_ways(changes_output(&mut domain, &env)) else {
        panic!("a charter the deployment lacks is no stock name")
    };
    assert!(words.starts_with(b"read_ways: the gallery has no way named implementer, nor the deployment a charter"));
}

#[test]
fn a_busy_forge_ends_the_view_the_read_and_the_take_in_each_askers_words_and_keeps_no_tree() {
    const ONE_CALL: u32 = 1; // The competing read holds the only slot.
    let mut limits = copy_limits(IMMEDIATE);
    limits.forge.client.calls = ONE_CALL;
    limits.forge.client.pending = ONE_CALL;
    let (mut domain, env, task) = changes_chat(&limits, None);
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
    restore_fixture_forge(&mut domain, &env, forge::Stored::DotTemperRevision(row));
    let competing = competing_read(&mut domain, &env);

    ask_way(&mut domain, &env, task, b"land", READ_REPLY);
    assert_eq!(changes_output(&mut domain, &env), read_delivery(task_read_refused(Why::Busy)));
    for (asker, words) in [
        (Asker::Copy { from: FROM, reader: person() }, b"busy".as_slice()),
        (Asker::Take { name: GALLERY_WAY.into(), from: FROM }, b"Forge read failed: busy"),
    ] {
        run_asks(&mut domain, &env, task, asker);
        assert_eq!(answered_ways(changes_output(&mut domain, &env)), crate::WaysAnswer::Refused(words.into()));
    }
    assert!(domain.task_forge_reading.is_empty() && domain.copy_ways_waiting.is_empty());

    // Once room returns, the next view reads the tree at the head: the busy reads kept nothing.
    answer_forge_read(&mut domain, &env, competing, Err(Error::Forbidden));
    ask_way(&mut domain, &env, task, b"land", READ_REPLY);
    let call = tree_at(&mut domain, &env, HEAD);
    answer_forge_read(&mut domain, &env, call, Err(Error::Missing));
    assert_eq!(drawn(changes_output(&mut domain, &env)).name.as_ref(), b"land");
}
