use crate::tests::fixtures as f;
use jig_client::contract::{
    self as c, AtBound, EscalationHolder as Holder, Unbounded, WaitKind as Kind, WaitObject as Object, waits::Bound,
};
use skein_lib::{List, Wall};
use temper_client_protocol_wire::waits::{
    CHANGE_CHECKING, CHANGE_READY, COPY_LANDING, LANDING_ANCESTRY, THING_ENTRY, THING_LANDING_MAKE, THING_OFFER,
    THING_PULL, THING_TASK, THING_TRAIN_RETRY,
};

pub(super) const DESCENDANT_JSON: &[u8] = br#""wait":{"task":44,"kind":"party","object":{"entry":{"kind":"question","number":3,"at":{"person":73}}},"since":1792854120000000000,"bound":{"at":1792882920000000000,"then":"pass_up"},"hears":{"person":73}}"#;
const SOONER: Wall = Wall::from_nanos(1_792_868_520_000_000_000);

// The answerer and dependency in the sample in client/ctl/results.md, 1.
const ANSWERER: u64 = f::QUESTION_ANSWERER;
const DEPENDENCY: u64 = 17;
const RESOURCE_HOLDER: u64 = 7;
const DELEGATE: u64 = 22;

#[test]
fn task_summary_uses_the_supplied_nearest_even_if_its_wait_is_not_listed() {
    let mut task = f::waiting_goal();
    task.wait_count = 1; // The goal's one own wait is outside the supplied lines.
    task.nearest = Some(c::Nearest { kind: Kind::News, at: SOONER, then: AtBound::Hold });
    let text = read(task.clone(), false);
    assert!(f::has(&text, "\nwaiting on: you: question 3 of task 44 · 1 waiting · since 2026-10-24 15:02 UTC · news holds at 2026-10-24 19:02 UTC\nwaits: 1\n  … 1 more\n".as_bytes()));
    let json = read(task, true);
    f::unique_keys(&json.stdout).expect("valid task JSON");
    for field in [
        DESCENDANT_JSON,
        br#""nearest":{"at":1792868520000000000,"then":"hold","kind":"news"}"#,
        br#""waits":[],"wait_count":1"#,
    ] {
        assert!(f::has(&json, field), "{json:?}");
    }
}

#[test]
fn a_task_waits_block_prints_waits_in_document_order() {
    let question = f::question_to_task(f::TASK);
    let mut task = task_showing_question(&question);
    let at = f::OWN_QUESTION_BOUND;
    let mut dependency = wait(
        Kind::Dependency,
        Object::Task(DEPENDENCY),
        Bound::None(Unbounded::NoDeadline),
        Some(Holder::Task(ANSWERER)),
    );
    dependency.since = Wall::from_nanos(1_795_499_400_000_000_000);
    let room = wait(
        Kind::Room,
        Object::Procedure {
            step: CHANGE_CHECKING,
            things: list([c::Thing { what: THING_ENTRY, number: 7, owner: Some(51) }]),
        },
        Bound::None(Unbounded::Behind(51)),
        None,
    );
    let step = wait(
        Kind::Step,
        Object::Procedure {
            step: LANDING_ANCESTRY,
            things: list([c::Thing { what: THING_TASK, number: 15090, owner: None }]),
        },
        Bound::At { at, then: AtBound::Hold },
        None,
    );
    task.waits = list([question, dependency, room, step]);
    task.wait_count = task.waits.len();
    f::check_golden("task_own_waits", &read(task.clone(), false).stdout);
    let json = read(task, true);
    let expected = br#""waits":[{"task":41,"kind":"question","object":{"question":{"number":228316,"answerer":34}},"since":1795500420000000000,"bound":{"at":1795507620000000000,"then":"pass_up"},"hears":{"task":34}},{"task":41,"kind":"dependency","object":{"task":17},"since":1795499400000000000,"bound":{"none":"no_deadline"},"hears":{"task":34}},{"task":41,"kind":"room","object":{"procedure":{"step":106,"things":[{"what":1,"number":7,"owner":51}]}},"since":1792854120000000000,"bound":{"none":{"behind":51}},"hears":null},{"task":41,"kind":"step","object":{"procedure":{"step":210,"things":[{"what":2,"number":15090,"owner":null}]}},"since":1792854120000000000,"bound":{"at":1795507620000000000,"then":"hold"},"hears":null}],"wait_count":4"#;
    assert!(f::has(&json, expected), "{json:?}");
}

// The holder, asker and walls from the received example in client/ctl/results.md, 1.
const RECEIVER: u64 = 21_405;
const ASKER: u64 = 24_170;
const RECEIVED_QUESTION: u64 = 248_985;
const OTHER_QUESTION: u64 = 248_984;
const RECEIVED_TOTAL: u32 = 4; // Two rows fit; two more are outside the document's lines.

#[test]
fn held_questions_follow_own_waits_in_document_order() {
    let mut task = task_with_received_questions();
    let own = f::question_to_task(RECEIVER);
    task.waits_on = c::WaitsOn::Question { number: f::OWN_QUESTION };
    task.wait = Some(own.clone());
    task.nearest = Some(c::Nearest { at: f::OWN_QUESTION_BOUND, then: AtBound::PassUp, kind: Kind::Question });
    task.waits = list([own]);
    task.wait_count = task.waits.len();
    let text = read_receiver(task, false);
    let received = concat!(
        "\nreceived: 2\n",
        "  question 248985 from task 24170 · since 2026-11-29 09:02 UTC · passes up at 2026-11-29 11:02 UTC · hears task 21405 · deferred since 2026-11-29 09:20 UTC: waiting for the answer to question 248962, because the user rules on the budget\n",
        "  question 248984 from task 41 · since 2026-11-29 09:12 UTC · passes up at 2026-11-29 11:12 UTC · hears task 21405\n",
    );
    let expected = skein_lib::bytes::concat(&[b"\nwaits: 1\n", OWN_QUESTION_ROW.as_bytes(), received.as_bytes()]);
    assert!(f::has(&text, &expected), "{text:?}");
}

#[test]
fn held_questions_end_with_the_number_not_listed() {
    let mut task = task_with_received_questions();
    task.received_count = RECEIVED_TOTAL;
    let text = read_receiver(task, false);
    assert!(f::has(&text, b"\nwaiting on: Nothing awaited\nreceived: 4\n"), "{text:?}");
    assert!(f::has(&text, " · hears task 21405\n  … 2 more\n".as_bytes()), "{text:?}");
}

#[test]
fn held_questions_are_json_waits_with_the_total_count() {
    let mut task = task_with_received_questions();
    task.received_count = RECEIVED_TOTAL;
    let json = read_receiver(task, true);
    f::unique_keys(&json.stdout).expect("valid task JSON");
    let expected = br#""wait":null,"nearest":null,"waits":[],"wait_count":0,"received":[{"task":24170,"kind":"question","object":{"question":{"number":248985,"answerer":21405}},"since":1795942920000000000,"bound":{"at":1795950120000000000,"then":"pass_up"},"hears":{"task":21405},"deferral":{"until":{"answer":248962},"words":"the user rules on the budget","since":1795944000000000000}},{"task":41,"kind":"question","object":{"question":{"number":248984,"answerer":21405}},"since":1795943520000000000,"bound":{"at":1795950720000000000,"then":"pass_up"},"hears":{"task":21405}}],"received_count":4"#;
    assert!(f::has(&json, expected), "{json:?}");
}

fn task_with_received_questions() -> c::Task {
    let mut task = f::goal(RECEIVER, c::WaitsOn::Nothing);
    let ask = |task, number, since, at| c::Wait {
        task,
        kind: Kind::Question,
        object: Object::Question { number, answerer: RECEIVER },
        since: Wall::from_nanos(since),
        bound: Bound::At { at: Wall::from_nanos(at), then: AtBound::PassUp },
        hears: Some(Holder::Task(RECEIVER)),
        deferral: None,
    };
    let mut deferred = ask(ASKER, RECEIVED_QUESTION, 1_795_942_920_000_000_000, 1_795_950_120_000_000_000);
    let mut deferral = f::budget_deferral(c::DeferUntil::Answer { question: f::BUDGET_QUESTION });
    deferral.since = Wall::from_nanos(1_795_944_000_000_000_000);
    deferred.deferral = Some(deferral);
    let other = ask(f::TASK, OTHER_QUESTION, 1_795_943_520_000_000_000, 1_795_950_720_000_000_000);
    task.received = list([deferred, other]);
    task.received_count = task.received.len();
    task
}

fn read_receiver(task: c::Task, json: bool) -> crate::jig::Printed {
    let argv = f::extended(&["task", "show", "21405"], if json { &["--json"] } else { &[] });
    f::read_answer(argv.as_slice(), f::task_result(task))
}

const FIRST_QUESTION: &str = "waiting on: Waiting for an answer to its question 228316 · since 2026-11-24 06:07 UTC · passes up at 2026-11-24 08:07 UTC";
const OWN_QUESTION_ROW: &str =
    "  question 228316 to task 34 · since 2026-11-24 06:07 UTC · passes up at 2026-11-24 08:07 UTC · hears task 34";
const REVIEW_TASK: u64 = 17;
const REVIEW_AT: Wall = Wall::from_nanos(1_795_511_220_000_000_000);

#[test]
fn a_deferral_ends_the_first_wait_and_its_row() {
    for (until, when) in [
        (c::DeferUntil::Answer { question: f::BUDGET_QUESTION }, "waiting for the answer to question 248962"),
        (c::DeferUntil::Task { task: REVIEW_TASK }, "waiting for task 17 to end"),
        (c::DeferUntil::At { at: REVIEW_AT }, "waiting until 2026-11-24 09:07 UTC"),
    ] {
        let text = read(task_with_deferral(f::budget_deferral(until)), false);
        let tail = skein_lib::bytes::concat(&[
            " · deferred since 2026-11-24 06:19 UTC: ".as_bytes(),
            when.as_bytes(),
            b", because the user rules on the budget\n",
        ]);
        let expected = skein_lib::bytes::concat(&[
            b"\n",
            FIRST_QUESTION.as_bytes(),
            &tail,
            b"waits: 1\n",
            OWN_QUESTION_ROW.as_bytes(),
            &tail,
        ]);
        assert!(f::has(&text, &expected), "{text:?}");
    }
}

#[test]
fn a_deferral_is_json_on_both_task_wait_fields() {
    const WAIT: &[u8] = br#"{"task":41,"kind":"question","object":{"question":{"number":228316,"answerer":34}},"since":1795500420000000000,"bound":{"at":1795507620000000000,"then":"pass_up"},"hears":{"task":34}"#;
    for (until, deferral) in [
        (c::DeferUntil::Answer { question: f::BUDGET_QUESTION }, f::ANSWER_DEFERRAL_JSON),
        (
            c::DeferUntil::Task { task: REVIEW_TASK },
            br#""deferral":{"until":{"task":17},"words":"the user rules on the budget","since":1795501140000000000}"#,
        ),
        (
            c::DeferUntil::At { at: REVIEW_AT },
            br#""deferral":{"until":{"at":1795511220000000000},"words":"the user rules on the budget","since":1795501140000000000}"#,
        ),
    ] {
        let json = read(task_with_deferral(f::budget_deferral(until)), true);
        f::unique_keys(&json.stdout).expect("valid task JSON");
        let wait = skein_lib::bytes::concat(&[WAIT, b",", deferral, b"}"]);
        for (before, after) in [(br#""wait":"#.as_slice(), b"".as_slice()), (br#""waits":["#, b"]")] {
            let field = skein_lib::bytes::concat(&[before, &wait, after]);
            assert!(f::has(&json, &field), "{json:?}");
        }
    }
}

#[test]
fn ctl_flattens_deferral_control_bytes_only_in_text() {
    const WORDS: &[u8] = b"the user rules\ton the budget";
    let mut deferral = f::budget_deferral(c::DeferUntil::Answer { question: f::BUDGET_QUESTION });
    deferral.words = c::Text::new(WORDS.into(), u32::try_from(WORDS.len()).unwrap()).unwrap();
    let task = task_with_deferral(deferral);
    assert!(f::has(&read(task.clone(), false), b", because the user rules on the budget\n"));
    assert!(f::has(&read(task, true), br#""words":"the user rules\ton the budget""#));
}

fn task_showing_question(question: &c::Wait) -> c::Task {
    let mut task = f::goal(f::TASK, c::WaitsOn::Question { number: f::OWN_QUESTION });
    task.wait = Some(question.clone());
    task.nearest = Some(c::Nearest { at: f::OWN_QUESTION_BOUND, then: AtBound::PassUp, kind: Kind::Question });
    task
}

fn task_with_deferral(deferral: c::WaitDeferral) -> c::Task {
    let mut question = f::question_to_task(f::TASK);
    question.deferral = Some(deferral);
    let mut task = task_showing_question(&question);
    task.waits = list([question]);
    task.wait_count = task.waits.len();
    task
}

#[test]
fn absent_waits_leave_the_text_alone_and_give_empty_json_fields() {
    let task = f::goal(f::TASK, c::WaitsOn::Nothing);
    let text = read(task.clone(), false);
    assert!(f::has(&text, b"\nwaiting on: Nothing awaited\n"));
    assert!(!f::has(&text, b"\nwaits:"));
    let json = read(task, true);
    assert!(f::has(&json, br#""waits_on":"nothing","wait":null,"nearest":null,"waits":[],"wait_count":0"#));
}

const AFTER_TASK: u64 = 1;
const READY_PULL: u64 = 2;

#[test]
fn a_goal_behind_its_dependency_names_that_wait() {
    let task = task_with_first_wait(Kind::Dependency, Object::Task(AFTER_TASK));
    let text = read(task.clone(), false);
    let expected = concat!(
        "\nwaiting on: dependency task 1 · since 2026-10-24 15:02 UTC · holds at 2026-10-24 19:02 UTC\n",
        "waits: 1\n  dependency task 1 · since 2026-10-24 15:02 UTC · holds at 2026-10-24 19:02 UTC\n",
    );
    assert!(f::has(&text, expected.as_bytes()), "{text:?}");
    assert!(!f::has(&text, b"Nothing awaited"), "{text:?}");
    let json = read(task, true);
    assert!(
        f::has(&json, br#""waits_on":"nothing","wait":{"task":41,"kind":"dependency","object":{"task":1}"#),
        "{json:?}"
    );
}

#[test]
fn a_procedure_at_ready_names_its_step_and_pull() {
    let task = task_with_first_wait(
        Kind::Step,
        Object::Procedure {
            step: CHANGE_READY,
            things: list([c::Thing { what: THING_PULL, number: READY_PULL, owner: None }]),
        },
    );
    let text = read(task, false);
    let expected = concat!(
        "\nwaiting on: step at ready: pull request #2 · since 2026-10-24 15:02 UTC · holds at 2026-10-24 19:02 UTC\n",
        "waits: 1\n  step at ready: pull request #2 · since 2026-10-24 15:02 UTC · holds at 2026-10-24 19:02 UTC\n",
    );
    assert!(f::has(&text, expected.as_bytes()), "{text:?}");
}

#[test]
fn task_show_names_a_chats_landing_wait_and_keeps_its_codes() {
    const CHANGE: u64 = 812;
    const SINCE: Wall = Wall::from_nanos(1_797_158_400_000_000_000);
    let c::Delivery::Task(mut task) = f::parked() else { panic!("parked chat document") };
    let wait = c::Wait {
        since: SINCE,
        ..wait(
            Kind::Step,
            Object::Procedure {
                step: COPY_LANDING,
                things: list([c::Thing { what: THING_OFFER, number: 1, owner: None }]),
            },
            Bound::None(Unbounded::Behind(CHANGE)),
            Some(Holder::Person(f::PARTY)),
        )
    };
    task.wait = Some(wait.clone());
    task.waits = list([wait]);
    task.wait_count = 1;
    let text = read((*task).clone(), false);
    assert!(f::has(&text, "\nwaits: 1\n  step at its offer's landing: offer 1 · since 2026-12-13 10:40 UTC · no bound: behind task 812 · hears you\n".as_bytes()), "{text:?}");
    let json = read(*task, true);
    let expected = br#""waits":[{"task":41,"kind":"step","object":{"procedure":{"step":601,"things":[{"what":20,"number":1,"owner":null}]}},"since":1797158400000000000,"bound":{"none":{"behind":812}},"hears":{"person":73}}],"wait_count":1"#;
    assert!(f::has(&json, expected), "{json:?}");
}

#[test]
fn task_show_names_the_held_answer_and_its_blocker() {
    use temper_client_protocol_wire::waits::CHANGE_PRODUCING;
    const CHANGE: u64 = 52;
    const DEPENDENCY: u64 = 41;
    let show = |task| f::read_answer(&["task", "show", "52"], f::task_result(task));
    let held_answer = |blocker, reason| c::Wait {
        task: CHANGE,
        kind: Kind::Step,
        object: Object::Procedure {
            step: CHANGE_PRODUCING,
            things: list([c::Thing { what: 13, number: 30, owner: None }, blocker]),
        },
        since: f::QUESTION_SINCE,
        bound: Bound::None(reason),
        hears: None,
        deferral: None,
    };
    let dependency = c::Wait {
        task: CHANGE,
        ..wait(Kind::Dependency, Object::Task(DEPENDENCY), Bound::None(Unbounded::NoDeadline), None)
    };
    let held_behind_dependency =
        held_answer(c::Thing { what: THING_TASK, number: DEPENDENCY, owner: None }, Unbounded::Behind(DEPENDENCY));
    let mut task = f::goal(CHANGE, c::WaitsOn::Dependencies { pending: list([DEPENDENCY]), count: 1 });
    task.result_contract = c::TaskContractDocument::Change {
        connector: temper_client_protocol_wire::FORGE,
        kind: 1,
        words: f::LONG_WORDS,
    };
    task.wait = Some(dependency.clone());
    task.waits = list([dependency, held_behind_dependency]);
    task.wait_count = task.waits.len();
    let text = show(task.clone());
    let expected = "\n  step at producing: held answer to question 30, task 41 · since 2026-10-24 15:02 UTC · no bound: behind task 41\n";
    assert!(f::has(&text, expected.as_bytes()), "{text:?}");

    let held_for_room = held_answer(c::Thing { what: 14, number: CHANGE, owner: None }, Unbounded::NoDeadline);
    task.waits_on = c::WaitsOn::Nothing;
    task.wait = Some(held_for_room.clone());
    task.waits = list([held_for_room]);
    task.wait_count = task.waits.len();
    let text = show(task);
    let expected = "\nwaiting on: step at producing: held answer to question 30, message room of task 52 · since 2026-10-24 15:02 UTC\n";
    assert!(f::has(&text, expected.as_bytes()), "{text:?}");
}

pub(super) const REFUSED_TRAIN_WORDS: &str = "step at ready: landing 40's make, refused by jig, next try at 2026-10-24 19:02 UTC · since 2026-10-24 15:02 UTC · no bound: no deadline";
pub(super) const REFUSED_TRAIN_JSON: &[u8] =
    br#""things":[{"what":10,"number":40,"owner":null},{"what":15,"number":1792868520000000000,"owner":null}]"#;

pub(super) fn refused_train_wait(task: u64) -> c::Wait {
    const MAKE: u64 = 40;
    c::Wait {
        task,
        kind: Kind::Step,
        object: Object::Procedure {
            step: CHANGE_READY,
            things: list([
                c::Thing { what: THING_LANDING_MAKE, number: MAKE, owner: None },
                c::Thing { what: THING_TRAIN_RETRY, number: SOONER.as_nanos(), owner: None },
            ]),
        },
        since: f::QUESTION_SINCE,
        bound: Bound::None(Unbounded::NoDeadline),
        hears: None,
        deferral: None,
    }
}

#[test]
fn task_show_names_a_refused_trains_retry_without_a_bound() {
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    let wait = refused_train_wait(f::TASK);
    task.wait = Some(wait.clone());
    task.waits = list([wait]);
    task.wait_count = task.waits.len();
    let text = read(task.clone(), false);
    let expected = skein_lib::bytes::concat(&[b"\nwaits: 1\n  ", REFUSED_TRAIN_WORDS.as_bytes(), b"\n"]);
    assert!(f::has(&text, &expected), "{text:?}");
    let json = read(task, true);
    assert!(f::has(&json, REFUSED_TRAIN_JSON), "{json:?}");
}

fn task_with_first_wait(kind: Kind, object: Object) -> c::Task {
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    let first = wait(kind, object, Bound::At { at: SOONER, then: AtBound::Hold }, None);
    task.wait = Some(first.clone());
    task.nearest = Some(c::Nearest { kind, at: SOONER, then: AtBound::Hold });
    task.waits = list([first]);
    task.wait_count = task.waits.len();
    task
}

#[test]
fn held_and_account_summaries_keep_their_words_before_the_wait() {
    let run = c::TaskRunWait::Account { account: None, source: None, why: c::TaskWaitWhy::Empty };
    let first = wait(Kind::Account, Object::Run(run), Bound::At { at: SOONER, then: AtBound::Hold }, None);
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    task.run_wait = Some(run);
    task.wait = Some(first.clone());
    task.nearest = Some(c::Nearest { kind: Kind::Account, at: SOONER, then: AtBound::Hold });
    task.waits = list([first]);
    task.wait_count = 1;
    for (task, expected) in [
        (task.clone(), "\nwaiting on: an account · since 2026-10-24 15:02 UTC · holds at 2026-10-24 19:02 UTC\n"),
        (
            f::held_task(task, c::HoldCategory::Effects),
            "\nwaiting on: held · since 2026-10-24 15:02 UTC · holds at 2026-10-24 19:02 UTC\n",
        ),
    ] {
        let text = read(task, false);
        assert!(f::has(&text, expected.as_bytes()), "{text:?}");
    }
}

type HolderCase = (Option<Holder>, &'static str, &'static str);
type ObjectCase = (Kind, Object, &'static str, &'static str, HolderCase);
const UNHEARD: HolderCase = (None, "", "null");
const YOU: HolderCase = (Some(Holder::Person(f::PARTY)), " · hears you", r#"{"person":73}"#);
const PROJECT_ROLE: HolderCase =
    (Some(Holder::Role { project: 2, role: 7 }), " · hears role 7 in project 2", r#"{"role":{"project":2,"role":7}}"#);
const KINDS: usize = 12;
const BOUND_FORMS: usize = 9;
const OMITTED: u32 = 2;
fn object_cases() -> [ObjectCase; KINDS] {
    [
        (
            Kind::Party,
            Object::Entry { kind: c::WaitedFor::Proposal, number: 28, at: Holder::Person(f::PARTY) },
            "party proposal 28 at you",
            r#""entry":{"kind":"proposal","number":28,"at":{"person":73}}"#,
            YOU,
        ),
        (
            Kind::Question,
            Object::Question { number: 3, answerer: ANSWERER },
            "question 3 to task 34",
            r#""question":{"number":3,"answerer":34}"#,
            UNHEARD,
        ),
        (Kind::Dependency, Object::Task(DEPENDENCY), "dependency task 17", r#""task":17"#, UNHEARD),
        (
            Kind::Resource,
            Object::Resource {
                name: c::ResourceName {
                    connector: temper_client_protocol_wire::FORGE,
                    path: list([Box::from(&b"slot"[..]), Box::from(&b"one"[..])]),
                },
                holder: Some(RESOURCE_HOLDER),
            },
            "resource slot/one held by task 7",
            r#""resource":{"name":{"connector":1,"path":["736c6f74","6f6e65"]},"holder":7}"#,
            UNHEARD,
        ),
        (
            Kind::Account,
            Object::Run(c::TaskRunWait::Account {
                account: Some(12),
                source: Some(4),
                why: c::TaskWaitWhy::Refreshing,
            }),
            "account 12 source 4: refreshing",
            r#""run":{"account":{"account":12,"source":4,"why":"refreshing"}}"#,
            UNHEARD,
        ),
        (
            Kind::Host,
            Object::Run(c::TaskRunWait::Worker { worker: 2, until: SOONER }),
            "host waiting for worker 2 to return, until 1792868520000000000",
            r#""run":{"worker":{"worker":2,"until":1792868520000000000}}"#,
            UNHEARD,
        ),
        (Kind::Delegate, Object::Task(DELEGATE), "delegate task 22", r#""task":22"#, UNHEARD),
        (
            Kind::News,
            Object::News { subscriptions: list([5, 6]), timer: Some(SOONER) },
            "news subscriptions 5, 6 and timer at 2026-10-24 19:02 UTC",
            r#""news":{"subscriptions":[5,6],"timer":1792868520000000000}"#,
            UNHEARD,
        ),
        (
            Kind::Step,
            Object::Procedure {
                step: 5,
                things: list([
                    c::Thing { what: 77, number: 51, owner: None },
                    c::Thing { what: 8, number: 52, owner: Some(ANSWERER) },
                    c::Thing { what: temper_client_protocol_wire::waits::THING_FRESH_READS, number: 1, owner: None },
                ]),
            },
            "step 5: thing 77 51, forge 52 of task 34, forge 1's fresh reads",
            r#""procedure":{"step":5,"things":[{"what":77,"number":51,"owner":null},{"what":8,"number":52,"owner":34},{"what":16,"number":1,"owner":null}]}"#,
            UNHEARD,
        ),
        (
            Kind::Room,
            thing(Some(ANSWERER)),
            "room 5: rule 51 of task 34",
            r#""procedure":{"step":5,"things":[{"what":7,"number":51,"owner":34}]}"#,
            UNHEARD,
        ),
        (Kind::Turn, Object::Task(ANSWERER), "turn task 34", r#""task":34"#, UNHEARD),
        (
            Kind::SignOff,
            thing(None),
            "sign-off 5: rule 51",
            r#""procedure":{"step":5,"things":[{"what":7,"number":51,"owner":null}]}"#,
            PROJECT_ROLE,
        ),
    ]
}
fn bound_cases() -> [(Bound, &'static str, &'static str); BOUND_FORMS] {
    [
        (
            Bound::At { at: SOONER, then: AtBound::Overdue },
            "is overdue at 2026-10-24 19:02 UTC",
            r#""at":1792868520000000000,"then":"overdue""#,
        ),
        (
            Bound::At { at: SOONER, then: AtBound::PassUp },
            "passes up at 2026-10-24 19:02 UTC",
            r#""at":1792868520000000000,"then":"pass_up""#,
        ),
        (Bound::None(Unbounded::NoDeadline), "no bound: no deadline", r#""none":"no_deadline""#),
        (
            Bound::At { at: SOONER, then: AtBound::Hold },
            "holds at 2026-10-24 19:02 UTC",
            r#""at":1792868520000000000,"then":"hold""#,
        ),
        (Bound::None(Unbounded::OperatorHold), "no bound: an operator's hold", r#""none":"operator_hold""#),
        (Bound::None(Unbounded::Behind(ANSWERER)), "no bound: behind task 34", r#""none":{"behind":34}"#),
        (Bound::None(Unbounded::Standing), "no bound: standing", r#""none":"standing""#),
        (
            Bound::At { at: SOONER, then: AtBound::GiveUp },
            "gives up at 2026-10-24 19:02 UTC",
            r#""at":1792868520000000000,"then":"give_up""#,
        ),
        (Bound::None(Unbounded::Outage), "no bound: behind an outage", r#""none":"outage""#),
    ]
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "ordinary test assembles expected wait lines and JSON"
)]
fn wait_rows_name_every_kind_and_bound() {
    use core::fmt::Write;
    let cases = object_cases();
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    let row_count = u32::try_from(cases.len()).expect("fixture rows");
    task.waits = List::with_capacity(row_count);
    task.wait_count = row_count.checked_add(OMITTED).expect("two omitted rows");
    let mut text_block = format!("\nwaits: {}\n", task.wait_count);
    let mut json_rows = String::from(r#""waits":["#);
    let mut separator = "";
    for ((kind, object, words, json, (holder, holder_words, holder_json)), (bound, because, bound_json)) in
        cases.into_iter().zip(bound_cases().into_iter().cycle())
    {
        task.waits.push(wait(kind, object, bound, holder)).expect("one case per row");
        writeln!(text_block, "  {words} · since 2026-10-24 15:02 UTC · {because}{holder_words}").expect("text row");
        let kind = words.split_whitespace().next().expect("row kind");
        write!(json_rows, r#"{separator}{{"task":41,"kind":"{kind}","object":{{{json}}},"since":1792854120000000000,"bound":{{{bound_json}}},"hears":{holder_json}}}"#).expect("JSON row");
        separator = ",";
    }
    text_block.push_str("  … 2 more\n");
    let text = read(task.clone(), false);
    assert!(f::has(&text, text_block.as_bytes()), "{text:?}");
    let json = read(task, true);
    json_rows.push_str(r#"],"wait_count":14"#);
    assert!(f::has(&json, json_rows.as_bytes()), "{json:?}");
}

fn thing(owner: Option<u64>) -> Object {
    Object::Procedure { step: 5, things: list([c::Thing { what: 7, number: 51, owner }]) }
}
fn wait(kind: Kind, object: Object, bound: Bound, hears: Option<Holder>) -> c::Wait {
    c::Wait { task: f::TASK, kind, object, since: f::QUESTION_SINCE, bound, hears, deferral: None }
}
fn list<T, const N: usize>(rows: [T; N]) -> List<T> {
    let mut list = List::with_capacity(u32::try_from(N).expect("fixture size"));
    for row in rows {
        assert!(list.push(row).is_ok());
    }
    list
}
fn read(task: c::Task, json: bool) -> crate::jig::Printed {
    let answer = f::read_answer(if json { f::TASK_JSON_CALL } else { f::TASK_CALL }, f::task_result(task));
    assert_eq!(answer.status, 0, "{answer:?}");
    answer
}
