use crate::tests::fixtures as f;
use jig_client::{Readable, Readout, Watchable, contract as c};
use skein_lib::{Duration, List, Time};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

const CHANGE: u64 = 31;
const OFFER: u32 = 2;
const REVISION: u64 = 3;
const AT: u64 = Duration::from_secs(10 * 3_600 + 2 * 60).as_nanos();
const WORDS: &[u8] = b"2 checks failed at 1a2b3c4: task 7 repairs it";

fn copy_record(outcome: w::CopySaveOutcome) -> w::CopyAnswer {
    let mut head = [0; 32];
    for (byte, digit) in head.iter_mut().zip([0x1a, 0x2b, 0x3c, 0x40]) {
        *byte = digit;
    }
    let mut base = [0; 32];
    for (byte, digit) in base.iter_mut().zip([0x9f, 0x8e, 0x7d, 0x60]) {
        *byte = digit;
    }
    w::CopyAnswer {
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
        started: List::with_capacity(0),
        offers: List::with_capacity(0),
        branch: b"temper/7/p7".as_slice().into(),
        head,
        base,
        saved: Some(w::CopySaved { at: AT, outcome }),
        conflicts: List::from_boxed(Box::new([b"src/button.rs".as_slice().into()])),
        offer: Some(w::StandingOffer {
            goals: List::with_capacity(0),
            documents: Some([0x75; 32]),
            number: OFFER,
            commit: head,
            title: b"Add the export button".as_slice().into(),
            saves_after: 1,
            prompt: Some(b"It lands after CI, once up to date.".as_slice().into()),
            way: Some(b"land".as_slice().into()),
        }),
        change: Some(w::CopyChange { task: CHANGE, state: b"landing".as_slice().into(), applying_repair: None }),
        asks: List::from_boxed(Box::new([w::CopyAsk { task: CHANGE, revision: REVISION, words: WORDS.into() }])),
        exits: List::from_boxed(Box::new([land_exit()])),
        state: w::CopyState::AsksYou,
    }
}

fn land_exit() -> w::ChatExit {
    w::ChatExit {
        name: b"land".as_slice().into(),
        kind: w::ExitKind::Landing,
        headline: b"Land it".as_slice().into(),
        line: Some(b"Use the queue.".as_slice().into()),
        takes: List::from_boxed(Box::new([w::ExitTake::Diff])),
    }
}

fn handover() -> w::StandingOffer {
    w::StandingOffer {
        goals: List::with_capacity(0),
        number: 3,
        way: Some(b"hand-it-over".as_slice().into()),
        commit: [0x12; 32],
        documents: Some([0x34; 32]),
        title: b"Hand off receipts".as_slice().into(),
        saves_after: 0,
        prompt: Some(b"It lands after CI.".as_slice().into()),
    }
}

#[test]
fn task_show_renders_each_standing_offer_in_text_and_json() {
    let mut copy = copy_record(w::CopySaveOutcome::Landed);
    let milestone = w::StandingOffer {
        goals: List::from_boxed(Box::new([
            w::OfferGoal {
                name: b"shape".as_slice().into(),
                title: b"Shape the store".as_slice().into(),
                after: List::with_capacity(0),
                budget: 2_000,
                budget_line: Some(2),
                words: Box::default(),
            },
            w::OfferGoal {
                name: b"reads".as_slice().into(),
                title: b"Read the store".as_slice().into(),
                after: List::from_boxed(Box::new([b"shape".as_slice().into()])),
                budget: 2_005,
                budget_line: None,
                words: b"The reads the pages draw.".as_slice().into(),
            },
        ])),
        number: 4,
        way: Some(b"milestone".as_slice().into()),
        commit: [0x56; 32],
        documents: None,
        title: b"Split the work".as_slice().into(),
        saves_after: 2,
        prompt: Some(
            b"Its goals: shape; reads, after shape. Each goal lands at once. It may spend up to 40.05."
                .as_slice()
                .into(),
        ),
    };
    copy.exits = List::from_boxed(Box::new([
        land_exit(),
        w::ChatExit {
            name: b"hand-it-over".as_slice().into(),
            kind: w::ExitKind::Delegate,
            headline: b"Hand it over".as_slice().into(),
            line: None,
            takes: List::from_boxed(Box::new([w::ExitTake::Branch])),
        },
    ]));
    copy.offers = List::from_boxed(Box::new([handover(), milestone]));
    for (json, fragments) in [
        (false, [
            b"offer 2 for land: Land it, \"Add the export button\"\n".as_slice(),
            b"offer 3 for hand-it-over: Hand it over, \"Hand off receipts\"\n  1212121, 0 saves after it; documents: 3434343434343434343434343434343434343434343434343434343434343434\n  It lands after CI.\n",
            b"offer 4 for milestone: \"Split the work\"\n  5656565, 2 saves after it; documents: none\n  Its goals: shape; reads, after shape. Each goal lands at once. It may spend up to 40.05.\n  goal shape: Shape the store, budget 20.00\n  goal reads: Read the store, after shape, budget 20.05\n",
        ]),
        (true, [
            br#""number":2,"way":"land","headline":"Land it""#.as_slice(),
            br#""number":3,"way":"hand-it-over","headline":"Hand it over","commit":"1212121212121212121212121212121212121212121212121212121212121212","title":"Hand off receipts","saves_after":0,"prompt":"It lands after CI.","documents":"3434343434343434343434343434343434343434343434343434343434343434""#,
            br#""number":4,"way":"milestone","headline":null,"commit":"5656565656565656565656565656565656565656565656565656565656565656","title":"Split the work","saves_after":2,"prompt":"Its goals: shape; reads, after shape. Each goal lands at once. It may spend up to 40.05.","documents":null,"goals":[{"name":"shape","title":"Shape the store","after":[],"budget":2000},{"name":"reads","title":"Read the store","after":["shape"],"budget":2005}]"#,
        ]),
    ] {
        let mut root = task_show(page(Some(&copy)), json);
        let answer = root.answer(root.next).expect("task and copy");
        for words in fragments {
            assert!(skein_lib::bytes::find(&answer.stdout, words).is_some(), "{answer:?}");
        }
    }
}

#[test]
fn task_show_heads_offers_by_their_named_exit() {
    const GONE_OFFER: u32 = 4;
    const DETAILS: &[u8] = b"\n  1a2b3c4, 1 save after it; documents: none\n  landing requirements unavailable\n";
    for (number, way, head, json) in [
        (
            OFFER,
            Some(b"land".as_slice()),
            b"\noffer 2 for land: Land it, \"TITLE\"".as_slice(),
            br#""number":2,"way":"land","headline":"Land it""#.as_slice(),
        ),
        (
            GONE_OFFER,
            Some(b"gone".as_slice()),
            b"\noffer 4 for gone: \"TITLE\"".as_slice(),
            br#""number":4,"way":"gone","headline":null"#.as_slice(),
        ),
        (OFFER, None, b"\noffer 2: \"TITLE\"".as_slice(), br#""number":2,"way":null,"headline":null"#.as_slice()),
    ] {
        let mut copy = copy_record(w::CopySaveOutcome::Landed);
        let offer = copy.offer.as_mut().expect("standing offer fixture");
        offer.number = number;
        offer.way = match way {
            Some(way) => Some(way.into()),
            None => None,
        };
        offer.title = b"TITLE".as_slice().into();
        offer.documents = None;
        offer.prompt = None;
        let text = skein_lib::bytes::concat(&[head, DETAILS]);
        for (json_mode, expected) in [(false, text.as_ref()), (true, json)] {
            let mut root = task_show(page(Some(&copy)), json_mode);
            let answer = root.answer(root.next).expect("task and offer");
            assert_eq!(answer.status, 0);
            assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some(), "{answer:?}");
        }
    }
}

fn page(copy: Option<&w::CopyAnswer>) -> Readout {
    match copy {
        Some(copy) => details(Some(copy.clone()), None),
        None => Readout::Family { family: wire::FORGE, record: None },
    }
}

fn details(copy: Option<w::CopyAnswer>, documents: Option<w::DocumentsSummary>) -> Readout {
    let value = w::TaskDetailsAnswer { copy, documents };
    Readout::Family { family: wire::FORGE, record: Some(value.encode(&w::CEILINGS).unwrap()) }
}

fn encode_copy(copy: &w::CopyAnswer) -> Box<[u8]> {
    copy.encode(&w::CEILINGS).expect("copy fixture fits")
}

fn copy_page(outcome: w::CopySaveOutcome) -> Readout {
    details(Some(copy_record(outcome)), None)
}

fn task_show(page: Readout, json: bool) -> f::Harness {
    let (mut root, call, task) = if json {
        let (root, call) = f::read_call(f::TASK_JSON_CALL);
        (root, call, f::waiting_goal())
    } else {
        f::task_read()
    };
    serve_copy(&mut root, call, task, page);
    root
}

fn serve_copy(root: &mut f::Harness, call: u32, task: c::Task, page: Readout) {
    let scope = c::Scope::Project(task.project);
    let request = w::Reading { read: w::Read::TaskDetails(w::TaskDetailsRead { task: task.chip.task }) };
    assert!(!root.family_reads.contains_key(&call), "wait for the readable task");
    root.serve(call, f::task_result(task));
    let (_, Readable::Family { scope: read_scope, record, .. }) = &root.family_reads[&call] else {
        panic!("forge-family copy read");
    };
    assert_eq!(*read_scope, scope);
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(wire::decode_reading(&record.bytes, &w::CEILINGS), Some(request));
    assert!(!root.answers.contains_key(&call), "the one answer waits for the copy read");
    root.serve_readout(call, page);
}

fn chat_with_delegates() -> c::Task {
    let mut task = f::with_delegates();
    task.flags.conversation = true;
    task
}

#[test]
fn closing_a_copy_chat_moves_the_work_but_not_its_card() {
    for (argv, reason, grace) in [
        (f::ACT_CALLS[7], b"finished".as_slice(), f::CHAT_SPAN),
        (&["task", "cancel", "41", "finished", "--grace", "0s"][..], b"finished", Duration::ZERO),
        (f::CLOSE_CALL, b"", f::CHAT_SPAN),
        (
            &["chat", "close", "41", "--move", "43", "--reason", "finished", "--key", "close-chat"][..],
            b"finished",
            f::CHAT_SPAN,
        ),
    ] {
        let mut root = f::chat_root(f::CHAT_BUDGET, f::SEED);
        let call = root.submit(argv);
        let mut task = chat_with_delegates();
        task.delegates.raise(3);
        let mut card = task.chip.clone();
        card.task = 78;
        card.details.details.executor = c::Executor::Person(c::PersonAddress::Party(f::PARTY));
        task.delegates.push(c::LiveDelegate { chip: card, takeover_budget: 0 }).unwrap();
        serve_copy(&mut root, call, task, copy_page(w::CopySaveOutcome::Landed));
        assert_eq!(
            f::close_operations(&root, call).as_slice(),
            &[
                c::Operation::Move { project: f::PROJECT, task: f::MOVED, reason: f::act_text(reason) },
                c::Operation::Move { project: f::PROJECT, task: f::CANCELLED, reason: f::act_text(reason) },
                c::Operation::Cancel {
                    project: f::PROJECT,
                    task: f::TASK,
                    reason: f::act_text(reason),
                    grace: Some(grace)
                },
            ],
            "{argv:?}"
        );
    }
}

#[test]
fn close_without_a_copy_keeps_the_legacy_asks() {
    for conversation in [false, true] {
        let mut task = f::with_delegates();
        task.flags.conversation = conversation;
        let mut root = f::chat_root(f::CHAT_BUDGET, f::SEED);
        let cancel = root.submit(&["task", "cancel", "41", "finished", "--grace", "0s"]);
        let close = root.submit(&["chat", "close", "41", "--move", "43", "--key", "close-chat"]);
        for call in [cancel, close] {
            if conversation {
                serve_copy(&mut root, call, task.clone(), details(None, None));
            } else {
                root.serve(call, f::task_result(task.clone()));
                assert!(root.copy_requested(call).is_none(), "not a conversation");
            }
        }
        assert_eq!(
            f::act_ask(&root, cancel),
            &c::Ask::Cancel {
                project: f::PROJECT,
                task: f::TASK,
                reason: f::act_text(b"finished"),
                grace: Some(Duration::ZERO),
            }
        );
        assert_eq!(
            f::close_operations(&root, close).as_slice(),
            &[
                c::Operation::Move { project: f::PROJECT, task: f::MOVED, reason: f::act_text(b"") },
                c::Operation::Cancel {
                    project: f::PROJECT,
                    task: f::TASK,
                    reason: f::act_text(b""),
                    grace: Some(f::CHAT_SPAN)
                },
            ]
        );
    }
}

#[test]
fn an_unreadable_copy_record_does_not_fall_back_to_cancelling_the_tree() {
    let mut root = f::chat_root(f::CHAT_BUDGET, f::SEED);
    let call = root.submit(f::ACT_CALLS[7]);
    serve_copy(&mut root, call, chat_with_delegates(), Readout::Limit);
    assert!(!root.sends.contains_key(&call));
    let printed = root.answer(call).expect("copy status unavailable");
    assert_eq!(printed.status, 1);
    assert!(skein_lib::bytes::find(&printed.stderr, b"nothing was sent").is_some());
}

#[test]
fn copy_close_names_the_delegate_at_the_refused_operation() {
    for json in [false, true] {
        let mut root = f::chat_root(f::CHAT_BUDGET, f::SEED);
        let call = root.submit_prepared(f::call(f::CLOSE_CALL), json, None);
        serve_copy(&mut root, call, chat_with_delegates(), copy_page(w::CopySaveOutcome::Landed));
        root.answered(call, c::Answer::Refused { refusal: c::Refusal::NotOffered, at: Some(1) });
        let printed = root.answer(call).expect("move refused");
        assert_eq!(printed.status, 2);
        assert!(printed.stdout.is_empty());
        let target = if json { "\"move_refused\":47" } else { "could not move task 47; chat not closed" };
        assert!(skein_lib::bytes::find(&printed.stderr, target.as_bytes()).is_some(), "{printed:?}");
    }
}

#[test]
fn task_show_names_a_started_offers_work_and_state() {
    let mut copy = copy_record(w::CopySaveOutcome::Landed);
    copy.started = List::from_boxed(Box::new([w::CopyStarted {
        offer: 3,
        way: b"hand-it-over".as_slice().into(),
        task: 12,
        state: b"waiting".as_slice().into(),
        milestone: None,
        reds: List::with_capacity(0),
        questions: List::with_capacity(0),
        answered: 0,
        cut: false,
        title: b"A work root".as_slice().into(),
    }]));
    for (json, expected) in [
        (false, b"offer 3 (hand-it-over) started: task 12, waiting\n".as_slice()),
        (true, br#""started":[{"offer":3,"way":"hand-it-over","task":12,"state":"waiting"}]"#.as_slice()),
    ] {
        let mut root = task_show(page(Some(&copy)), json);
        let answer = root.answer(root.next).expect("task and its work");
        assert_eq!(answer.status, 0);
        assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some(), "{answer:?}");
    }
}

#[test]
fn task_show_draws_work_facts_under_their_offer() {
    let mut copy = copy_record(w::CopySaveOutcome::Landed);
    copy.started = List::from_boxed(Box::new([w::CopyStarted {
        offer: 6,
        way: b"milestone".as_slice().into(),
        task: 810,
        state: b"asks you".as_slice().into(),
        milestone: Some(w::CopyWorkMilestone { goals: 3, landed: 1 }),
        reds: List::from_boxed(Box::new([w::CopyWorkRed { goal: 812, key: b"layout".as_slice().into() }])),
        questions: List::from_boxed(Box::new([
            w::CopyWorkQuestion { task: 812, number: 4, card: None },
            w::CopyWorkQuestion { task: 813, number: 5, card: None },
        ])),
        answered: 2,
        cut: false,
        title: b"A work root".as_slice().into(),
    }]));
    let text = b"offer 6 (milestone) started: task 810, asks you\n  goals 3, landed 1\n  red: layout\n  question 4 of task 812\n  question 5 of task 813\n  answered for you: 2\n";
    let json = br#""started":[{"offer":6,"way":"milestone","task":810,"state":"asks you","milestone":{"goals":3,"landed":1},"reds":[{"goal":812,"key":"layout"}],"questions":[{"task":812,"number":4},{"task":813,"number":5}],"answered":2}]"#;
    for (json_mode, expected) in [(false, text.as_slice()), (true, json.as_slice())] {
        let mut root = task_show(page(Some(&copy)), json_mode);
        let answer = root.answer(root.next).expect("task and its work facts");
        assert_eq!(answer.status, 0);
        assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some(), "{answer:?}");
    }
}

#[test]
fn task_show_appends_copy_exits_and_standing_offers() {
    let mut root = task_show(copy_page(w::CopySaveOutcome::Landed), false);
    let printed = root.answer(root.next).expect("one joined answer");
    let lines = "copy: temper/7/p7 at 1a2b3c4 on 9f8e7d6, saved 10:02\n\
        exit: land (landing), Land it\n  Use the queue.\n  takes: diff\n\
        offer 2 for land: Land it, \"Add the export button\"\n  1a2b3c4, 1 save after it; documents: 7575757575757575757575757575757575757575757575757575757575757575\n  It lands after CI, once up to date.\n\
        change: task 31, landing\n\
        asks: task 31 hold 3: 2 checks failed at 1a2b3c4: task 7 repairs it\n\
        conflicts: src/button.rs\n\
        state: asks you\n\
        attended: no\n\
        documents: none\n";
    assert_eq!(printed.status, 0);
    let document = printed.stdout.strip_suffix(lines.as_bytes()).expect("copy follows the task document");
    f::check_golden("task_goal_waiting", document);
}

#[test]
fn task_show_names_the_time_of_a_failed_save_and_preserves_the_original_without_a_copy() {
    let mut root = task_show(copy_page(w::CopySaveOutcome::Failed), false);
    let printed = root.answer(root.next).expect("copy with a failed save");
    assert_eq!(printed.status, 0);
    assert!(
        skein_lib::bytes::find(
            &printed.stdout,
            b"\ncopy: temper/7/p7 at 1a2b3c4 on 9f8e7d6, edits since 10:02 are on the worker alone\n"
        )
        .is_some()
    );

    let mut root = task_show(details(None, None), false);
    let printed = root.answer(root.next).expect("one unchanged task answer");
    assert_eq!(printed.status, 0);
    f::check_golden("task_goal_waiting", printed.stdout.strip_suffix(b"documents: none\n").unwrap());
}

#[test]
fn task_show_json_joins_exits_and_offers_to_the_task() {
    let mut root = task_show(copy_page(w::CopySaveOutcome::Landed), true);
    let printed = root.answer(root.next).expect("one joined answer");
    assert_eq!(printed.status, 0);
    for fragment in [
        br#""exits":[{"name":"land","kind":"landing","headline":"Land it","line":"Use the queue.","takes":["diff"]}]"#
            .as_slice(),
        br#""offers":[{"number":2,"way":"land","headline":"Land it","commit":"1a2b3c4"#,
        br#""title":"Add the export button","saves_after":1,"prompt":"It lands after CI, once up to date.""#,
    ] {
        assert!(skein_lib::bytes::find(&printed.stdout, fragment).is_some(), "{printed:?}");
    }
}

#[test]
fn task_show_adds_the_settled_documents_summary() {
    let head = [0x4a; 32];
    let summary = w::DocumentsSummary {
        unsaved_holding: None,
        reference: b"refs/temper/temper/41/d41".as_slice().into(),
        head: Some(head),
        saved: Some(w::CopySaved { at: AT, outcome: w::CopySaveOutcome::Moved }),
    };
    for json in [false, true] {
        let mut root = task_show(details(None, Some(summary.clone())), json);
        let printed = root.answer(root.next).expect("goal's documents");
        assert_eq!(printed.status, 0);
        let prefix = if json {
            br#""documents":{"ref":"refs/temper/temper/41/d41","head":""#.as_slice()
        } else {
            b"documents: refs/temper/temper/41/d41 at ".as_slice()
        };
        let suffix = if json {
            br#"","saved":{"at":36120000000000,"outcome":"moved"}}"#.as_slice()
        } else {
            b", last save moved at 1970-01-01T10:02:00Z\n".as_slice()
        };
        let words = skein_lib::bytes::concat(&[prefix, &crate::documents::commit(&head), suffix]);
        assert!(skein_lib::bytes::find(&printed.stdout, &words).is_some(), "{printed:?}");
    }
}

const UNTIL_OFFERED: &[&str] = &["--until", "offered"];
const FIRST_OFFER: u32 = 1;

fn watched_record(standing: bool) -> w::CopyAnswer {
    let mut copy = copy_record(w::CopySaveOutcome::Landed);
    copy.branch = b"temper/41/p41".as_slice().into();
    if standing {
        copy.offer.as_mut().expect("offer fixture").number = FIRST_OFFER;
    } else {
        copy.offer = None;
    }
    copy
}

fn copy_watch() -> Watchable {
    Watchable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 1, after: None },
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::watching(&w::Watching { watch: w::Watch::Copy(w::CopySubject { task: f::TASK }) }),
        },
    }
}

fn deliver_copy(root: &mut f::Harness, copy: Option<&w::CopyAnswer>) {
    let watch = root.watch_token(&copy_watch());
    let bytes = match copy {
        Some(copy) => encode_copy(copy),
        None => Box::default(),
    };
    root.client(jig_client::Event::Up {
        up: jig_client::Up::FamilyDelivered {
            watch,
            record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            digest: [0; 32],
        },
    });
}

fn parked_copy_read(copy: Option<&w::CopyAnswer>) -> Box<[u8]> {
    let (mut root, call) = f::read_call(f::TASK_CALL);
    serve_copy(&mut root, call, f::parked_task(), page(copy));
    let ordinary = root.answer(call).expect("ordinary task show").stdout;
    // The Copy watch supplies the copy but not a documents summary.
    match copy {
        Some(_) => ordinary.strip_suffix(b"documents: none\n").expect("documents follow the copy").into(),
        None => ordinary,
    }
}

#[test]
fn offered_wait_answers_on_the_standing_copy_offer() {
    let (mut root, call) = f::plain_wait(UNTIL_OFFERED);
    root.deliver_subject(&f::task_watch(), f::parked());
    deliver_copy(&mut root, Some(&watched_record(false)));
    assert!(root.answer(call).is_none(), "a parked chat is not yet offered");

    let copy = watched_record(true);
    deliver_copy(&mut root, Some(&copy));
    let answer = root.answer(call).expect("met when the copy delivered the offer");
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout, f::appended(&parked_copy_read(Some(&copy)), b"met\n"));
    assert!(
        skein_lib::bytes::find(&answer.stdout, b"offer 1 for land: Land it, \"Add the export button\"\n  1a2b3c4,")
            .is_some()
    );
}

#[test]
fn offered_wait_answers_on_a_standing_delegate_offer() {
    let (mut root, call) = f::plain_wait(UNTIL_OFFERED);
    root.deliver_subject(&f::task_watch(), f::parked());
    deliver_copy(&mut root, Some(&watched_record(false)));
    assert!(root.answer(call).is_none(), "a parked chat is not yet offered");

    let mut copy = watched_record(false);
    copy.offers = List::from_boxed(Box::new([handover()]));
    deliver_copy(&mut root, Some(&copy));
    let answer = root.answer(call).expect("met when the copy delivered the offer");
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout, f::appended(&parked_copy_read(Some(&copy)), b"met\n"));
    assert!(
        skein_lib::bytes::find(&answer.stdout, b"offer 3 for hand-it-over: \"Hand off receipts\"\n  1212121,")
            .is_some()
    );
}

#[test]
fn offered_wait_rechecks_the_offer_when_the_task_delivers() {
    let (mut root, call) = f::waiting_call(f::WAIT_TASK, UNTIL_OFFERED);
    deliver_copy(&mut root, Some(&watched_record(true)));
    assert!(root.answer(call).is_none(), "the task is not readable yet");

    root.deliver_subject(&f::task_watch(), f::parked());
    let answer = root.answer(call).expect("met on the task's first delivery");
    assert_eq!(answer.status, 0);
    assert!(f::json_has(&answer, br#""offers":[{"number":1,"way":"land""#));
    assert!(answer.stdout.ends_with(b",\"met\":true}"));
}

#[test]
fn offered_wait_times_out_without_a_standing_offer() {
    let no_offer = watched_record(false);
    let flags = f::extended(UNTIL_OFFERED, f::SHORT_TIMEOUT);
    for copy in [None, Some(&no_offer)] {
        let (mut root, call) = f::plain_wait(flags.as_slice());
        root.deliver_subject(&f::task_watch(), f::parked());
        deliver_copy(&mut root, copy);
        assert!(root.answer(call).is_none(), "no standing offer");
        root.now = Time::ZERO.checked_add(f::WAIT_SPAN).expect("deadline");
        root.fire();
        let answer = root.answer(call).expect("timed out");
        assert_eq!(answer.status, 3);
        assert_eq!(answer.stdout, f::appended(&parked_copy_read(copy), b"not met: timeout\n"));
    }
}

#[test]
fn offered_wait_ends_with_the_last_task_and_copy() {
    let (mut root, call) = f::plain_wait(UNTIL_OFFERED);
    let copy = watched_record(false);
    root.deliver_subject(&f::task_watch(), f::parked());
    deliver_copy(&mut root, Some(&copy));
    root.end(call, &f::task_watch(), c::WatchEnd::SubjectEnded);
    let answer = root.answer(call).expect("not met when the task ends without an offer");
    assert_eq!(answer.status, 3);
    assert_eq!(answer.stdout, f::appended(&parked_copy_read(Some(&copy)), b"not met: ended\n"));
}

#[test]
fn offered_is_a_usage_error_for_tree_and_run() {
    for read in [f::WAIT_TREE, f::WAIT_RUN] {
        let args = f::extended(read, UNTIL_OFFERED);
        assert_eq!(f::parse(args.as_slice()), Err(crate::jig::argv::Usage::Condition));
    }
}

#[test]
fn task_show_prints_whether_the_copy_is_attended() {
    for (attended, text, json) in [
        (false, b"attended: no\n".as_slice(), br#""attended":false"#.as_slice()),
        (true, b"attended: yes\n".as_slice(), br#""attended":true"#.as_slice()),
    ] {
        let mut copy = copy_record(w::CopySaveOutcome::Landed);
        copy.attended = attended;
        for (json_mode, expected) in [(false, text), (true, json)] {
            let mut root = task_show(page(Some(&copy)), json_mode);
            let answer = root.answer(root.next).expect("task with copy");
            assert!(
                skein_lib::bytes::find(&answer.stdout, expected).is_some(),
                "missing attendance for attended={attended}, json={json_mode}"
            );
        }
    }
}

#[test]
fn task_show_lists_chat_files_below_the_documents() {
    const REPORT_BYTES: u32 = 3_120;
    const SHOT_BYTES: u32 = 150_000;
    const ONE_PIECE: u32 = 65_536; // copies/files.md, 3.1
    const A_BYTES: u32 = 12;
    const LOG_BYTES: u32 = 900;
    const DIGEST: [u8; 32] = [0xab; 32];
    const HAND_RUN: u64 = 7;
    const SENT_RUN: u64 = 6;
    const REPORT: u64 = 2;
    const SHOT: u64 = 3;
    const A: u64 = 2;
    const LOG: u64 = 1;
    let mut copy = copy_record(w::CopySaveOutcome::Landed);
    copy.handed_files = List::from_boxed(Box::new([w::HandedFileLine {
        number: REPORT,
        name: b"report.csv".as_slice().into(),
        size: REPORT_BYTES,
        sha256: DIGEST,
        at: AT,
        run: HAND_RUN,
    }]));
    copy.sent_files = List::from_boxed(Box::new([
        chat_file(
            SHOT,
            b"shot.png",
            SHOT_BYTES,
            DIGEST,
            w::SentFileState::Incoming(w::SentIncoming { received: ONE_PIECE }),
        ),
        chat_file(A, b"a.txt", A_BYTES, DIGEST, w::SentFileState::Waiting),
        chat_file(LOG, b"log.txt", LOG_BYTES, DIGEST, w::SentFileState::Sent(w::SentReached { run: SENT_RUN })),
    ]));
    for (json, lines) in [
        (false, b"documents: none\nhanded file 2: report.csv, 3120 bytes, run 7\nsent file 3: shot.png, 150000 bytes, incoming, 65536 bytes so far\nsent file 2: a.txt, 12 bytes, waiting\nsent file 1: log.txt, 900 bytes, in run 6's workspace\n".as_slice()),
        (true, concat!(
            r#""documents":null,"handed_files":[{"number":2,"name":"report.csv","size":3120,"sha256":"abababababababababababababababababababababababababababababababab","at":36120000000000,"run":7}],"#,
            r#""sent_files":[{"number":3,"name":"shot.png","size":150000,"sha256":"abababababababababababababababababababababababababababababababab","at":36120000000000,"state":"incoming","received":65536},"#,
            r#"{"number":2,"name":"a.txt","size":12,"sha256":"abababababababababababababababababababababababababababababababab","at":36120000000000,"state":"waiting"},"#,
            r#"{"number":1,"name":"log.txt","size":900,"sha256":"abababababababababababababababababababababababababababababababab","at":36120000000000,"state":"sent","run":6}]"#,
        ).as_bytes()),
    ] {
        let mut root = task_show(page(Some(&copy)), json);
        let printed = root.answer(root.next).expect("joined task details");
        assert!(skein_lib::bytes::find(&printed.stdout, lines).is_some(), "{printed:?}");
    }
}

fn chat_file(number: u64, name: &[u8], size: u32, sha256: [u8; 32], state: w::SentFileState) -> w::SentFileLine {
    w::SentFileLine { number, name: name.into(), size, sha256, at: AT, state }
}
