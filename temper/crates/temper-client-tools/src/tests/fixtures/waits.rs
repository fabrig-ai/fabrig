//! Live facts shared by conditions, digests and wait stories.
use super::*;
pub(crate) use temper_fixtures::tool_documents::{
    ANSWER_DEFERRAL_JSON, BUDGET_QUESTION, ENDED_PHASES, LIVE_PHASES, ONE_NEED, OTHER_PROJECT, OWN_QUESTION,
    OWN_QUESTION_BOUND, POLICY_ROLE, QUESTION_ANSWERER, QUESTION_SINCE, QUESTION_TASK, budget_deferral, inbox_counts,
    owner_inbox_counts, party_wait, question_to_task, task_in,
};
pub(crate) fn chat_at(task: u64, stage: c::RunStage, work: Option<c::ChipWork>) -> client::Latest {
    documents::chat_at(goal(task, c::WaitsOn::Nothing), stage, work)
}
pub(crate) fn ended_chat(phase: c::Phase) -> client::Latest {
    documents::ended_chat(chat_at(TASK, c::RunStage::Idle, None), phase)
}
pub(crate) fn waiting_goal() -> c::Task {
    documents::waiting_goal(goal(TASK, documents::descendant_waits_on()))
}
pub(crate) fn holds(
    condition: crate::jig::subject::Condition,
    latest: &client::Latest,
    me: Option<&c::Me>,
) -> Option<bool> {
    crate::jig::conditions::holds(&condition, &crate::jig::conditions::Facts { subject: latest, me })
}

pub(crate) use temper_fixtures::tool_documents::{chip_phase, owner_tree_at, tree_at};

pub(crate) const WAIT_TASK: &[&str] = TASK_CALL;
pub(crate) const WAIT_TREE: &[&str] = &["task", "tree", TASK_CALL[2]];
pub(crate) const WAIT_RUN: &[&str] = &["task", "run", TASK_CALL[2]];
pub(crate) const WAIT_ME: &[&str] = ME_CALL;
pub(crate) const WAIT_INBOX: &[&str] = INBOX_CALL;
pub(crate) const WAIT_TASKS: &[&str] = TASKS_CALL;
/// One second exposes before/at deadline behavior without any real-time wait.
pub(crate) const WAIT_SPAN: skein_lib::Duration = skein_lib::Duration::from_secs(1);
pub(crate) const SHORT_TIMEOUT: &[&str] = &["--timeout", "1s"];
/// No engine watch opened for an application remains after the calls finish.
pub(crate) const NO_APPLICATION_WATCHES: usize = 0;
/// Two callers exercise independent handles on the same client watch.
pub(crate) const SHARED_APPLICATION_WATCHES: usize = 1;
pub(crate) fn task_watch() -> client::Watchable {
    client::Watchable::Jig(c::Subject::Task { task: TASK })
}
pub(crate) fn waiting_call(argv: &[&str], flags: &[&str]) -> (Harness, u32) {
    let mut root = signed_in(PARTY);
    let argv = extended(argv, flags);
    let argv = extended(
        argv.as_slice(),
        if argv.as_slice().contains(&"--since") || argv.as_slice().contains(&"--until") {
            &["--json"]
        } else {
            &["--until", "changed", "--json"]
        },
    );
    let call = root.submit(argv.as_slice());
    (root, call)
}
pub(crate) fn delivery(latest: client::Latest) -> c::Delivery {
    let client::Latest::Jig(delivery) = latest else { panic!("jig fixture") };
    delivery
}
pub(crate) fn parked() -> c::Delivery {
    delivery(chat_at(TASK, c::RunStage::Idle, None))
}
pub(crate) fn writing_chat() -> c::Delivery {
    delivery(chat_at(TASK, c::RunStage::Running { attempt: ATTEMPT }, Some(c::ChipWork::Writing)))
}
pub(crate) fn task_digest(delivery: &c::Delivery) -> crate::jig::digest::Digest {
    crate::jig::digest::part(&crate::jig::render::Part::delivery(delivery).expect("subject"), &limits())
}
pub(crate) fn json_has(printed: &crate::jig::Printed, expected: &[u8]) -> bool {
    has(printed, expected)
}
pub(crate) fn has(printed: &crate::jig::Printed, expected: &[u8]) -> bool {
    skein_lib::bytes::find(&printed.stdout, expected).is_some()
}
impl Harness {
    pub(crate) fn fire(&mut self) {
        let env = self.env(root::Limits::new(self.limits.domain, self.limits.tools));
        let mut out = Queue::with_capacity(OUTPUTS);
        root::fire(&mut self.root, &env, &mut out);
        self.outputs(out);
    }
    pub(crate) fn watch_event(&mut self, wanted: &client::Watchable, event: c::WatchEvent) {
        let token = self.watch_token(wanted);
        self.client(client::Event::Up { up: client::Up::Watched { watch: token, event } });
    }
}
impl Harness {
    pub(crate) fn wait_since(&mut self, argv: &[&str], flags: &[&str], digest: &[u8]) -> u32 {
        let argv = extended(argv, flags);
        let mut words = List::with_capacity(WORDS);
        for word in &argv {
            words.push(word.as_bytes()).expect("wait words");
        }
        for word in [b"--since".as_slice(), digest, b"--json".as_slice()] {
            words.push(word).expect("since words");
        }
        let crate::jig::call::Parsed::Call { call, json } = crate::table::parse(words.as_slice()).expect("wait call")
        else {
            panic!("parsed wait")
        };
        self.submit_call(call, json)
    }
}
pub(crate) struct WaitCase {
    pub argv: &'static [&'static str],
    pub watch: client::Watchable,
    pub delivery: c::Delivery,
    pub read_digest: Box<[u8]>,
}
/// Each of the six generic subjects has its own common document form.
const WAIT_SUBJECTS: usize = 6;
pub(crate) fn wait_cases(root: &mut Harness) -> [WaitCase; WAIT_SUBJECTS] {
    let call = root.submit(ME_JSON_CALL);
    let me = root.answer(call).expect("shared me read");
    let (_, inbox) = inbox_first_window(OVER_WINDOW);
    let argv = extended(INBOX_CALL, &["--json"]);
    let call = root.submit(argv.as_slice());
    root.serve(call, inbox_rows(c::InboxReadGroup::Needs, SHORT_WINDOW, false));
    root.serve(call, inbox_rows(c::InboxReadGroup::Updates, WINDOW_UPDATES, false));
    root.deliver_subject(&inbox_watch(), c::Delivery::Inbox(Box::new(inbox.clone())));
    let inbox_read = root.answer(call).expect("inbox read");
    let (tasks, watched) = tasks_first_window(OVER_WINDOW, true);
    let task = goal(TASK, waiting_on_me());
    let argv = extended(TASKS_CALL, &["--json"]);
    let call = root.submit(argv.as_slice());
    root.serve(call, c::ReadResult::Value(c::ReadValue::Tasks(Box::new(tasks))));
    let tasks_read = root.answer(call).expect("tasks read");
    let argv = extended(TASK_CALL, &["--tree", "--json"]);
    let call = root.submit(argv.as_slice());
    root.serve(call, task_result(task.clone()));
    root.deliver_subject(
        &client::Watchable::Jig(c::Subject::Tree { task: TASK, window: crate::limits::ROWS }),
        c::Delivery::Tree(Box::new(composite_tree())),
    );
    let tree_read = root.answer(call).expect("composite read");
    let argv = extended(RUN_CALL, &["--json"]);
    let call = root.submit(argv.as_slice());
    root.deliver_run(no_provisional());
    let run_read = root.answer(call).expect("run read");
    let query = crate::jig::runner::reads::task_query(&call_of(TASKS_CALL), &super::me(PARTY)).expect("task query");
    [
        WaitCase {
            argv: WAIT_ME,
            watch: client::Watchable::Jig(c::Subject::Me),
            delivery: c::Delivery::Me(Box::new(super::me(PARTY))),
            read_digest: last_digest(&me.stdout),
        },
        WaitCase {
            argv: WAIT_INBOX,
            watch: client::Watchable::Jig(c::Subject::Inbox {
                window: crate::limits::ROWS,
                project: None,
                parts: List::with_capacity(0),
            }),
            delivery: c::Delivery::Inbox(Box::new(inbox)),
            read_digest: last_digest(&inbox_read.stdout),
        },
        WaitCase {
            argv: WAIT_TASKS,
            watch: client::Watchable::Jig(c::Subject::Tasks { query, window: crate::limits::ROWS }),
            delivery: c::Delivery::Tasks(Box::new(watched)),
            read_digest: last_digest(&tasks_read.stdout),
        },
        WaitCase {
            argv: WAIT_TASK,
            watch: task_watch(),
            delivery: c::Delivery::Task(Box::new(task.clone())),
            read_digest: first_digest(&tree_read.stdout),
        },
        WaitCase {
            argv: WAIT_TREE,
            watch: client::Watchable::Jig(c::Subject::Tree { task: TASK, window: crate::limits::ROWS }),
            delivery: c::Delivery::Tree(Box::new(composite_tree())),
            read_digest: last_digest(&tree_read.stdout),
        },
        WaitCase {
            argv: WAIT_RUN,
            watch: client::Watchable::Jig(c::Subject::Run { task: TASK, turn: None, offset: 0 }),
            delivery: no_provisional(),
            read_digest: last_digest(&run_read.stdout),
        },
    ]
}
fn call_of(argv: &[&str]) -> crate::jig::call::Call {
    let crate::jig::call::Parsed::Call { call, .. } = parse(argv).expect("fixture call") else { panic!("call") };
    call
}
pub(crate) fn changed_delivery(delivery: c::Delivery) -> c::Delivery {
    documents::changed_delivery(delivery, LONG_WORDS)
}

/// Digest fields are sixteen hex digits; smaller would omit part of the hash.
const DIGEST_DIGITS: usize = 16;
pub(crate) fn last_digest(bytes: &[u8]) -> Box<[u8]> {
    let field = b"\"digest\":\"";
    let mut start = None;
    for (at, window) in bytes.windows(field.len()).enumerate() {
        if window == field {
            start = Some(at.checked_add(field.len()).expect("field range"));
        }
    }
    let start = start.expect("read's subject digest");
    bytes[start..start.checked_add(DIGEST_DIGITS).expect("digest range")].into()
}

fn first_digest(bytes: &[u8]) -> Box<[u8]> {
    let field = b"\"digest\":\"";
    let start =
        skein_lib::bytes::find(bytes, field).expect("task part digest").checked_add(field.len()).expect("field range");
    bytes[start..start.checked_add(DIGEST_DIGITS).expect("digest range")].into()
}

pub(crate) fn plain_wait(flags: &[&str]) -> (Harness, u32) {
    let mut root = signed_in(PARTY);
    let argv = extended(WAIT_TASK, flags);
    let argv = extended(
        argv.as_slice(),
        if argv.as_slice().contains(&"--since") || argv.as_slice().contains(&"--until") {
            &[]
        } else {
            &["--until", "changed"]
        },
    );
    let call = root.submit(argv.as_slice());
    (root, call)
}
pub(crate) fn appended(bytes: &[u8], line: &[u8]) -> Box<[u8]> {
    let mut out = skein_lib::Writer::new(bytes.len().checked_add(line.len()).expect("expected text fits"));
    out.put(bytes).expect("subject text");
    out.put(line).expect("wait line");
    out.finish()
}
pub(crate) fn parked_task() -> c::Task {
    let c::Delivery::Task(task) = parked() else { panic!("parked task") };
    *task
}

/// Activity number of the follow-up in the `replied` story (temper/docs/design/client/ctl/tools-waiting.md, 1).
pub(crate) const REPLY_WAIT_FOLLOW_UP: u64 = 24;
pub(crate) fn reply_wait_words(by: c::Requester, seen: bool) -> List<c::UnreadWords> {
    const WORDS: &[u8] = b"And the tests?";
    let mut unread = List::with_capacity(ONE_NEED);
    unread
        .push(c::UnreadWords {
            message: REPLY_WAIT_FOLLOW_UP,
            by,
            at: Wall::EPOCH,
            seen,
            head: c::Text::new(WORDS.into(), crate::limits::TEXT).expect("bounded follow-up"),
            bytes: u32::try_from(WORDS.len()).expect("follow-up bytes"),
        })
        .expect("one follow-up");
    unread
}

pub(crate) const UNTIL_ENDED: &[&str] = &["--until", "ended"];
pub(crate) const UNTIL_REPLIED: &[&str] = &["--until", "replied"];
pub(crate) const UNTIL_RUNNING: &[&str] = &["--until", "phase:running"];
pub(crate) const UNTIL_WAITING_ON_ME: &[&str] = &["--until", "waiting-on-me"];
pub(crate) fn tree_watch() -> client::Watchable {
    client::Watchable::Jig(c::Subject::Tree { task: TASK, window: crate::limits::ROWS })
}
pub(crate) fn run_watch() -> client::Watchable {
    client::Watchable::Jig(c::Subject::Run { task: TASK, turn: None, offset: 0 })
}
pub(crate) fn ended_task(phase: c::Phase) -> c::Task {
    let c::Delivery::Task(task) = delivery(ended_chat(phase)) else { panic!("ended task") };
    *task
}
pub(crate) fn finishing_call() -> (Harness, u32) {
    let (mut root, call) = waiting_call(WAIT_TASK, UNTIL_ENDED);
    root.end(call, &task_watch(), c::WatchEnd::SubjectEnded);
    (root, call)
}
pub(crate) fn met_json(read: &[u8]) -> Box<[u8]> {
    appended(&appended(b"{\"task\":", read), b",\"met\":true}")
}
impl Harness {
    pub(crate) fn watch_token(&self, wanted: &client::Watchable) -> Token {
        if *wanted == client::Watchable::Jig(c::Subject::Me) {
            return Token::new(0);
        }
        for (token, subject) in &self.watches {
            if subject == wanted {
                return *token;
            }
        }
        panic!("open subject")
    }
    pub(crate) fn end(&mut self, call: u32, wanted: &client::Watchable, end: c::WatchEnd) -> Token {
        let watch = self.watch_token(wanted);
        if watch != Token::new(0) {
            self.watches.remove(&watch).expect("engine ended watch");
        }
        self.serving = Some(call);
        self.client(client::Event::Up { up: client::Up::WatchEnded { watch, end } });
        self.serving = None;
        watch
    }
    pub(crate) fn final_delivery(&mut self, call: u32, task: c::Task) {
        self.serving = Some(call);
        self.deliver_subject(&task_watch(), c::Delivery::Task(Box::new(task)));
        self.serving = None;
    }
}

/// Only the runner's shared me fits; a task handle must hit the client's limit.
pub(crate) const SHARED_HANDLES: u32 = 1;

pub(crate) fn signed_in_with_handle_limit() -> Harness {
    let mut limits = limits_root();
    limits.domain.client.domain.handles = SHARED_HANDLES;
    let mut root = started_with_limits(List::with_capacity(EMPTY), SEED, false, limits);
    root.deliver(c::Delivery::Me(Box::new(me(PARTY))));
    root
}
