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
const DEFAULT: &[&str] = &["work", "start", "--project", "acme", "--as-allowed", "Fix the login"];
const CHAT: &[&str] = &["chat", "start", "--project", "shop", "--budget", "4.00", "hello", "--key", "start-chat"];
const START: &[&str] = &["work", "start", "Store shape\nChanges to its layout", "--project", "shop"];
const MOVE: &[&str] = &["way", "update", "812"];
const SOURCE_BRANCH_BYTES: usize = 1024; // WorkFrom.branch, client-wire-v1.schema.
const SHA1: &str = "0123456789ABCDEF0123456789ABCDEF01234567";
const SHA256: &str = "ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789";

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
                takes: List::from_boxed(Box::new([w::ExitTake::Words, w::ExitTake::Documents])),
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

fn acme_root() -> f::Harness {
    let mut root = root();
    let mut me = f::chat_me(400);
    me.projects.get_mut(0).expect("first project").name = f::document_text(b"acme");
    root.deliver(c::Delivery::Me(Box::new(me)));
    root
}

#[test]
fn named_way_starts_use_temper_and_print_ignored_values() {
    const IGNORED: &[&[u8]] =
        &[b"--model special: charter implementer's settings offer no such model", b"--speed fast: not offered"];
    let mut root = acme_root();
    for json in [false, true] {
        let argv = f::extended(DEFAULT, &["--way", "fix"]);
        let call = root.submit_call(f::call(argv.as_slice()), json);
        assert!(root.family_reads.is_empty() && root.reads.is_empty());
        let work = start(&root, call);
        assert_eq!(work.way.as_deref(), Some(b"fix".as_slice()));
        assert_eq!(work.into, None);
        assert_eq!(work.words.as_ref(), b"Fix the login");
        let w::Outcome::Started(mut answer) = started(IGNORED) else { unreachable!() };
        answer.way = b"fix".as_slice().into();
        root.adoption_answer(call, w::Outcome::Started(answer));
        let printed = root.answer(call).expect("work started");
        assert_eq!(printed.status, 0);
        assert!(printed.stderr.is_empty());
        if json {
            let body: serde_json::Value = serde_json::from_slice(&printed.stdout).expect("JSON start");
            assert_eq!(body["operation"], "work start");
            assert_eq!(body["outcome"]["done"]["document"]["created"]["first"], ROOT);
            assert_eq!(body["task"], ROOT);
            assert_eq!(body["way"], "fix");
            assert_eq!(body["source"], "shop/.temper/ways");
            assert_eq!(body["ignored"][0], "--model special: charter implementer's settings offer no such model");
            assert_eq!(body["ignored"][1], "--speed fast: not offered");
        } else {
            assert_eq!(printed.stdout.as_ref(), b"done: task 812\nway: fix (shop/.temper/ways)\nignored: --model special: charter implementer's settings offer no such model\nignored: --speed fast: not offered\n");
        }
    }
}

#[test]
fn work_start_passes_work_values_and_ordered_dependencies() {
    let mut root = root();
    let call = root.submit(
        f::extended(
            START,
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
    assert_eq!(work.words.as_ref(), START[2].as_bytes());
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
        root.answer(call).expect("work answer").stdout.as_ref(),
        b"done: task 812\nway: hand-it-over (shop/.temper/ways)\n"
    );

    let call = root.submit(f::extended(START, &["--as-allowed", "--no-deadline", "--approval", "none"]).as_slice());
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
    let long_branch = [b'b'; SOURCE_BRANCH_BYTES + 1];
    let empty_branch = skein_lib::bytes::concat(&[b"@", SHA1.as_bytes()]);
    let non_hex = skein_lib::bytes::concat(&[b"topic@", &SHA1.as_bytes()[..SHA1.len() - 1], b"Z"]);
    for (argv, flags, diagnostic) in [
        (
            START,
            &["--as-allowed", "--way", "fix", "--into", "812"][..],
            "work start: --into's way decides; give no --way beside it",
        ),
        (START, &[], "work start needs --budget AMOUNT or --as-allowed; temper ctl help work start"),
        (START, &["--budget", "1", "--as-allowed"], "work start: --budget cannot be used with --as-allowed"),
        (
            START,
            &["--as-allowed", "--deadline", "1970-01-01T00:01Z", "--no-deadline"],
            "work start: --deadline cannot be used with --no-deadline",
        ),
        (START, &["--as-allowed", "--effort", "high"], "work start: --model MODEL is required"),
        (START, &["--as-allowed", "--speed", "fast"], "work start: --model MODEL is required"),
        (START, &["--as-allowed", "--template", "5"], "work start: unknown flag --template"),
        (START, &["--as-allowed", "--charter", "5"], "work start: unknown flag --charter"),
        (START, &["--as-allowed", "--milestone", "812"], "work start: unknown flag --milestone"),
        (CHAT, &["--way", NAME], "chat start takes no --way: a chat's exits are the project's ways"),
        (f::CREATE_CHAT_CALL, &["--way", NAME], "chat start takes no --way: a chat's exits are the project's ways"),
        (f::CREATE_CHAT_CALL, &["--charter", "5"], "chat start takes no --charter"),
        (START, &["--as-allowed", "--approval", "none", "--approval", "owner:1"], "--approval"),
        (START, &["--as-allowed", "--approval", "owner:0"], "--approval"),
        (START, &["--as-allowed", "--approval", "owner:1", "--approval", "0:1"], "--approval"),
        (START, &["--as-allowed", "--ci", "true"], "--ci"),
        (START, &["--as-allowed", "--up-to-date", "1"], "--up-to-date"),
        (START, &["--as-allowed", "--repository", "acme/shop/extra"], "--repository"),
        (START, &["--as-allowed", "--from", "topic@not-a-commit"], "--from"),
        (START, &["--as-allowed", "--from", "topic@"], "--from"),
        (START, &["--as-allowed", "--from", utf8(&non_hex)], "--from"),
        (START, &["--as-allowed", "--from", utf8(&empty_branch)], "--from"),
        (START, &["--as-allowed", "--from", ""], "--from"),
        (START, &["--as-allowed", "--from", utf8(&long_branch)], "--from"),
        (START, &["--as-allowed", "--deadline", "Friday"], "--deadline"),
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
            let answer = root.answer(call).expect("usage");
            assert_eq!(answer.status, 1);
            assert!(skein_lib::bytes::find(&answer.stderr, diagnostic.as_bytes()).is_some(), "{answer:?}");
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "the fixture constructs ASCII argv from named byte arrays")]
fn utf8(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).expect("ASCII source fixture")
}

fn source_arg(branch: &[u8], at: &str) -> Box<[u8]> {
    skein_lib::bytes::concat(&[branch, b"@", at.as_bytes()])
}

#[test]
fn work_start_sends_a_source_and_prints_the_usual_answer() {
    const SHA1_LOWER: &[u8] = b"0123456789abcdef0123456789abcdef01234567";
    const SHA256_LOWER: &[u8] = b"abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    let mut root = acme_root();
    let long_branch = [b'b'; SOURCE_BRANCH_BYTES];
    let topic = b"topic".as_slice();
    let at_branch = b"release@topic".as_slice();
    let short_commit = source_arg(topic, SHA1);
    let long_commit = source_arg(&long_branch, SHA256);
    let branch_with_at = source_arg(at_branch, SHA1);
    for (source, branch, at) in [
        (topic, topic, None),
        (short_commit.as_ref(), topic, Some(SHA1_LOWER)),
        (long_commit.as_ref(), long_branch.as_slice(), Some(SHA256_LOWER)),
        (branch_with_at.as_ref(), at_branch, Some(SHA1_LOWER)),
    ] {
        let argv = f::extended(DEFAULT, &["--way", "land", "--from", utf8(source)]);
        let call = root.submit(argv.as_slice());
        let work = start(&root, call);
        assert_eq!(work.way.as_deref(), Some(b"land".as_slice()));
        let from = work.from.expect("--from makes a source");
        assert_eq!((from.branch.as_ref(), from.at.as_deref()), (branch, at));
        let w::Outcome::Started(mut answer) = started(&[]) else { unreachable!("start fixture") };
        answer.way = b"land".as_slice().into();
        root.adoption_answer(call, w::Outcome::Started(answer));
        let printed = root.answer(call).expect("work started");
        assert_eq!(printed.status, 0);
        assert!(printed.stderr.is_empty());
        assert_eq!(printed.stdout.as_ref(), b"done: task 812\nway: land (shop/.temper/ways)\n");
    }
}

#[test]
fn unnamed_starts_wait_for_ways_but_leave_the_choice_to_the_engine() {
    let handed = f::extended(DEFAULT, &["--from", "topic"]);
    for (argv, from) in
        [(DEFAULT, None), (handed.as_slice(), Some(w::WorkFrom { branch: b"topic".as_slice().into(), at: None }))]
    {
        check_unnamed_start(argv, from);
    }
}

fn check_unnamed_start(argv: &[&str], from: Option<w::WorkFrom>) {
    let mut root = acme_root();
    let call = root.submit(argv);
    assert!(root.nothing_sent());
    serve_catalog(&mut root, call, w::WaysState::Unread, false);
    assert_eq!(
        root.notices.get(0).expect("stderr notice").as_ref(),
        b"waiting: acme's .temper/ has not been read yet\n"
    );
    assert!(root.answer(call).is_none() && root.nothing_sent());
    root.now = crate::root::next_deadline(&root.root).expect("retry armed");
    root.serving = Some(call);
    root.fire();
    root.serving = None;
    serve_catalog(&mut root, call, own(), false);
    let work = start(&root, call);
    assert_eq!((work.project, work.way, work.into), (PROJECT, None, None));
    assert_eq!(work.from, from);
    assert_eq!(work.words.as_ref(), b"Fix the login");
    assert_eq!(work.budget, Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })));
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
fn work_start_into_sends_the_gathering_without_a_read() {
    let mut root = acme_root();
    let call = root
        .submit(f::extended(DEFAULT, &["--into", "812", "--after", "12", "--after", "4", "--after", "12"]).as_slice());
    assert!(root.family_reads.is_empty() && root.reads.is_empty());
    let work = start(&root, call);
    assert_eq!((work.into, work.way), (Some(ROOT), None));
    assert_eq!(work.after.as_slice(), &[12, 4]);
}

#[test]
fn work_start_warns_for_a_long_title_even_from_stdin() {
    use crate::jig::call::{Value, Values};
    const WARNING: &str =
        "TEXT's first line, the title the pages show, is 61 characters, past 60; temper ctl help work start";
    for (count, json) in [(60, false), (61, false), (61, true)] {
        let mut root = root();
        let words = "é".repeat(count) + "\nThe body's length does not matter.";
        let mut parsed = f::call(&["work", "start", "--project", "shop", "--way", "goal", "--as-allowed", "-"]);
        assert_eq!(parsed.values.get(1), Some(&Some(Values::One(Value::Stdin))));
        *parsed.values.get_mut(1).unwrap() = Some(Values::One(Value::Text(words.as_bytes().into())));
        let call = root.submit_call(parsed, json);
        assert_eq!(start(&root, call).words.as_ref(), words.as_bytes());
        assert!(root.answer(call).is_none());
        root.adoption_answer(call, started(&[]));
        let printed = root.answer(call).expect("successful start");
        assert_eq!(printed.status, 0);
        if json {
            assert_eq!(serde_json::from_slice::<serde_json::Value>(&printed.stderr).unwrap()["warning"], WARNING);
        } else if count > 60 {
            assert_eq!(
                printed.stderr.as_ref(),
                skein_lib::bytes::concat(&[b"warning: ", WARNING.as_bytes(), b"\n"]).as_ref()
            );
        } else {
            assert!(printed.stderr.is_empty());
        }
    }
}

#[test]
fn work_start_keeps_budget_units_in_argv_and_json() {
    let mut root = root();
    for (amount, spend) in [("130", 13000), ("1.25", 125), ("0.5", 50), ("0", 0), ("130.00", 13000)] {
        let argv = f::extended(START, &["--way", "milestone", "--budget", amount]);
        let call = root.submit(argv.as_slice());
        assert_eq!(
            start(&root, call).budget,
            Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: spend })),
            "{amount}"
        );
        root.adoption_answer(call, started(&[]));
    }
    let parsed = f::from_json(br#"{"tool":"work start","arguments":{"project":1,"way":"goal","budget":13000,"no_deadline":true,"text":"Work","key":"amount"}}"#);
    let call = root.submit_call(parsed, true);
    let work = start(&root, call);
    assert_eq!(work.budget, Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: 13000 })));
    assert_eq!(work.deadline, Some(w::WorkDeadline::None));
}

#[test]
fn way_list_prints_the_states_and_preserves_the_wire_fields_in_json() {
    let mut root = root();
    for (state, with_offers, expected) in [
        (own(), true, b"own ways at 41 (shop/.temper/ways)\n\
refused: new revision has an unknown recipe\n\
ignored: ways.toml: review: model extra: charter reviewer's settings offer no such model\n\
hand-it-over  change  Hand it over\n  takes words, documents, repository, priority\n  default\n\x20\x20ignored: build: model no-such: the deployment holds no such model\n".as_slice()),
        (w::WaysState::Stock, true, b"stock ways\nrefused: new revision has an unknown recipe\nhand-it-over  change  Hand it over\n  takes words, documents, repository, priority\n  default\n"),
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
        "offered":[{"name":"hand-it-over","start":"change","takes":["words","documents"],"inputs":["repository","priority"],"headline":"Hand it over","line":"One producer and one reviewer","default":true,
                    "ignored":["build: model no-such: the deployment holds no such model"]}]
    }"#).expect("expected wire fields");
    assert_eq!(actual, expected);
}

#[test]
fn way_list_prints_diff_and_branch_with_their_executors_and_controls() {
    const ARGV: [&str; 4] = ["way", "list", "--project", "shop"];
    let mut root = root();
    let ways = w::Ways {
        state: w::WaysState::Stock,
        refused: None,
        offered: List::from_boxed(Box::new([
            w::OfferedWay {
                name: b"land".as_slice().into(),
                start: Some(b"change".as_slice().into()),
                takes: List::from_boxed(Box::new([w::ExitTake::Diff])),
                inputs: List::from_boxed(Box::new([
                    b"repository".as_slice().into(),
                    b"priority".as_slice().into(),
                    b"from".as_slice().into(),
                ])),
                headline: b"Land what you and the agent made".as_slice().into(),
                line: None,
                default: false,
                ignored: List::with_capacity(0),
            },
            w::OfferedWay {
                name: b"build".as_slice().into(),
                start: Some(b"agent".as_slice().into()),
                takes: List::from_boxed(Box::new([w::ExitTake::Branch, w::ExitTake::Words, w::ExitTake::Documents])),
                inputs: List::from_boxed(Box::new([
                    b"repository".as_slice().into(),
                    b"priority".as_slice().into(),
                    b"from".as_slice().into(),
                ])),
                headline: b"Build from your branch".as_slice().into(),
                line: None,
                default: false,
                ignored: List::with_capacity(0),
            },
        ])),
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
            let expected: serde_json::Value = serde_json::from_slice(br#"[
                {"name":"land","start":"change","takes":["diff"],"inputs":["repository","priority","from"],
                 "headline":"Land what you and the agent made","line":null,"default":false,"ignored":[]},
                {"name":"build","start":"agent","takes":["branch","words","documents"],"inputs":["repository","priority","from"],
                 "headline":"Build from your branch","line":null,"default":false,"ignored":[]}
            ]"#).expect("expected wire fields");
            assert_eq!(actual["offered"], expected);
        } else {
            assert_eq!(answer.stdout.as_ref(), b"stock ways\nland  change  Land what you and the agent made\n  takes diff, repository, priority, from\nbuild  agent  Build from your branch\n  takes branch, words, documents, repository, priority, from\n");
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

const PARENT_WORK: u64 = 40;
const CHANGE_WAY: WayNames = WayNames { name: "change", shown: "Change", source: "acme/shop at 1a2b3c4d5e6f" };

struct WayNames {
    name: &'static str,
    shown: &'static str,
    source: &'static str,
}

struct TaskWayCase {
    work: Option<u64>,
    recipe: Option<&'static str>,
    way: Option<WayNames>,
    lines: &'static str,
}

const TASK_WAY_CASES: &[TaskWayCase] = &[
    TaskWayCase {
        work: Some(f::TASK),
        recipe: Some("producer"),
        way: Some(CHANGE_WAY),
        lines: "\nway: change · Change · acme/shop at 1a2b3c4d5e6f · revision 41\nrecipe: producer\n",
    },
    TaskWayCase {
        work: Some(f::TASK),
        recipe: Some("producer"),
        way: Some(WayNames { shown: "", ..CHANGE_WAY }),
        lines: "\nway: change · acme/shop at 1a2b3c4d5e6f · revision 41\nrecipe: producer\n",
    },
    TaskWayCase {
        work: Some(PARENT_WORK),
        recipe: Some("reviewer"),
        way: None,
        lines: "\nrecipe: reviewer · work: task 40\n",
    },
    TaskWayCase { work: Some(PARENT_WORK), recipe: None, way: None, lines: "" },
    TaskWayCase { work: None, recipe: None, way: None, lines: "" },
    TaskWayCase { work: Some(f::TASK), recipe: Some("producer"), way: None, lines: "\nrecipe: producer\n" },
    TaskWayCase {
        work: Some(f::TASK),
        recipe: None,
        way: Some(CHANGE_WAY),
        lines: "\nway: change · Change · acme/shop at 1a2b3c4d5e6f · revision 41\n",
    },
    TaskWayCase {
        work: Some(f::TASK),
        recipe: Some("chat"),
        way: Some(WayNames { name: "chat", shown: "", source: "shop/.temper/ways" }),
        lines: "\nchat: shop/.temper/ways\n",
    },
];

fn show_work(case: &TaskWayCase, json: bool) -> Box<[u8]> {
    let (mut root, call, mut task) = if json {
        let (root, call) = f::read_call(f::TASK_JSON_CALL);
        (root, call, f::waiting_goal())
    } else {
        f::task_read()
    };
    task.work = case.work.unwrap_or_default();
    if let Some(recipe) = case.recipe {
        task.recipe = Some(recipe.as_bytes().into());
    }
    if let Some(way) = &case.way {
        task.recipes = Some(c::WorkRecipes {
            name: way.name.as_bytes().into(),
            shown: way.shown.as_bytes().into(),
            source: way.source.as_bytes().into(),
            revision: REVISION,
        });
    }
    root.serve(call, f::task_result(task));
    let answer = root.answer(call).expect("task show");
    assert_eq!(answer.status, 0);
    answer.stdout
}

#[test]
fn task_show_prints_work_lines_right_after_the_requester() {
    use skein_lib::bytes;

    // Each label prints at most once; counting to two detects a duplicate.
    const LINE_COUNT_LIMIT: u32 = 2;
    for case in TASK_WAY_CASES {
        let answer = show_work(case, false);
        let requester = bytes::find(&answer, b"\nrequester: ").expect("requester line");
        let start = requester.checked_add(1).expect("start of requester line");
        let end = bytes::find_from(&answer, b"\n", start).expect("end of requester line");
        let following = answer.get(end..).expect("lines after requester");
        assert!(following.starts_with(case.lines.as_bytes()), "expected after requester: {}", case.lines);
        for label in [b"\nway:".as_slice(), b"\nrecipe:", b"\nchat:"] {
            assert_eq!(
                bytes::count(&answer, label, LINE_COUNT_LIMIT),
                bytes::count(case.lines.as_bytes(), label, LINE_COUNT_LIMIT)
            );
        }
    }
}

#[test]
fn task_show_json_keeps_each_available_work_member() {
    use serde_json::{Value, json};

    for case in TASK_WAY_CASES {
        let answer = show_work(case, true);
        let task: Value = serde_json::from_slice(&answer).expect("task document JSON");
        match case.work {
            Some(work) => assert_eq!(task.get("work"), Some(&Value::from(work))),
            None => assert_eq!(task.get("work"), None),
        }
        match case.recipe {
            Some(recipe) => assert_eq!(task.get("recipe"), Some(&Value::from(recipe))),
            None => assert_eq!(task.get("recipe"), None),
        }
        match &case.way {
            Some(way) => assert_eq!(
                task.get("way"),
                Some(&json!({"name": way.name, "shown": way.shown, "source": way.source, "revision": REVISION}))
            ),
            None => assert_eq!(task.get("way"), None),
        }
    }
}
