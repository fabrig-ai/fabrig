use crate::jig::key::Name;
use skein_lib::List;
mod json;
pub(crate) use json::unique_keys;
pub(crate) fn name(bytes: &[u8]) -> Name {
    Name::new(bytes).expect("a fixture key name")
}
/// Enough words for every published call, including repeated checks and moves.
const WORDS: u32 = 128;
pub(crate) fn parse(words: &[&str]) -> Result<crate::jig::call::Parsed, crate::jig::argv::Usage> {
    let mut bytes = List::with_capacity(WORDS);
    for word in words {
        bytes.push(word.as_bytes()).expect("bounded words");
    }
    crate::table::parse(bytes.as_slice())
}
pub(crate) fn call(words: &[&str]) -> crate::jig::call::Call {
    let crate::jig::call::Parsed::Call { call, json: false } = parse(words).expect("fixture argv") else {
        panic!("a plain call");
    };
    call
}
pub(crate) fn back(call: &crate::jig::call::Call) -> Box<[Box<[u8]>]> {
    let mut words = List::with_capacity(WORDS);
    crate::jig::argv::back(crate::table::TOOLS, call, &mut words).expect("a call with argv");
    words.into_boxed()
}
pub(crate) fn owned(words: &[&str]) -> Box<[Box<[u8]>]> {
    let mut owned = List::with_capacity(WORDS);
    for word in words {
        owned.push(Box::from(word.as_bytes())).expect("bounded words");
    }
    owned.into_boxed()
}
/// One argv per table row and form; the help derivation shares these examples.
pub(crate) const PUSH_SUBSCRIPTION: &[u8] = br#"{"endpoint":"http://push.test:4000/sub","keys":{"p256dh":"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4","auth":"BTBZMqHH6r4Tts7J_aSIgg"}}"#;
pub(crate) const FOLLOW_START: &[&str] =
    &["follow", "start", "--project", "shop", "1", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "--key", "follow-start"];
pub(crate) const FOLLOW_HOLD: &[&str] = &[
    "follow",
    "hold",
    "--project",
    "shop",
    "1",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "--reason",
    "waits",
    "--key",
    "follow-hold",
];
pub(crate) const FOLLOW_SKIP: &[&str] = &[
    "follow",
    "skip",
    "--project",
    "shop",
    "1",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "--reason",
    "build only",
    "--key",
    "follow-skip",
];
pub(crate) const FOLLOW_MERGE: &[&str] = &[
    "follow",
    "merge",
    "--project",
    "shop",
    "1",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    "--key",
    "follow-merge",
];
pub(crate) const TIER_HOLD: &[&str] =
    &["tier", "hold", "--project", "shop", "browser", "--reason", "maintenance", "--key", "tier-hold"];
pub(crate) const TIER_RELEASE: &[&str] = &["tier", "release", "--project", "shop", "browser", "--key", "tier-release"];
pub(crate) const OPEN_CHANGE: &[&str] = &[
    "change",
    "open",
    "--project",
    "shop",
    "--branch",
    "docs/x",
    "--title",
    "Fix the docs",
    "--budget",
    "5.00",
    "--key",
    "open-change",
];
pub(crate) const FINDING_REPAIR_CALL: &[&str] =
    &["finding", "repair", "1/3", "shop/5", "repair together", "--answered", "31", "--key", "repair"];
pub(crate) const FINDING_ESCALATE_CALL: &[&str] = &[
    "finding",
    "escalate",
    "2/4",
    "2/5",
    "--question",
    "Two tests broke in temper. Repair them?",
    "--choice",
    "A repair goal",
    "--choice",
    "Backlog them",
    "--context",
    "Both fail since S7 landed.",
    "--noun",
    "reds",
    "--phrase",
    "in temper",
    "--repair",
    "1",
    "--because",
    "decision",
    "--key",
    "escalate-k",
];

pub(crate) const FINDING_BLAME_LANDING_CALL: &[&str] = &[
    "finding",
    "blame",
    "1/3",
    "--landing",
    "1234567890abcdef1234567890abcdef12345678",
    "this landing",
    "--key",
    "blame-landing",
];
pub(crate) const FINDING_BLAME_NONE_CALL: &[&str] =
    &["finding", "blame", "1/3", "--none", "no landing", "--key", "blame-none"];
pub(crate) const ACCEPT_OFFER: &[&str] = &["task", "accept", "5", "2", "--as-allowed", "--key", "accept-offer"];
pub(crate) const EVERY_TOOL: &[&[&str]] = &[
    &["link", "--out", "record"],
    &["deployment", "checkpoint"],
    &["milestone", "new", "--project", "1", "--budget", "4.00", "Store shape", "--key", "milestone"],
    &["milestone", "whole", "812", "--key", "whole"],
    &["milestone", "list", "--project", "1"],
    &["milestone", "show", "812"],
    TIER_HOLD,
    TIER_RELEASE,
    FOLLOW_START,
    FOLLOW_HOLD,
    FOLLOW_SKIP,
    FOLLOW_MERGE,
    &["follow", "list", "--project", "shop"],
    &["follow", "show", "--project", "shop", "1"],
    &["finding", "list", "--project", "shop"],
    &["finding", "show", "shop/12"],
    &["finding", "file", "--project", "shop", "--kind", "red", "title", "-", "--key", "file"],
    &["finding", "hand", "3/12", "--area", "docs", "why", "--key", "hand"],
    &["finding", "route", "3/12", "--goal", "41", "--key", "route"],
    &["finding", "backlog", "3/12", "--key", "backlog"],
    &["finding", "drop", "3/12", "duplicate", "--key", "drop"],
    FINDING_REPAIR_CALL,
    FINDING_BLAME_LANDING_CALL,
    FINDING_BLAME_NONE_CALL,
    FINDING_ESCALATE_CALL,
    &[
        "need",
        "ask",
        "--project",
        "3",
        "--choice",
        "yes",
        "--choice",
        "no",
        "--why",
        "the deploy waits",
        "Ship it?",
        "--key",
        "ask",
    ],
    &["party", "make", "--project", "1", "--role", "2", "--out", "service", "scout"],
    &["sign-in", "--service", "service"],
    &["role", "start", "--project", "2", "--budget", "0.50", "Owns the tests", "--key", "k"],
    &["role", "list", "--project", "shop"],
    &["role", "show", "41"],
    &["goal", "show", "820"],
    &["role", "talk", "41", "Hello", "--key", "talk"],
    &["role", "talk", "41", "--leave", "--key", "leave"],
    &["project", "make", "Second", "--key", "second-project"],
    &["repository", "make", "--project", "shop", "team/widget", "--key", "make"],
    &["repository", "copy", "--project", "shop", "source.invalid/team/widget", "--key", "copy"],
    &["task", "answer", "41", "--rev", "7", "1", "blue"],
    &["task", "answer", "41", "--rev", "7", "words"],
    &["task", "answer", "41", "--rev", "7", "--approve", "00ff", "approved"],
    &["task", "answer", "41", "--rev", "7", "--cannot", "no access"],
    &["task", "take", "41"],
    &["task", "hand-back", "41"],
    &["task", "notes", "41", "--project", "shop"],
    &["project", "amend", "shop", "--visibility", "public", "--key", "visibility"],
    &["project", "delete", "shop", "--key", "drop-shop"],
    &[
        "goal",
        "start",
        "--project",
        "1",
        "--charter",
        "1",
        "--budget",
        "0.80",
        "--deadline",
        "1970-01-01T00:01Z",
        "work",
        "--key",
        "goal-1",
    ],
    &["hold", "lift", "12", "--rev", "1", "--with-tasks"],
    &["me"],
    &["inbox"],
    &["task", "list", "--project", "shop"],
    &["task", "show", "41"],
    &["chat", "show", "41"],
    &["task", "activity", "41"],
    &["task", "turn", "41", "3.7"],
    &["task", "run", "41"],
    CREATE_CHAT_CALL,
    &["task", "message", "41", "hello", "--key", "say-hello"],
    CLOSE_CALL,
    &["chat", "attend", "41"],
    &["offer", "list"],
    &["task", "answer", "41", "3", "yes"],
    &["proposal", "decide", "t41/3", "accept"],
    WITHDRAW_CALL,
    &["task", "decide", "41", "release", "--hold", "2"],
    &["task", "release", "41", "--hold", "2"],
    &["task", "measure", "41", "--hold", "2"],
    STOP_CALL,
    &["task", "cancel", "41", "finished"],
    &["task", "tree", "41"],
    ADOPTION,
    &["sign-in", "-"],
    &["sign-out"],
    &["pending"],
    &["help"],
    &["account", "list"],
    &["model", "list"],
    &["account", "connect", "9", "--key", "connect"],
    &["account", "disconnect", "43"],
    &["account", "add-key", "9", "key-file", "--key", "add"],
    &["account", "replace-key", "43", "key-file"],
    &["account", "forget", "43"],
    &["account", "rank", "43", "1"],
    &["account", "uses", "43", "--party", "73", "--project", "1"],
    &["account", "uses", "43", "--default"],
    &["account", "retry", "43"],
    &["task", "amend", "41", "--rev", "7", "--model", "chosen-model", "because"],
    &["account", "declare", "9", "helper", "work-login", "--key", "declare"],
    &["account", "verify", "43"],
    &["forge", "list"],
    &["forge", "setup", "3"],
    &["playground", "start"],
    &["forge", "connect", "3", "github-app", "4242", "app.pem", "--key", "app"],
    &["forge", "connect", "3", "github", "--key", "app"],
    &["forge", "connect", "3", "forgejo", "tokens", "--key", "app"],
    &["forge", "connect", "3", "forgejo-admin", "token", "--key", "admin"],
    &["forge", "connect", "github-app", "4242", "app.pem", "--key", "new-app"],
    &["forge", "connect", "github", "--key", "new-manifest"],
    &[
        "forge",
        "connect",
        "forgejo-admin",
        "token",
        "--api",
        "forge.invalid:3000",
        "--git",
        "http://forge.invalid:3000",
        "--key",
        "new-admin",
    ],
    &[
        "forge",
        "connect",
        "forgejo",
        "tokens",
        "--api",
        "forge.invalid:3000",
        "--git",
        "http://forge.invalid:3000",
        "--key",
        "new-tokens",
    ],
    &["forge", "replace", "3", "tokens", "--key", "replace"],
    &["forge", "remove", "3"],
    &["playground", "end"],
    &["forge", "install", "3"],
    &["forge", "repositories", "3"],
    &["change", "show", "2"],
    &["account", "export", "43", "record"],
    &["account", "import", "record", "--key", "move-in"],
    &["settings", "show"],
    &["settings", "show", "provider"],
    &["settings", "show", "charter", "goal"],
    &["settings", "show", "charter", "goal", "--project", "shop", "--reason", "first"],
    &["task", "runs", "2"],
    &["settings", "show", "model", "4"],
    &["settings", "show", "rules"],
    &["settings", "show", "landing-rule", "1", "--project", "shop"],
    &["settings", "show", "forge-charter", "1"],
    &["settings", "show", "project-classes", "shop"],
    &["settings", "show", "template-goal", "draft-goal"],
    &["settings", "show", "follow", "1", "--project", "shop"],
    &["settings", "show", "welcome"],
    &["settings", "show", "limits"],
    &["settings", "show", "temper-limits"],
    &["settings", "show", "dependency", "1", "--project", "shop"],
    &["settings", "show", "agents"],
    &["settings", "show", "charter-words", "12", "--revision", "5"],
    &["revision", "show", "5"],
    &["revision", "list"],
    &["settings", "apply", "FILE", "--against", "5", "--key", "settings-5"],
    &["settings", "propose", "FILE", "--against", "5", "--key", "proposal-5"],
    &["settings", "upgrade", "FILE"],
    &["charter", "copy", "implementer", "--into", "checkout"],
    &["way", "copy", "hand-it-over", "--into", "checkout"],
    &["way", "list", "--project", "1"],
    super::way::KEYED[0],
    super::way::KEYED[1],
    &["proposal", "show", "p73/7"],
    &["forge", "accept", "3", "1"],
    &["revision", "advance", "7", "--key", "move-7"],
    &["project", "show", "1"],
    &["project", "fund", "1", "2.00", "--key", "fund"],
    &["landing", "show", "41"],
    &["landing", "list", "--project", "1"],
    &["landing", "history", "--project", "1"],
    &["documents", "show", "41", "--at", "0123456789ab"],
    &["documents", "versions", "41", "--page", "2"],
    &["documents", "change", "41", "0123456789ab"],
    &["task", "text", "1"],
    &["push", "list"],
    &["push", "add", "subscription.json"],
    &["push", "remove", "1"],
    &["draft", "ready", "--project", "shop", "draft.md", "--key", "draft-ready"],
    &["draft", "not-ready", "--project", "shop", "draft.md", "--key", "draft-not-ready"],
    &["draft", "list", "--project", "shop"],
    &["deployment", "census"],
    OPEN_CHANGE,
    ACCEPT_OFFER,
    &["worker", "list"],
    WORKER_ADD,
    WORKER_PLACES,
    WORKER_REMOVE,
    &["worker", "pause", "w1"],
    &["worker", "drain", "w1"],
    &["worker", "resume", "w1"],
    PARTY_REISSUE_CALL,
];

pub(crate) const WORKER_ADD: &[&str] = &[
    "worker",
    "add",
    "w2",
    "--places",
    "4",
    "--digest",
    "00112233445566778899aabbccddeeff00112233445566778899aabbccddee00",
    "--key",
    "worker-add",
];
pub(crate) const WORKER_PLACES: &[&str] = &["worker", "places", "w1", "8", "--key", "worker-places"];
pub(crate) const WORKER_REMOVE: &[&str] = &["worker", "remove", "w1", "--key", "worker-remove"];

/// Parse the printer's bytes back without re-creating argv in each test.
pub(crate) fn printed(call: &crate::jig::call::Call) -> crate::jig::call::Parsed {
    let words = back(call);
    let mut borrowed = List::with_capacity(WORDS);
    for word in &words {
        borrowed.push(word.as_ref()).expect("bounded words");
    }
    crate::table::parse(borrowed.as_slice()).expect("printed argv")
}
/// The common adoption form; optional flags stay absent.
pub(crate) fn adoption() -> crate::jig::call::Call {
    call(ADOPTION)
}

/// Required adoption fields and its named key, shared by form tests.
pub(crate) const ADOPTION: &[&str] = &[
    "repository",
    "adopt",
    "--project",
    "shop",
    "--owner",
    "o",
    "--name",
    "n",
    "--landing",
    "main",
    "--key",
    "adopt-repo",
];

pub(crate) fn from_json(bytes: &[u8]) -> crate::jig::call::Call {
    json(bytes).expect("fixture JSON call")
}
pub(crate) fn json(bytes: &[u8]) -> Result<crate::jig::call::Call, crate::jig::argv::Usage> {
    crate::jig::json::call(
        crate::table::TOOLS,
        bytes,
        crate::jig::call::Source::Path(Box::from(b"call.json".as_slice())),
        &crate::limits::tools(),
    )
}
/// Shared JSON wait, deliberately putting the condition before the subject.
pub(crate) fn json_wait(subject: &str, until: Option<&str>) -> Box<[u8]> {
    let limits = skein_json::writer::Limits { depth: WAIT_JSON_DEPTH, length: crate::limits::TEXT };
    let mut measured = skein_json::writer::Encoder::measure(&limits);
    encode_wait(&mut measured, subject, until);
    let length = measured.measured().expect("fixture JSON size");
    let mut output = skein_json::writer::Encoder::write(length, &limits);
    encode_wait(&mut output, subject, until);
    output.finish()
}
fn encode_wait(out: &mut skein_json::writer::Encoder, subject: &str, until: Option<&str>) {
    out.object_start();
    out.key(b"tool");
    let mut words = subject.split_ascii_whitespace();
    let first = words.next().expect("read name");
    let verb = if first == "task" || first == "account" || first == "forge" || first == "change" {
        Some(words.next().expect("verb"))
    } else {
        None
    };
    let size = first
        .len()
        .checked_add(match verb {
            Some(verb) => verb.len().checked_add(1).expect("fixture verb size"),
            None => 0,
        })
        .expect("fixture tool size");
    let mut name = skein_lib::Writer::new(size);
    name.put(first.as_bytes()).unwrap();
    if let Some(verb) = verb {
        name.put(b" ").unwrap();
        name.put(verb.as_bytes()).unwrap();
    }
    let name = name.finish();
    out.string(&name);
    out.key(b"arguments");
    out.object_start();
    if let Some(until) = until {
        out.key(b"until");
        out.string(until.as_bytes());
    }
    out.key(b"since");
    out.string(b"0011223344556677");
    while let Some(word) = words.next() {
        if let Some(flag) = word.strip_prefix("--") {
            out.key(flag.as_bytes());
            if flag == "mine" || flag == "ended" || flag == "tracked" {
                out.boolean(true);
            } else {
                out.string(words.next().expect("flag value").as_bytes());
            }
        } else {
            out.key(b"task");
            assert_eq!(word, TASK_CALL[2]);
            out.unsigned(TASK);
        }
    }
    out.object_end();
    out.object_end();
}
pub(crate) fn wait_call(subject: &str, until: Option<&str>) -> crate::jig::call::Call {
    let mut words = List::with_capacity(WORDS);
    for word in subject.split_ascii_whitespace() {
        words.push(word.as_bytes()).expect("bounded words");
    }
    words.push(b"--since".as_slice()).expect("bounded words");
    words.push(b"0011223344556677".as_slice()).expect("bounded words");
    if let Some(until) = until {
        words.push(b"--until".as_slice()).expect("bounded words");
        words.push(until.as_bytes()).expect("bounded words");
    }
    let crate::jig::call::Parsed::Call { call, json: false } =
        crate::table::parse(words.as_slice()).expect("wait argv")
    else {
        panic!("a plain wait call");
    };
    call
}

use crate::root;
use alloc::collections::BTreeMap;
use jig_client::{self as client, contract as c};
use skein_lib::{Env, Queue, Time, Token, Wall};
/// Distinct from the other party in recovery tests.
pub(crate) const PARTY: u64 = 73;
pub(crate) const SERVICE_PARTY: u64 = 9;
pub(crate) const PARTY_REISSUE_CALL: &[&str] = &["party", "reissue", "9", "--out", "service"];
/// The first goal read throughout this session.
pub(crate) const TASK: u64 = 41;
/// A second task makes call correlation observable out of order.
pub(crate) const OTHER_TASK: u64 = TASK + 1;
/// Shared argv keeps the first task's identity in one fixture.
pub(crate) const TASK_CALL: &[&str] = &["task", "show", "41"];
/// A second concurrent read must have another document identity.
pub(crate) const OTHER_TASK_CALL: &[&str] = &["task", "show", "42"];
/// The live frame read in both output forms.
pub(crate) const ME_CALL: &[&str] = &["me"];
/// A fixed deterministic client seed, independent of every call's prefix.
pub(crate) const SEED: u64 = 11;
/// One project suffices to resolve its supplied name.
pub(crate) const PROJECT: u32 = 1;
/// One project is required to resolve its supplied name.
pub(crate) const PROJECTS: u32 = 1;
/// Empty projections have no entries to exercise; growing this adds unrelated data.
pub(crate) const EMPTY: u32 = 0;
/// The wait arguments nest one object inside the result object.
const WAIT_JSON_DEPTH: u32 = 2;
/// Two offers establish preserved document order.
pub(crate) const OFFERS: u32 = 2;
/// Root and client effects plus one answer per admitted call.
pub(crate) const OUTPUTS: u32 = 256;
/// An older prefix must be skipped when new work starts.
pub(crate) const RESTORED_PREFIX: u32 = 7;
/// Deliberately distinct from every allocated call prefix.
pub(crate) const CORRELATION: u32 = 97;
/// One record restores the high-water mark without filling the request table.
pub(crate) const KEPT: u32 = 1;
/// Leave enough characters beyond the shipped text limit to exercise a cut.
pub(crate) const LONG_WORDS: u32 = crate::limits::TEXT + 1024;
/// The same frame is read in JSON without repeating its command.
pub(crate) const ME_JSON_CALL: &[&str] = &[ME_CALL[0], "--json"];
pub(crate) fn limits_root() -> root::Limits {
    root::Limits::new(crate::limits::client(), crate::limits::tools())
}
pub(crate) fn me(party: u64) -> c::Me {
    let mut projects = List::with_capacity(PROJECTS);
    projects
        .push(c::MeProject {
            left_out: 0,
            members: 0,
            defaults: List::with_capacity(0),
            public: None,
            project: PROJECT,
            name: document_text(b"shop"),
            role: c::HeldRole::Owner,
            pool: None,
            templates: List::with_capacity(EMPTY),
            creating: None,
            models: List::with_capacity(EMPTY),
        })
        .expect("one project");
    c::Me {
        charters: List::with_capacity(0),
        providers: List::with_capacity(0),
        providers_cut: false,
        key_bytes: 256,
        redirect_bytes: 256,
        words_bytes: 8192,
        sign_in_expires: Wall::from_nanos(1_800_000_000_000_000_000),
        party: c::MeParty {
            number: party,
            kind: c::PartyKind::Service,
            login: document_text(b"pat"),
            name: document_text(b"Pat"),
        },
        projects,
        needs: c::Needs { questions: 1, proposals: 0, escalations: 0, person_tasks: 0 },
        needs_total: 1,
        updates: c::Count { value: 0, limited: false },
        results_seen: 0,
        cut: false,
        retention: skein_lib::Duration::from_secs(1000),
        deployment_role: None,
    }
}
pub(crate) fn document_text(bytes: &[u8]) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(Box::from(bytes), LONG_WORDS).expect("fixture text fits"))
}
pub(crate) fn waiting_on_me() -> c::WaitsOn {
    c::WaitsOn::Party { whom: c::Whom::Person(PARTY), entries: 1, task: OTHER_TASK, kind: c::WaitedFor::Question }
}
pub(crate) fn goal(number: u64, waits_on: c::WaitsOn) -> c::Task {
    let record = jig_client_test_records::task_record();
    let limits = jig_client_protocol_link::Limits::new(
        crate::limits::client().client.domain,
        crate::limits::client().client.exchanges,
    )
    .expect("shipped link limits");
    let mut task = jig_client_protocol_link::translate::documents::task(record, &limits).expect("document fixture");
    task.chip.task = number;
    task.goal = Some(number);
    task.flags.conversation = false;
    task.chip.phase = c::Phase::Running;
    task.priority = Some(2);
    task.project = PROJECT;
    task.chip.details.details.project = PROJECT;
    task.requester = c::Requester::Person(PARTY);
    task.spec.specification.words = document_text(b"Add a /health endpoint that reports the store's state");
    task.budget.numbers.spent = 120;
    task.budget.numbers.budget = 500;
    task.budget.deadline = None;
    task.waits_on = waits_on;
    task.context = None;
    task.acts = List::with_capacity(OFFERS);
    for act in [c::ActKind::Stop, c::ActKind::Cancel] {
        task.acts.push(c::Offered { act, admission: c::Admission::Allowed, effect: None }).expect("two ordered offers");
    }
    task
}
pub(crate) fn task_result(task: c::Task) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))
}
pub(crate) fn ended_task_result(task: c::Task, ending: c::Ending) -> c::ReadResult {
    let result = c::Result {
        task: task.chip.clone(),
        ending,
        value: Some(c::ResultValue::Report(document_text(b"Final task report"))),
        at: None,
        details: None,
        acts: List::with_capacity(EMPTY),
    };
    c::ReadResult::Value(c::ReadValue::Ended(Box::new(c::Ended {
        key: c::ObjectKey::Task(task.chip.task),
        value: c::EndedValue::Task { document: Box::new(task), result: Box::new(result) },
        at: None,
        by: None,
    })))
}
pub(crate) fn golden(name: &str) -> Box<[u8]> {
    let path = std::path::Path::new("src/tests/golden").join(name).with_extension("txt");
    std::fs::read(path).expect("checked golden").into_boxed_slice()
}
/// Task-rendering fixtures regenerate only through their owning tests.
pub(crate) fn check_golden(name: &str, bytes: &[u8]) {
    let write = temper_test_env::rewrite();
    if write {
        let path = std::path::Path::new("src/tests/golden").join(name).with_extension("txt");
        std::fs::write(path, bytes).expect("write golden");
    }
    assert_eq!(bytes, golden(name).as_ref(), "{name}; regenerate with SKEIN_CODEGEN_WRITE=1 and this test");
}
pub(crate) struct Harness {
    pub root: root::Root,
    pub now: Time,
    pub wall: Wall,
    pub limits: root::Limits,
    pub reads: BTreeMap<u32, (Token, c::Read)>,
    pub family_reads: BTreeMap<u32, (Token, client::Readable)>,
    pub extra_reads: BTreeMap<u32, Queue<(Token, c::Read)>>,
    pub serving: Option<u32>,
    pub closed: List<client::Watchable>,
    pub watches: BTreeMap<Token, client::Watchable>,
    pub answers: BTreeMap<u32, crate::jig::Printed>,
    pub inbox_calls: alloc::collections::BTreeSet<u32>,
    pub json_calls: alloc::collections::BTreeSet<u32>,
    pub sends: BTreeMap<u32, (Token, skein_lib::RequestKey, client::Ask)>,
    pub carried: BTreeMap<u32, skein_lib::Secret>,
    pub records: BTreeMap<u32, skein_lib::Secret>,
    pub saved: BTreeMap<u32, skein_lib::RequestKey>,
    pub kept_lines: List<Box<[u8]>>,
    pub progress: List<Box<[u8]>>,
    pub notices: List<Box<[u8]>>,
    pub stock_ways: bool,
    pub facts: u32,
    pub next: u32,
    pub pending_reads: Queue<u32>,
}
pub(crate) fn started(kept: List<skein_lib::RequestRecord<client::Held>>) -> Harness {
    started_with(kept, SEED, false)
}
pub(crate) fn started_with(kept: List<skein_lib::RequestRecord<client::Held>>, seed: u64, json: bool) -> Harness {
    started_with_limits(kept, seed, json, limits_root())
}
pub(crate) fn started_with_limits(
    kept: List<skein_lib::RequestRecord<client::Held>>,
    seed: u64,
    json: bool,
    limits: root::Limits,
) -> Harness {
    let mut root = root::Root::unlinked(&limits, seed).expect("shipped client limits");
    root.kept_json(json);
    let mut harness = Harness {
        root,
        now: Time::ZERO,
        wall: Wall::EPOCH,
        limits,
        reads: BTreeMap::new(),
        family_reads: BTreeMap::new(),
        extra_reads: BTreeMap::new(),
        serving: None,
        closed: List::with_capacity(OUTPUTS),
        watches: BTreeMap::new(),
        answers: BTreeMap::new(),
        json_calls: alloc::collections::BTreeSet::new(),
        inbox_calls: alloc::collections::BTreeSet::new(),
        sends: BTreeMap::new(),
        saved: BTreeMap::new(),
        carried: BTreeMap::new(),
        records: BTreeMap::new(),
        progress: List::with_capacity(OUTPUTS),
        notices: List::with_capacity(OUTPUTS),
        stock_ways: true,
        kept_lines: List::with_capacity(OUTPUTS),
        facts: 0,
        next: 0,
        pending_reads: Queue::with_capacity(OUTPUTS),
    };
    harness.client(client::Event::StartUnlinked { kept });
    harness.client(client::Event::SignIn { with: client::With::Transport });
    harness.client(client::Event::Up { up: client::Up::Served { served: true } });
    harness
}
pub(crate) fn signed_in(party: u64) -> Harness {
    let mut harness = started(List::with_capacity(EMPTY));
    harness.deliver(c::Delivery::Me(Box::new(me(party))));
    harness
}
impl Harness {
    /// The harness's clocks with the limits of the step a test calls.
    pub(crate) fn env<L>(&self, limits: L) -> Env<L> {
        let (now, wall) = (self.now, self.wall);
        Env { now, wall, limits }
    }
    fn event(&mut self, event: root::Event) {
        let env = self.env(root::Limits::new(self.limits.domain, self.limits.tools));
        let mut out = Queue::with_capacity(OUTPUTS);
        root::step(&mut self.root, &env, event, &mut out);
        self.outputs(out);
    }
    pub(crate) fn outputs(&mut self, mut out: Queue<root::Request>) {
        for _ in 0..out.len() {
            match out.pop().expect("counted root output") {
                root::Request::Unlinked {
                    request:
                        client::UnlinkedRequest::Down {
                            down: client::Down::Read { read, what: client::Readable::Jig(what) },
                        },
                } => {
                    let call = match self.serving {
                        Some(call) => call,
                        None => self.pending_reads.pop().expect("submitted read"),
                    };
                    if let alloc::collections::btree_map::Entry::Vacant(e) = self.reads.entry(call) {
                        e.insert((read, what));
                    } else {
                        self.extra_reads.entry(call).or_insert(Queue::with_capacity(OUTPUTS));
                        self.extra_reads.get_mut(&call).expect("read queue").push((read, what));
                    }
                }
                root::Request::Unlinked {
                    request:
                        client::UnlinkedRequest::Down {
                            down: client::Down::Read { read, what: what @ client::Readable::Family { .. } },
                        },
                } => {
                    let call = match self.serving {
                        Some(call) => call,
                        None => self.pending_reads.pop().expect("submitted family read"),
                    };
                    if self.stock_ways && crate::tests::way::catalog_read(&what).is_some() {
                        // Stock projects retain the existing template path and its fixtures.
                        let result =
                            crate::tests::way::catalog_page(temper_client_protocol_wire::v1::WaysState::Stock, false);
                        let previous = self.serving.replace(call);
                        self.client(client::Event::Up { up: client::Up::ReadDone { read, result } });
                        self.serving = previous;
                    } else {
                        assert!(self.family_reads.insert(call, (read, what)).is_none(), "one family read per call");
                    }
                }
                root::Request::Unlinked {
                    request: client::UnlinkedRequest::Down { down: client::Down::Open { watch, subject, .. } },
                } => {
                    self.watches.insert(watch, subject);
                }
                root::Request::Unlinked {
                    request: client::UnlinkedRequest::Down { down: client::Down::Close { watch } },
                } => {
                    let subject = self.watches.remove(&watch).expect("open watch closes");
                    self.closed.push(subject).expect("bounded closes");
                    self.client(client::Event::Up { up: client::Up::WatchEnded { watch, end: c::WatchEnd::Closed } });
                }
                root::Request::Printed { number, printed } => {
                    if self.json_calls.remove(&number) {
                        for document in [&printed.stdout, &printed.stderr] {
                            if !document.is_empty() {
                                unique_keys(document).expect("ctl JSON has unique keys in every object");
                            }
                        }
                    }
                    assert!(self.answers.insert(number, printed).is_none(), "answered exactly once");
                }
                root::Request::Unlinked {
                    request: client::UnlinkedRequest::Down { down: client::Down::Send { attempt, key, request, value } },
                } => {
                    let call = self.serving.unwrap_or(self.next);
                    self.sends.insert(call, (attempt, key, request));
                    if let Some(value) = value {
                        self.carried.insert(call, value);
                    }
                }
                root::Request::Unlinked {
                    request: client::UnlinkedRequest::Down { down: client::Down::Save { record } },
                } => {
                    let call = self.serving.unwrap_or(self.next);
                    self.saved.insert(call, record.key);
                }
                root::Request::WaitingForWays { line, .. } => self.notices.push(line).expect("bounded notices"),
                root::Request::Progress { line } => self.progress.push(line).expect("bounded progress lines"),
                root::Request::Kept { line } => {
                    self.kept_lines.push(line).expect("bounded recovery lines");
                }
                root::Request::Fact { .. } => self.facts = self.facts.checked_add(1).expect("bounded facts"),
                root::Request::Record { number, record } => {
                    self.records.insert(number, record);
                }
                root::Request::Client { .. } | root::Request::Unlinked { .. } | root::Request::Ready => {}
            }
        }
    }
    pub fn client(&mut self, event: client::Event) {
        self.event(root::Event::Client { event });
    }
    pub fn submit(&mut self, words: &[&str]) -> u32 {
        self.submit_value(words, None)
    }
    pub fn submit_value(&mut self, words: &[&str], value: Option<skein_lib::Secret>) -> u32 {
        let crate::jig::call::Parsed::Call { call, json } = parse(words).expect("fixture call") else {
            panic!("parsed call")
        };
        self.submit_prepared(call, json, value)
    }
    pub fn submit_prepared(
        &mut self,
        call: crate::jig::call::Call,
        json: bool,
        value: Option<skein_lib::Secret>,
    ) -> u32 {
        self.next = self.next.checked_add(1).expect("fixture calls fit");
        if call.tool == 1 {
            self.inbox_calls.insert(self.next);
        }
        if json {
            self.json_calls.insert(self.next);
        }
        let count = if (call.tool == crate::jig::rows::GOAL_START_AT && crate::jig::call::number(&call, 11).is_some())
            || crate::way::args::selects_ways(&call)
            || crate::table::TOOLS[usize::from(call.tool)].name == b"way list"
            || crate::table::TOOLS[usize::from(call.tool)].name == b"change show"
            || crate::table::TOOLS[usize::from(call.tool)].name == b"landing history"
            || crate::documents::owns(&call)
            || call.tool == crate::jig::rows::WORKER_LIST_AT
        {
            SINGLE_READ
        } else if crate::jig::call::waiting(crate::table::TOOLS[usize::from(call.tool)], &call) {
            0
        } else {
            match call.tool {
                1
                | 2
                | 4
                | 5
                | 6
                | 9..=15
                | crate::jig::rows::TASK_DECIDE_AT
                | crate::jig::rows::MEASURE_AT
                | crate::jig::rows::TAKE_AT
                | crate::jig::rows::HAND_BACK_AT
                | 31
                | crate::jig::rows::SETTINGS_AT
                | crate::jig::rows::SETTING_AT
                | crate::jig::rows::REVISION_AT
                | crate::jig::rows::REVISIONS_AT
                | crate::jig::rows::PROPOSAL_AT
                | crate::jig::rows::TASK_TEXT_AT
                | crate::jig::rows::TASK_NOTES_AT
                | crate::jig::rows::DEPLOYMENT_CENSUS_AT
                | crate::jig::rows::WORKER_LIST_AT..=crate::jig::rows::WORKER_REMOVE_AT
                | crate::jig::rows::WORKER_PAUSE_AT..=crate::jig::rows::WORKER_RESUME_AT
                | crate::jig::rows::MILESTONE_LIST_AT
                | crate::jig::rows::GOAL_SHOW_AT
                | crate::jig::rows::MILESTONE_SHOW_AT
                | crate::jig::rows::MILESTONE_WHOLE_AT
                | crate::jig::rows::ROLE_LIST_AT
                | crate::jig::rows::ROLE_SHOW_AT
                | crate::jig::rows::FINDING_FILE_AT
                | crate::jig::rows::FINDING_HAND_AT
                | crate::jig::rows::FINDING_SHOW_AT
                | crate::jig::rows::ROLE_TALK_AT
                | crate::jig::rows::PROJECT_SHOW_AT => SINGLE_READ,
                3 => {
                    if crate::jig::call::number(&call, 2).is_some() {
                        COMPOSITE_READS
                    } else {
                        SINGLE_READ
                    }
                }
                _ => 0,
            }
        };
        for _ in 0..count {
            self.pending_reads.push(self.next);
        }
        self.event(root::Event::Call { number: self.next, call, json, value });
        self.next
    }
    pub fn deliver(&mut self, delivery: c::Delivery) {
        self.client(client::Event::Up {
            up: client::Up::Watched { watch: Token::new(0), event: c::WatchEvent::Delivered(delivery) },
        });
    }
    pub fn serve(&mut self, call: u32, result: c::ReadResult) {
        self.serve_readout(call, client::Readout::Jig(result));
    }
    pub fn serve_readout(&mut self, call: u32, result: client::Readout) {
        let token = match self.reads.remove(&call) {
            Some((token, _)) => token,
            None => self.family_reads.remove(&call).expect("the call read once").0,
        };
        if let Some(reads) = self.extra_reads.get_mut(&call)
            && let Some(next) = reads.pop()
        {
            self.reads.insert(call, next);
        }
        self.serving = Some(call);
        self.client(client::Event::Up { up: client::Up::ReadDone { read: token, result } });
        self.serving = None;
    }
    pub fn answer(&mut self, call: u32) -> Option<crate::jig::Printed> {
        if self.inbox_calls.contains(&call) {
            for _ in 0..self.limits.tools.rows {
                let Some((_, c::Read::Question { .. })) = self.reads.get(&call) else { break };
                self.serve(call, c::ReadResult::None(c::ReadNone::Unknown));
            }
        }
        if !self.reads.contains_key(&call) && self.copy_requested(call).is_some() {
            // Ordinary fixture tasks have no copy. A copy fixture serves its record explicitly.
            self.serve_no_copy(call);
        }
        self.answers.remove(&call)
    }
    pub fn copy_requested(&self, call: u32) -> Option<u64> {
        use temper_client_protocol_wire::{self as wire, v1 as w};
        let (_, client::Readable::Family { record, .. }) = self.family_reads.get(&call)? else { return None };
        let reading = wire::decode_reading(&record.bytes, &w::CEILINGS)?;
        let w::Read::TaskDetails(read) = reading.read else { return None };
        Some(read.task)
    }
    pub fn serve_no_copy(&mut self, call: u32) {
        assert!(self.copy_requested(call).is_some());
        assert!(!self.reads.contains_key(&call), "serve the jig read first");
        self.serve_readout(call, client::Readout::Family { family: temper_client_protocol_wire::FORGE, record: None });
    }
}
pub(crate) fn kept(prefix: u32) -> List<skein_lib::RequestRecord<client::Held>> {
    let mut kept = List::with_capacity(KEPT);
    kept.push(skein_lib::RequestRecord {
        key: KEPT_KEY,
        scope: PARTY,
        first_sent: None,
        request: client::Held {
            key: client::Key { asker: root::RUNNER.asker(), number: (u64::from(prefix) << 32u32) | 1 },
            request: client::Ask::Jig(Box::new(c::Ask::Stop {
                project: PROJECT,
                task: TASK,
                reason: jig_client::contract::Text::new(Box::from(b"Parking the task".as_slice()), u32::MAX)
                    .expect("fixture reason fits"),
            })),
        },
    })
    .expect("one kept request");
    kept
}

/// A nonzero delegation depth makes that authority field observable.
const AUTHORITY_DEPTH: u32 = 1;
/// One entry exercises each independently bounded authority collection.
const AUTHORITY_ENTRIES: u32 = 1;
pub(crate) fn bounded_offer(beyond: c::Beyond) -> c::Admission {
    let authority = c::AuthorityDocument::complete(c::Authority {
        models: None,
        tools: 5,
        grants: List::with_capacity(EMPTY),
        delegation: c::Delegation { kinds: List::with_capacity(EMPTY), tasks: 3, depth: AUTHORITY_DEPTH },
        spend: 17,
        deadline: None,
        notes: 2,
        note_resources: List::with_capacity(EMPTY),
    });
    let mut grants = List::with_capacity(AUTHORITY_ENTRIES);
    grants
        .push(c::Grant {
            connector: 4,
            kind: 2,
            pattern: c::Pattern {
                segments: List::with_capacity(EMPTY),
                last: c::PatternEnd::Open(Box::from(b"src".as_slice())),
            },
        })
        .expect("one held grant");
    c::Admission::Bounded {
        within: c::Bounds::Amend {
            budget_left: 19,
            grants,
            implications: List::with_capacity(EMPTY),
            authority: Box::new(authority.clone()),
            ceiling: Box::new(authority),
        },
        beyond,
    }
}

/// Two path segments are needed to exercise joining without cutting either.
const PATH_SEGMENTS: u32 = 2;
/// One resource suffices to route an owner part through the application's words.
const RESOURCES: u32 = 1;
pub(crate) fn long_resource(task: &mut c::Task) {
    let path = long_path();
    task.resources = List::with_capacity(RESOURCES);
    task.resources
        .push(c::ResourceLine {
            part: c::Part { connector: 4, kind: c::PartKind::Resource, key: c::PartKey::Path(path) },
            kind: 2,
            taken: false,
            holder: None,
            writer: None,
            writer_lost: false,
        })
        .expect("one owner resource");
}

pub(crate) fn long_path() -> List<Box<[u8]>> {
    let mut words = skein_lib::Writer::new(usize::try_from(LONG_WORDS).expect("fixture size"));
    for _ in 0..LONG_WORDS {
        words.put(b"x").expect("fixture length");
    }
    let mut path = List::with_capacity(PATH_SEGMENTS);
    path.push(Box::from(b"src".as_slice())).expect("first segment");
    path.push(words.finish()).expect("long segment");
    path
}

/// Start one read of the common waiting goal before its answer is supplied.
pub(crate) fn task_read() -> (Harness, u32, c::Task) {
    let (root, call) = read_call(TASK_CALL);
    (root, call, waiting_goal())
}
/// The same task is requested in JSON without repeating its command.
pub(crate) const TASK_JSON_CALL: &[&str] = &[TASK_CALL[0], TASK_CALL[1], TASK_CALL[2], "--json"];

pub(crate) fn read_call(argv: &[&str]) -> (Harness, u32) {
    let mut root = signed_in(PARTY);
    let call = root.submit(argv);
    (root, call)
}
/// Distinct from every application's allocated owner.
pub(crate) const UNKNOWN_ASKER: client::Asker = client::Asker(999);
/// A stable stored request's engine key, unrelated to its client call prefix.
const KEPT_KEY: skein_lib::RequestKey = [9; 16];
/// One slot per row and form; fewer omits decide's second form.
pub(super) fn tool_forms() -> u32 {
    let mut forms = 0_u32;
    for tool in crate::table::TOOLS {
        forms = forms.checked_add(u32::try_from(tool.forms.len()).expect("form count")).expect("table forms fit");
    }
    forms
}
/// Exactly one example exercises each row and form; zero misses it entirely.
pub(super) const EXAMPLES_PER_FORM: u32 = 1;
/// One missing byte exercises the first refused destination; zero would fit.
pub(super) const HELP_SHORTFALL: usize = 1;
/// Refusing an output must publish no bytes; any positive count is partial help.
pub(super) const NO_HELP_BYTES: usize = 0;
/// Measure help inside its window, then fill an exact-length writer.
pub(super) fn help(tool: Option<u8>) -> Box<[u8]> {
    let mut measured = skein_lib::Writer::new(usize::try_from(crate::limits::TEXT).expect("text fits usize"));
    crate::help::text(tool, &mut measured).expect("help fits its window");
    let mut exact = skein_lib::Writer::new(measured.written());
    crate::help::text(tool, &mut exact).expect("help fits its measured length");
    exact.finish()
}
/// A row's usage lines, sharing help's text bound.
pub(super) fn usage(tool: &crate::jig::table::Tool) -> Box<[u8]> {
    let mut measured = skein_lib::Writer::new(usize::try_from(crate::limits::TEXT).expect("text fits usize"));
    crate::jig::help::usage(tool, &mut measured).expect("usage fits its window");
    let mut exact = skein_lib::Writer::new(measured.written());
    crate::jig::help::usage(tool, &mut exact).expect("usage fits its measured length");
    exact.finish()
}

mod reads;
pub(crate) use reads::*;

mod acts;
pub(crate) use acts::*;
mod waits;
pub(crate) use waits::*;

mod adopt;
pub(crate) use adopt::*;
mod digest;
pub(crate) use digest::*;

mod accounts;
pub(crate) use accounts::*;

mod choices;
pub(crate) use choices::*;
mod dependencies;
pub(crate) use dependencies::*;

pub(super) fn selected_help(selection: crate::help::Selection) -> Box<[u8]> {
    let mut measured = skein_lib::Writer::new(usize::try_from(crate::limits::TEXT).expect("text fits"));
    crate::help::selected(selection, &mut measured).expect("help fits window");
    let mut exact = skein_lib::Writer::new(measured.written());
    crate::help::selected(selection, &mut exact).expect("measured help");
    exact.finish()
}

mod task_text;
pub(crate) use task_text::{source_chunk, source_show, source_summary, source_task};

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary test collections check printed commands with shared placeholder substitutions"
)]
pub(crate) fn substitute(call: &str) -> Vec<String> {
    let mut words = Vec::new();
    for word in call.split_whitespace() {
        // CHANGE... stands for one or more named amendment controls.
        if word == "CHANGE..." {
            words.extend([String::from("--priority"), String::from("1")]);
        } else if word == "TEXT" || word == "REASON" {
            words.push(String::from("word"));
        } else if word.bytes().all(|byte| byte.is_ascii_uppercase()) {
            words.push(String::from("1"));
        } else if word.starts_with('t') && word.ends_with("/K") {
            words.push(word.replace("/K", "/1"));
        } else {
            words.push(word.into());
        }
    }
    words
}

/// Every pointer in a run's waiting explanation names an available command (client/ctl/results.md, 1).
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary test collections check printed commands with shared placeholder substitutions"
)]
pub(crate) fn wait_commands(text: &[u8], commands: &[&str], program_login: &[u8]) {
    let text = core::str::from_utf8(text).expect("printed UTF-8");
    for command in commands {
        assert!(text.contains(command), "missing command {command}: {text}");
        if let Some(page) = command.strip_prefix("temper help ") {
            assert!(temper_docs::find(page.as_bytes()).is_some(), "missing help page {page}");
        } else if command.starts_with("temper program-login ") {
            assert!(command.as_bytes().starts_with(program_login), "program login prefix: {command}");
            assert_eq!(command.as_bytes().strip_prefix(program_login), Some(b" NAME".as_slice()));
        } else {
            let words = substitute(command);
            let argv: Vec<&str> = words.iter().map(String::as_str).collect();
            let parsed = parse(&argv);
            assert!(parsed.is_ok(), "{command}: {parsed:?}");
        }
    }
}

/// A program declaration can be sent only after its provider's ways arrive.
pub(crate) fn offer_programs(root: &mut Harness) {
    let mut me = me(PARTY);
    me.providers = provider_offers();
    root.deliver(c::Delivery::Me(Box::new(me)));
}

mod drafts;
pub(crate) use drafts::*;
