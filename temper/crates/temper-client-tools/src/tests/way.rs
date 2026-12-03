//! The terminal's way calls over the fake engine (temper/docs/design/client/ctl/ways.md, 5).
use super::fixtures as f;
use jig_client::{self as client, contract as c};
use skein_lib::{Duration, List, Reader};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};
pub(super) use temper_fixtures::tool_calls::KEYED_WAYS as KEYED;
use temper_fixtures::tool_calls::WAY_NAME as NAME;

const PROJECT: u32 = 1;
const ROOT: u64 = 812;
const REVISION: u64 = 41;
const SOURCE: &[u8] = b"shop/.temper/ways";
const IGNORED_BUILD: &[u8] = b"build: model no-such: the deployment holds no such model";
const IGNORED_GATE: &[u8] = b"review: model extra: charter reviewer's settings offer no such model";
const WAITING: &[u8] = b"waiting: shop's .temper/ has not been read yet\n";
const GOAL: &[&str] = &["goal", "start", "Design the store", "--project", "shop", "--key", "store"];
const CHAT: &[&str] = &["chat", "start", "--project", "shop", "--budget", "4.00", "hello", "--key", "start-chat"];
const CHANGE: &[&str] = &["change", "start", "Store shape\nChanges to its layout", "--project", "shop"];
const MOVE: &[&str] = &["way", "update", "812"];

fn root() -> f::Harness {
    root_at(f::SEED)
}
fn root_at(seed: u64) -> f::Harness {
    let mut root = f::chat_root(400, seed);
    root.stock_ways = false;
    root
}
pub(super) fn catalog_read(read: &client::Readable) -> Option<u32> {
    let client::Readable::Family { scope: c::Scope::Project(project), record, .. } = read else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let w::Reading { read: w::Read::Ways(row) } = wire::decode_reading(&record.bytes, &w::CEILINGS)? else {
        return None;
    };
    assert_eq!(row.project, *project);
    Some(*project)
}
pub(super) fn catalog_page(state: w::WaysState, with_offers: bool) -> client::Readout {
    let own = match state {
        w::WaysState::Own(_) => true,
        w::WaysState::Stock | w::WaysState::Unread => false,
    };
    let (refused, offered) = if with_offers {
        (
            Some(b"new revision has an unknown recipe".as_slice().into()),
            List::from_boxed(Box::new([w::OfferedWay {
                name: NAME.as_bytes().into(),
                start: Some(b"change".as_slice().into()),
                inputs: List::from_boxed(Box::new([b"repository".as_slice().into(), b"priority".as_slice().into()])),
                headline: b"Hand it over".as_slice().into(),
                line: Some(b"One producer and one reviewer".as_slice().into()),
                default: true,
                ignored: if own { List::from_boxed(Box::new([IGNORED_BUILD.into()])) } else { List::with_capacity(0) },
            }])),
        )
    } else {
        (None, List::with_capacity(0))
    };
    let ignored =
        if own && with_offers { List::from_boxed(Box::new([IGNORED_GATE.into()])) } else { List::with_capacity(0) };
    let wire = w::Ways { state, refused, offered, ignored }.encode(&w::CEILINGS).expect("catalog fits");
    client::Readout::Family { family: wire::FORGE, record: Some(wire) }
}
fn own() -> w::WaysState {
    w::WaysState::Own(w::OwnWays { revision: REVISION, source: SOURCE.into() })
}
fn serve_catalog(root: &mut f::Harness, call: u32, state: w::WaysState, with_offers: bool) {
    assert_eq!(catalog_read(&root.family_reads.get(&call).expect("Ways is read first").1), Some(PROJECT));
    root.serve_readout(call, catalog_page(state, with_offers));
}
fn sent(root: &f::Harness, call: u32, expected_scope: c::Scope) -> w::Request {
    let client::Ask::Family { scope, record } = root.adoption_bytes(call) else { panic!("expected a temper request") };
    assert_eq!(*scope, expected_scope);
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    let mut reader = Reader::new(&record.bytes);
    let request = w::Requesting::decode(&w::CEILINGS, &mut reader).expect("valid request");
    assert!(reader.is_empty());
    request.request
}
fn start(root: &f::Harness, call: u32) -> w::StartWork {
    let w::Request::StartWork(work) = sent(root, call, c::Scope::Project(PROJECT)) else { panic!("StartWork") };
    work
}
fn started(ignored: &[&[u8]]) -> w::Outcome {
    let mut lines = List::with_capacity(w::CEILINGS.started_ignored);
    for why in ignored {
        lines.push((*why).into()).expect("ignored value fits");
    }
    w::Outcome::Started(w::Started { way: NAME.as_bytes().into(), source: SOURCE.into(), task: ROOT, ignored: lines })
}

#[test]
fn named_way_starts_use_temper_and_print_ignored_values() {
    const IGNORED: &[&[u8]] =
        &[b"--model special: charter implementer's settings offer no such model", b"--speed fast: not offered"];
    let mut root = root();
    for (argv, words, done) in [
        (GOAL, b"Design the store".as_slice(), b"done: task 812, goal\n".as_slice()),
        (
            &["milestone", "new", "Store shape", "--words", "Lay it out", "--project", "shop", "--key", "milestone"],
            b"Store shape\n\nLay it out",
            b"done: task 812, milestone\n",
        ),
    ] {
        let call = root.submit(f::extended(argv, &["--way", NAME]).as_slice());
        assert!(root.family_reads.is_empty() && root.reads.is_empty());
        let work = start(&root, call);
        assert_eq!(work.way.as_deref(), Some(NAME.as_bytes()));
        assert_eq!(work.words.as_ref(), words);
        assert!(work.budget.is_none() && work.deadline.is_none() && work.approvals.is_none());
        root.adoption_answer(call, started(IGNORED));
        let printed = root.answer(call).expect("work started");
        assert_eq!(printed.status, 0);
        assert_eq!(
            printed.stdout.as_ref(),
            skein_lib::bytes::concat(&[
                done,
                b"way: hand-it-over (shop/.temper/ways)\nignored: ",
                IGNORED[0],
                b"\nignored: ",
                IGNORED[1],
                b"\n"
            ])
            .as_ref()
        );
    }
    let call = root.submit(f::extended(GOAL, &["--way", NAME, "--json"]).as_slice());
    root.adoption_answer(call, started(IGNORED));
    let printed = root.answer(call).expect("JSON start answer");
    assert_eq!(printed.status, 0);
    let body: serde_json::Value = serde_json::from_slice(&printed.stdout).expect("JSON start");
    assert_eq!(body["outcome"]["done"]["document"]["created"]["first"], ROOT);
    assert_eq!(body["way"], NAME);
}

#[test]
fn change_start_passes_work_values_and_ordered_dependencies() {
    let mut root = root();
    let call = root.submit(
        f::extended(
            CHANGE,
            &[
                "--way",
                NAME,
                "--repository",
                "acme/shop",
                "--budget",
                "1.25",
                "--deadline",
                "1970-01-01T00:01Z",
                "--priority",
                "7",
                "--model",
                "special",
                "--effort",
                "high",
                "--speed",
                "fast",
                "--ci",
                "yes",
                "--up-to-date",
                "no",
                "--approval",
                "owner:2",
                "--approval",
                "9:1",
                "--after",
                "12",
                "--after",
                "4",
                "--after",
                "12",
            ],
        )
        .as_slice(),
    );
    assert!(root.family_reads.is_empty());
    let work = start(&root, call);
    assert_eq!(work.words.as_ref(), CHANGE[2].as_bytes());
    assert_eq!(
        work.repository,
        Some(w::DraftRepository { owner: b"acme".as_slice().into(), name: b"shop".as_slice().into() })
    );
    assert_eq!(work.budget, Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: 125 })));
    assert_eq!(work.deadline, Some(w::WorkDeadline::At(w::WorkDeadlineAt { at: Duration::from_secs(60).as_nanos() })));
    assert_eq!(work.priority, Some(7));
    assert_eq!(
        work.llm,
        Some(w::WorkLlm {
            model: Some(b"special".as_slice().into()),
            effort: Some(b"high".as_slice().into()),
            speed: Some(b"fast".as_slice().into())
        })
    );
    assert_eq!((work.ci, work.up_to_date), (Some(true), Some(false)));
    assert_eq!(
        work.approvals.expect("explicit approvals").as_slice(),
        &[
            w::WorkApproval { role: 0, people: 2, freshness: w::WorkFreshness::Clean },
            w::WorkApproval { role: 9, people: 1, freshness: w::WorkFreshness::Clean },
        ]
    );
    assert_eq!(work.after.as_slice(), &[12, 4]);
    root.adoption_answer(call, started(&[]));
    assert_eq!(
        root.answer(call).expect("change answer").stdout.as_ref(),
        b"done: task 812, change\nway: hand-it-over (shop/.temper/ways)\n"
    );

    let call = root.submit(f::extended(CHANGE, &["--as-allowed", "--no-deadline", "--approval", "none"]).as_slice());
    assert!(!root.sends.contains_key(&call));
    serve_catalog(&mut root, call, w::WaysState::Stock, false);
    let work = start(&root, call);
    assert_eq!((work.way, work.repository), (None, None));
    assert_eq!(work.budget, Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })));
    assert_eq!(work.deadline, Some(w::WorkDeadline::None));
    assert!(work.approvals.expect("explicitly no approval").is_empty());
    root.adoption_answer(
        call,
        w::Outcome::WorkRefused(w::WorkRefused { words: b"dependency task 12 failed".as_slice().into() }),
    );
    let answer = root.answer(call).expect("refused start");
    assert_eq!(answer.status, 1);
    assert_eq!(answer.stderr.as_ref(), b"temper ctl: dependency task 12 failed\n");
}

#[test]
fn chat_start_prints_the_copy_cap_as_an_ordinary_work_refusal() {
    let mut root = root();
    let call = root.submit(CHAT);
    serve_catalog(&mut root, call, w::WaysState::Stock, false);
    assert_chat_start(&root, call);
    root.adoption_answer(
        call,
        w::Outcome::WorkRefused(w::WorkRefused {
            words: b"you have 2 live copies in project 1, at most 2: tasks 12, 15".as_slice().into(),
        }),
    );
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 1);
    assert_eq!(answer.stderr.as_ref(), b"temper ctl: you have 2 live copies in project 1, at most 2: tasks 12, 15\n");
}

#[test]
fn start_refuses_contradictions_and_bad_flags_before_reads() {
    for (argv, flags, diagnostic) in [
        (GOAL, &["--way", NAME, "--template", "2"][..], "--way cannot be used with --template"),
        (GOAL, &["--way", NAME, "--charter", "5"], "--way cannot be used with --charter"),
        (GOAL, &["--way", NAME, "--milestone", "812"], "--way cannot be used with --milestone"),
        (CHAT, &["--way", NAME], "chat start takes no --way: a chat's exits are the project's ways"),
        (f::CREATE_CHAT_CALL, &["--way", NAME], "chat start takes no --way: a chat's exits are the project's ways"),
        (f::CREATE_CHAT_CALL, &["--charter", "5"], "takes no --charter"),
        (
            &["milestone", "new", "Store shape", "--project", "shop", "--key", "milestone"],
            &["--way", NAME, "--charter", "5"],
            "takes no --charter",
        ),
        (
            &["milestone", "new", "Store shape", "--project", "shop", "--key", "milestone"],
            &["--way", NAME, "--template", "8"],
            "takes no --template",
        ),
        (GOAL, &["--approval", "none", "--approval", "owner:1"], "--approval"),
        (GOAL, &["--approval", "owner:0"], "--approval"),
        (GOAL, &["--approval", "owner:1", "--approval", "0:1"], "--approval"),
        (GOAL, &["--ci", "true"], "--ci"),
        (GOAL, &["--up-to-date", "1"], "--up-to-date"),
        (CHANGE, &["--as-allowed", "--repository", "acme/shop/extra"], "--repository"),
        (CHANGE, &["--as-allowed", "--deadline", "Friday"], "--deadline"),
        (CHANGE, &[], "--budget AMOUNT or --as-allowed"),
    ] {
        let argv = f::extended(argv, flags);
        let mut bytes = List::with_capacity(argv.len());
        for word in &argv {
            bytes.push(word.as_bytes()).expect("one slice per argument");
        }
        let bytes = bytes.as_slice();
        let why = crate::table::parse(bytes).expect_err("usage before a connection is opened");
        let mut measure = skein_lib::Writer::measure(4096);
        crate::table::refusal(why, bytes, &mut measure).unwrap();
        let mut out = skein_lib::Writer::new(measure.written());
        crate::table::refusal(why, bytes, &mut out).unwrap();
        let words = out.finish();
        assert!(skein_lib::bytes::find(&words, diagnostic.as_bytes()).is_some(), "{why:?}: {diagnostic}: {words:?}");

        // Programmatic calls still have to cross the root's preflight.
        if let Ok(crate::jig::call::Parsed::Call { call, json }) =
            crate::jig::argv::parse(crate::table::TOOLS, bytes, &crate::limits::tools())
        {
            let mut root = root();
            let call = root.submit_call(call, json);
            assert!(root.family_reads.is_empty() && root.reads.is_empty() && root.nothing_sent());
            assert_eq!(root.answer(call).expect("usage").status, 1);
        }
    }
}

#[test]
fn default_starts_recheck_unread_ways_then_use_the_projects_default() {
    let mut root = root();
    let call = root.submit(GOAL);
    assert!(root.nothing_sent());
    serve_catalog(&mut root, call, w::WaysState::Unread, false);
    assert_eq!(root.notices.get(0).expect("stderr notice").as_ref(), WAITING);
    assert!(root.answer(call).is_none() && root.nothing_sent());
    root.now = crate::root::next_deadline(&root.root).expect("retry armed");
    root.serving = Some(call);
    root.fire();
    root.serving = None;
    serve_catalog(&mut root, call, own(), false);
    let work = start(&root, call);
    assert_eq!(work.way, None);
    assert_eq!(root.notices.len(), 1);
}

fn assert_chat_start(root: &f::Harness, call: u32) {
    let w::Request::StartChat(work) = sent(root, call, c::Scope::Project(PROJECT)) else { panic!("StartChat") };
    assert_eq!(work.words.as_ref(), b"hello");
    assert_eq!(work.budget, Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: 400 })));
}

#[test]
fn chat_start_uses_start_chat_for_stock_and_own_ways_and_prints_its_source() {
    for (state, source, expected) in [
        (
            w::WaysState::Stock,
            b"stock".as_slice(),
            b"done: task 812, chat\nchat: stock\nYour chat saves its copy and its documents at each turn's end, where whoever can read the repository can read them.\n".as_slice(),
        ),
        (
            own(),
            SOURCE,
            b"done: task 812, chat\nchat: shop/.temper/ways\nYour chat saves its copy and its documents at each turn's end, where whoever can read the repository can read them.\n",
        ),
    ] {
        let mut root = root();
        let call = root.submit(CHAT);
        assert!(root.nothing_sent());
        serve_catalog(&mut root, call, state, false);
        assert_chat_start(&root, call);
        root.adoption_answer(
            call,
            w::Outcome::Started(w::Started {
                task: ROOT,
                way: b"chat".as_slice().into(),
                source: source.into(),
                ignored: List::with_capacity(0),
            }),
        );
        let answer = root.answer(call).expect("chat started");
        assert_eq!((answer.status, answer.stdout.as_ref()), (0, expected));
        assert!(answer.stderr.is_empty());
    }
}

#[test]
fn chat_start_rechecks_unread_ways_before_sending_work() {
    let mut root = root();
    let call = root.submit(CHAT);
    serve_catalog(&mut root, call, w::WaysState::Unread, false);
    assert_eq!(root.notices.get(0).expect("stderr notice").as_ref(), WAITING);
    assert!(root.answer(call).is_none() && root.nothing_sent());

    root.now = crate::root::next_deadline(&root.root).expect("retry armed");
    root.serving = Some(call);
    root.fire();
    root.serving = None;
    assert!(root.nothing_sent());
    serve_catalog(&mut root, call, own(), false);
    assert_chat_start(&root, call);
    assert_eq!(root.sends.len(), 1);
    assert_eq!(root.notices.len(), 1);
}

#[test]
fn unread_chat_start_is_final_not_another_wait() {
    let mut root = root();
    let call = root.submit(CHAT);
    serve_catalog(&mut root, call, own(), false);
    root.adoption_answer(call, w::Outcome::Unread);
    let answer = root.answer(call).expect("the named request answered");
    assert_eq!((answer.status, answer.stderr.as_ref()), (1, WAITING));
    assert!(root.notices.is_empty() && root.family_reads.is_empty());
}

#[test]
fn unread_ways_stop_at_the_wait_deadline() {
    let mut root = root();
    let call = root.submit(CHAT);
    serve_catalog(&mut root, call, w::WaysState::Unread, false);
    root.now = root.now.saturating_add(root.limits.tools.wait);
    root.serving = Some(call);
    root.fire();
    root.serving = None;
    assert!(root.nothing_sent() && root.family_reads.is_empty());
    let answer = root.answer(call).expect("finished past the wait");
    assert_eq!((answer.status, answer.stderr.as_ref()), (1, WAITING));
}

#[test]
fn a_goal_in_a_way_milestone_sends_the_parent_instead_of_reading_ways() {
    let mut root = root();
    let call = root.submit(
        f::extended(GOAL, &["--milestone", "812", "--after", "12", "--after", "4", "--after", "12"]).as_slice(),
    );
    assert_eq!(root.reads.get(&call).expect("reads milestone first").1, c::Read::Task { task: ROOT });
    assert!(root.family_reads.is_empty() && root.nothing_sent());
    let mut milestone = f::goal(ROOT, c::WaitsOn::Delegates);
    milestone.chip.executor =
        c::ChipExecutor::Procedure { connector: jig_client::shapes::RECURRING, kind: jig_client::shapes::GATHERING };
    milestone.chip.details.details.executor =
        c::Executor::Procedure { connector: jig_client::shapes::RECURRING, code: jig_client::shapes::GATHERING };
    milestone.recipes =
        Some(c::WorkRecipes { revision: REVISION, name: b"milestone".as_slice().into(), source: SOURCE.into() });
    root.serve(call, f::task_result(milestone));
    let work = start(&root, call);
    assert_eq!((work.into, work.way), (Some(ROOT), None));
    assert_eq!(work.after.as_slice(), &[12, 4]);
}

#[test]
fn way_list_prints_the_states_and_preserves_the_wire_fields_in_json() {
    let mut root = root();
    for (state, with_offers, expected) in [
        (own(), true, b"own ways at 41 (shop/.temper/ways)\n\
refused: new revision has an unknown recipe\n\
ignored: ways.toml: review: model extra: charter reviewer's settings offer no such model\n\
hand-it-over  change  Hand it over\n  takes repository, priority\n  default\n\x20\x20ignored: build: model no-such: the deployment holds no such model\n".as_slice()),
        (w::WaysState::Stock, true, b"stock ways\nrefused: new revision has an unknown recipe\nhand-it-over  change  Hand it over\n  takes repository, priority\n  default\n"),
        (w::WaysState::Unread, false, b".temper/ not read yet\n"),
    ] {
        let call = root.submit(&["way", "list", "--project", "shop"]);
        serve_catalog(&mut root, call, state, with_offers);
        let answer = root.answer(call).expect("list answer");
        assert_eq!(answer.status, 0);
        assert_eq!(answer.stdout.as_ref(), expected);
    }
    let call = root.submit(&["way", "list", "--project", "shop", "--json"]);
    serve_catalog(&mut root, call, own(), true);
    let answer = root.answer(call).expect("catalog JSON");
    let actual: serde_json::Value = serde_json::from_slice(&answer.stdout).unwrap();
    let expected: serde_json::Value = serde_json::from_slice(br#"{
        "state":{"own":{"revision":41,"source":"shop/.temper/ways"}},
        "refused":"new revision has an unknown recipe",
        "ignored":["review: model extra: charter reviewer's settings offer no such model"],
        "offered":[{"name":"hand-it-over","start":"change","inputs":["repository","priority"],"headline":"Hand it over","line":"One producer and one reviewer","default":true,
                    "ignored":["build: model no-such: the deployment holds no such model"]}]
    }"#).expect("expected wire fields");
    assert_eq!(actual, expected);
}

#[test]
fn way_list_prints_a_landing_exit_without_a_start_in_text_and_json() {
    const ARGV: [&str; 4] = ["way", "list", "--project", "shop"];
    let mut root = root();
    let ways = w::Ways {
        state: w::WaysState::Stock,
        refused: None,
        offered: List::from_boxed(Box::new([w::OfferedWay {
            name: b"land".as_slice().into(),
            start: None,
            inputs: List::with_capacity(0),
            headline: b"Land what you and the agent made".as_slice().into(),
            line: None,
            default: false,
            ignored: List::with_capacity(0),
        }])),
        ignored: List::with_capacity(0),
    };
    let json_argv = f::extended(&ARGV, &["--json"]);
    for (argv, json) in [(ARGV.as_slice(), false), (json_argv.as_slice(), true)] {
        let call = root.submit(argv);
        assert_eq!(catalog_read(&root.family_reads.get(&call).expect("ways read").1), Some(PROJECT));
        let wire = ways.encode(&w::CEILINGS).expect("stock ways fit");
        root.serve_readout(call, client::Readout::Family { family: wire::FORGE, record: Some(wire) });
        let answer = root.answer(call).expect("list answer");
        assert_eq!(answer.status, 0);
        if json {
            let actual: serde_json::Value = serde_json::from_slice(&answer.stdout).unwrap();
            assert_eq!(actual["offered"][0]["name"], "land");
            assert_eq!(actual["offered"][0].get("start"), Some(&serde_json::Value::Null));
        } else {
            assert_eq!(answer.stdout.as_ref(), b"stock ways\nland  landing exit  Land what you and the agent made\n");
        }
    }
}

#[test]
fn way_update_sends_move_and_prints_revision_or_refusal() {
    let mut root = root();
    for (outcome, status, text) in [
        (w::Outcome::WorkMoved(w::WorkMoved { revision: REVISION }), 0, b"moved to revision 41\n".as_slice()),
        (
            w::Outcome::WorkRefused(w::WorkRefused {
                words: b"only the work's requester can move it".as_slice().into(),
            }),
            1,
            b"temper ctl: only the work's requester can move it\n",
        ),
    ] {
        let call = root.submit(MOVE);
        assert_eq!(sent(&root, call, c::Scope::Deployment), w::Request::MoveWork(w::MoveWork { task: ROOT }));
        assert!(root.family_reads.is_empty() && root.reads.is_empty());
        root.adoption_answer(call, outcome);
        let answer = root.answer(call).expect("move answer");
        assert_eq!(answer.status, status);
        assert_eq!(if status == 0 { answer.stdout } else { answer.stderr }.as_ref(), text);
    }
}

#[test]
fn way_acts_replay_their_request_and_outcome() {
    for (argv, key, outcome) in [
        (KEYED[0], "start-work", started(&[])),
        (KEYED[1], "move-work", w::Outcome::WorkMoved(w::WorkMoved { revision: REVISION })),
    ] {
        for json in [false, true] {
            let mut first_root = root();
            let first = first_root.submit_call(f::call(argv), json);
            assert_eq!(first_root.sent_name(first), Some(f::named(key)));
            let original = first_root.adoption_bytes(first).clone();
            first_root.adoption_answer(first, outcome.clone());
            let expected = first_root.answer(first).expect("first outcome");
            assert_eq!(expected.status, 0);
            for replay_root in [&mut first_root, &mut root_at(f::OTHER_SEED)] {
                let replay = replay_root.submit_call(f::call(argv), json);
                assert_eq!(replay_root.adoption_bytes(replay), &original);
                assert_eq!(replay_root.sent_name(replay), Some(f::named(key)));
                replay_root.adoption_answer(replay, outcome.clone());
                let answer = replay_root.answer(replay).expect("replayed outcome");
                assert_eq!(
                    (answer.status, &answer.stdout, &answer.stderr),
                    (expected.status, &expected.stdout, &expected.stderr)
                );
            }
        }
    }
}

#[test]
fn task_show_prints_a_way_only_for_work_members() {
    for member in [false, true] {
        let (mut root, call, mut task) = f::task_read();
        if member {
            task.work = task.chip.task;
            task.recipe = Some(b"producer".as_slice().into());
            task.recipes =
                Some(c::WorkRecipes { name: NAME.as_bytes().into(), source: SOURCE.into(), revision: REVISION });
        }
        root.serve(call, f::task_result(task));
        let answer = root.answer(call).expect("task show");
        let has_line =
            skein_lib::bytes::find(&answer.stdout, b"way: hand-it-over (shop/.temper/ways), recipe: producer\n")
                .is_some();
        assert_eq!(has_line, member);
    }
}

#[test]
fn task_show_prints_the_chat_source_instead_of_a_way() {
    let (mut root, call, mut task) = f::task_read();
    task.work = task.chip.task;
    task.recipe = Some(b"chat".as_slice().into());
    task.recipes = Some(c::WorkRecipes { name: b"chat".as_slice().into(), source: SOURCE.into(), revision: REVISION });
    root.serve(call, f::task_result(task));
    let answer = root.answer(call).expect("task show");
    assert!(skein_lib::bytes::find(&answer.stdout, b"\nchat: shop/.temper/ways\n").is_some());
    assert!(skein_lib::bytes::find(&answer.stdout, b"\nway: ").is_none());
}
