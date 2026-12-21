//! Each finding act and the subject/read's printed forms.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary fixture collections and UTF-8 output assertions in step tests"
)]
use super::fixtures as f;
use crate::{
    finding,
    jig::{
        call::{Value, Values},
        rows,
    },
};
use jig_client::{self as client, contract as c};
use skein_lib::List;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

fn root() -> f::Harness {
    root_at(3)
}
fn root_at(project: u32) -> f::Harness {
    let mut root = f::started(List::with_capacity(0));
    let mut me = f::me(f::PARTY);
    me.projects.get_mut(0).unwrap().project = project;
    root.deliver(c::Delivery::Me(Box::new(me)));
    root
}
fn request(root: &f::Harness, call: u32) -> w::Request {
    let client::Ask::Family { scope, record } = root.adoption_bytes(call) else { panic!("family request") };
    assert_eq!(*scope, c::Scope::Project(3));
    wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
}
fn held(task: u64) -> w::Holder {
    w::Holder::Task(w::HolderTask { number: task })
}
fn row() -> w::FindingRow {
    w::FindingRow {
        number: 12,
        kind: w::FindingKind::Red,
        severity: w::Severity::Medium,
        area: Some(b"tests".as_slice().into()),
        state: w::FindingState::New,
        title: b"Flaky boot".as_slice().into(),
        holder: held(40),
        at: 77,
        why: Some(b"words, not code".as_slice().into()),
        hander: Some(w::Filer::Task(w::HolderTask { number: 39 })),
        goal: None,
        reason: None,
        cleared: None,
        no_longer_run: None,
        delivery: None,
        tests: None,
        proof: w::FindingProof::Runs,
        proof_why: None,
        claim: None,
        ask: None,
        proved: None,
    }
}
fn document() -> w::Findings {
    let owner = w::AreaOwner::Task(w::AreaTask { number: 40 });
    let area = w::AreaRow {
        name: b"tests".as_slice().into(),
        words: b"Tests and their fixtures".as_slice().into(),
        owner: Some(owner),
        holder: Some(held(40)),
    };
    w::Findings {
        reds_owed: 0,
        project: 3,
        rows: List::from_boxed(Box::new([row()])),
        areas: List::from_boxed(Box::new([area])),
        triager: None,
        holder: held(41),
        cut: true,
        areas_from: None,
        roles_from: None,
    }
}
fn deliver(root: &mut f::Harness, state: Option<w::FindingState>, mine: bool) {
    let watch = root.watch_token(&finding::subject(3, state, mine));
    root.client(client::Event::Up {
        up: client::Up::FamilyDelivered {
            watch,
            record: client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::findings(&document()),
            },
            digest: [0; 32],
        },
    });
}
fn detail() -> w::FindingDetail {
    w::FindingDetail {
        row: row(),
        body: b"Boot twice".as_slice().into(),
        filer: w::Filer::Party(w::HolderParty { number: 8 }),
        blame: None,
        outlook: Box::new([]),
        rate: None,
        trials: None,
    }
}

fn serve(root: &mut f::Harness, call: u32) {
    serve_detail(root, call, detail());
}

fn serve_detail(root: &mut f::Harness, call: u32, detail: w::FindingDetail) {
    let answer = w::FindingAnswer { result: w::FindingResult::Finding(Box::new(detail)) };
    root.serve_readout(
        call,
        client::Readout::Family { family: wire::FORGE, record: Some(wire::finding_answer(&answer)) },
    );
}
fn show_flake(rate: Option<w::FlakeRateRow>, trials: Option<w::FlakeTrialsRow>) -> String {
    let mut root = root();
    let show = root.submit_prepared(f::call(&["finding", "show", "shop/12"]), false, None);
    let mut detail = w::FindingDetail { rate, trials, ..detail() };
    detail.row.kind = w::FindingKind::Flake;
    serve_detail(&mut root, show, detail);
    let printed = root.answer(show).expect("finding show");
    core::str::from_utf8(&printed.stdout).expect("UTF-8 finding show").into()
}

#[test]
fn finding_show_marks_the_rate_frozen_only_after_integration() {
    for (frozen, expected) in [(false, "rate: 1 failed of 2 runs"), (true, "rate: 1 failed of 2 runs, frozen")] {
        let text = show_flake(Some(w::FlakeRateRow { failed: 1, opportunities: 2, frozen }), None);
        assert_eq!(text.lines().find(|line| line.starts_with("rate: ")), Some(expected));
    }
}

#[test]
fn finding_show_names_the_unpinned_trials_count() {
    let trials =
        w::FlakeTrialsRow { claim: 1, pinned: None, count: 31, passed: 0, cpu_ms: 0, waited: false, log: None };
    let text = show_flake(None, Some(trials));
    assert!(text.contains("\ntrials: 0 of 31 passed, CPU 0 s\n"), "{text}");
}

#[test]
fn finding_show_renders_pinned_trial_progress_and_its_log() {
    const PIN: [u8; 32] = [0x12; 32];
    const COUNT: u32 = 13;
    for (passed, cpu_ms, log, expected) in [
        (0, 0, None, "\ntrials: 0 of 13 passed at 121212121212, CPU 0 s\n"),
        (
            1,
            75,
            Some(b"seed 17 disagreed\nsecond line".as_slice()),
            "\ntrials: 1 of 13 passed at 121212121212, CPU 0.075 s\n  seed 17 disagreed\n  second line\n",
        ),
    ] {
        use crate::jig::render::Text;
        use temper_client_tools_attention::finding_read::show_text;

        let mut detail = detail();
        detail.row.kind = w::FindingKind::Flake;
        detail.trials = Some(w::FlakeTrialsRow {
            claim: 1,
            pinned: Some(PIN),
            count: COUNT,
            passed,
            cpu_ms,
            waited: false,
            log: log.map(Box::from),
        });
        let mut measure = Text::measure();
        show_text(3, &detail, &mut measure);
        let mut out = Text::writing_exact(measure);
        show_text(3, &detail, &mut out);
        let printed = out.finish();
        let text = core::str::from_utf8(&printed).expect("UTF-8 finding show");
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn finding_acts_send_their_fields_and_print_the_committed_holder() {
    let mut root = root();
    let mut call = f::call(&[
        "finding",
        "file",
        "--project",
        "shop",
        "--kind",
        "red",
        "--area",
        "tests",
        "Flaky boot",
        "-",
        "--key",
        "file",
    ]);
    *call.values.get_mut(5).unwrap() = Some(Values::One(Value::Text(b"Boot twice\n".as_slice().into())));
    let call = root.submit_prepared(call, false, None);
    let w::Request::FileFinding(file) = request(&root, call) else { panic!("FileFinding") };
    assert_eq!(
        file,
        w::FileFinding {
            project: 3,
            kind: w::FindingKind::Red,
            severity: w::Severity::Medium,
            area: Some(b"tests".as_slice().into()),
            title: b"Flaky boot".as_slice().into(),
            body: b"Boot twice\n".as_slice().into(),
            proof: None,
            proof_why: None,
        }
    );
    root.adoption_answer(call, w::Outcome::Filed(w::Filed { number: 12 }));
    assert!(root.answer(call).is_none(), "the durable outcome has no holder; read it");
    serve(&mut root, call);
    assert_eq!(root.answer(call).unwrap().stdout.as_ref(), b"filed: 3/12, held by task 40\n");
    let hand = root.submit(&["finding", "hand", "3/12", "--area", "docs", "words, not code", "--key", "hand"]);
    let w::Request::HandFinding(handed) = request(&root, hand) else { panic!("HandFinding") };
    assert_eq!(
        handed,
        w::HandFinding {
            project: 3,
            number: 12,
            area: b"docs".as_slice().into(),
            why: b"words, not code".as_slice().into()
        }
    );
    root.adoption_answer(hand, w::Outcome::Handed);
    serve(&mut root, hand);
    assert_eq!(root.answer(hand).unwrap().stdout.as_ref(), b"handed: 3/12, held by task 40\n");
    for (argv, act, output) in [
        (
            &["finding", "proof", "3/12", "person", "needs a visual check", "--key", "proof"][..],
            w::Triage::Proof(w::FindingProofAct {
                proof: w::FindingProof::Person,
                why: b"needs a visual check".as_slice().into(),
            }),
            "proof changed: 3/12\n",
        ),
        (
            &["finding", "route", "3/12", "--goal", "90", "--key", "route"][..],
            w::Triage::Route(w::FindingRoute { task: 90 }),
            "routed: 3/12\n",
        ),
        (&["finding", "backlog", "3/12", "--key", "backlog"][..], w::Triage::Backlog, "backlog: 3/12\n"),
        (
            &["finding", "drop", "shop/12", "duplicate", "--key", "drop"][..],
            w::Triage::Drop(w::FindingDrop { reason: b"duplicate".as_slice().into() }),
            "dropped: 3/12\n",
        ),
    ] {
        let call = root.submit(argv);
        let w::Request::TriageFinding(triage) = request(&root, call) else { panic!("TriageFinding") };
        assert_eq!(triage, w::TriageFinding { project: 3, number: 12, act });
        root.adoption_answer(call, w::Outcome::Triaged(w::Triaged { goal: None, escalation: None }));
        assert_eq!(root.answer(call).unwrap().stdout.as_ref(), output.as_bytes());
    }
}
#[test]
fn finding_file_sends_the_proof_and_its_why() {
    let mut root = root();
    let mut call = f::call(&[
        "finding",
        "file",
        "--project",
        "shop",
        "--kind",
        "qa",
        "--proof",
        "person",
        "--why",
        "needs a visual check",
        "Glitch",
        "-",
        "--key",
        "proof-filing",
    ]);
    *call.values.get_mut(5).unwrap() = Some(Values::One(Value::Text(b"Reproduce".as_slice().into())));
    let call = root.submit_prepared(call, false, None);
    let w::Request::FileFinding(file) = request(&root, call) else { panic!("FileFinding") };
    assert_eq!(
        (file.proof, file.proof_why.as_deref()),
        (Some(w::FindingProof::Person), Some(b"needs a visual check".as_slice()))
    );
}

fn triage(root: &f::Harness, call: u32) -> w::TriageFinding {
    let client::Ask::Family { scope, record } = root.adoption_bytes(call) else { panic!("family request") };
    assert_eq!(*scope, c::Scope::Project(2));
    let w::Request::TriageFinding(triage) = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
    else {
        panic!("TriageFinding")
    };
    triage
}

const ESCALATION: u64 = 31;
const ESCALATED: &[u8] = b"escalation 31 made for 2/4, 2/5\n";

#[test]
fn finding_escalate_sends_the_group_and_prints_its_task() {
    for json in [false, true] {
        let mut root = root_at(2);
        let call = root.submit_call(f::call(f::FINDING_ESCALATE_CALL), json);
        assert_eq!(root.sends.len(), 1);
        assert_eq!(root.sent_name(call), Some(f::named("escalate-k")));
        assert_eq!(
            triage(&root, call),
            w::TriageFinding {
                project: 2,
                number: 4,
                act: w::Triage::Escalate(w::Escalate {
                    more: List::from_boxed(Box::new([5])),
                    question: b"Two tests broke in temper. Repair them?".as_slice().into(),
                    context: b"Both fail since S7 landed.".as_slice().into(),
                    choices: List::from_boxed(Box::new([
                        b"A repair goal".as_slice().into(),
                        b"Backlog them".as_slice().into()
                    ])),
                    noun: b"reds".as_slice().into(),
                    phrase: b"in temper".as_slice().into(),
                    repair: Some(0),
                    because: w::EscalateBecause::Decision,
                }),
            }
        );
        root.adoption_answer(call, escalated());
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""escalation":31,"more":[5]"#));
        } else {
            assert_eq!(printed.stdout.as_ref(), ESCALATED);
        }
        assert!(root.family_reads.is_empty());
    }
}
fn escalated() -> w::Outcome {
    w::Outcome::Triaged(w::Triaged { goal: None, escalation: Some(ESCALATION) })
}

#[test]
fn finding_escalate_replays_its_first_answer_by_key() {
    let mut root = root_at(2);
    let first = root.submit(f::FINDING_ESCALATE_CALL);
    let key = root.sent_name(first).unwrap();
    let request = root.adoption_bytes(first).clone();
    root.adoption_answer(first, escalated());
    let replay = root.submit(f::FINDING_ESCALATE_CALL);
    assert_eq!(root.sent_name(replay), Some(key));
    assert_eq!(root.adoption_bytes(replay), &request);
    root.adoption_answer(replay, escalated());
    let expected = root.answer(first).unwrap().stdout;
    assert_eq!(root.answer(replay).unwrap().stdout, expected);

    let mut restored = f::started(List::from_boxed(Box::new([skein_lib::RequestRecord {
        key,
        scope: f::PARTY,
        first_sent: None,
        request: client::Held { key: client::Key { asker: f::forge_asker(), number: 1 }, request },
    }])));
    restored.deliver(c::Delivery::Me(Box::new(f::me(f::PARTY))));
    restored.adoption_answer(0, escalated());
    let [line] = restored.kept_lines.as_slice() else { panic!("one restored answer") };
    assert_eq!(line.strip_suffix(b"\n"), Some(ESCALATED));
}

// Byte and count caps and the reserved prefixes.
#[test]
fn finding_escalate_refuses_bad_members_without_sending() {
    const QUESTION: usize = 400;
    const CHOICE: usize = 120;
    const CONTEXT: usize = 4096;
    const NOUN: usize = 64;
    const PHRASE: usize = 180;
    for (flag, bad) in [
        ("--question", ""),
        ("--question", "first\nsecond"),
        ("--question", &"x".repeat(QUESTION + 1)),
        ("--choice", ""),
        ("--choice", "first\nsecond"),
        ("--choice", &"x".repeat(CHOICE + 1)),
        ("--context", ""),
        ("--context", &"x".repeat(CONTEXT + 1)),
        ("--context", "Saw: smuggled"),
        ("--context", "details\nChoice: smuggled"),
        ("--context", "details\nFindings: smuggled"),
        ("--context", "details\nGroup: smuggled"),
        ("--noun", ""),
        ("--noun", "first\nsecond"),
        ("--noun", &"x".repeat(NOUN + 1)),
        ("--phrase", ""),
        ("--phrase", "first\nsecond"),
        ("--phrase", &"x".repeat(PHRASE + 1)),
        ("--repair", "3"),
    ] {
        let mut argv = f::FINDING_ESCALATE_CALL.to_vec();
        let at = argv.iter().position(|word| *word == flag).unwrap();
        argv[at + 1] = bad;
        refused_escalation(&argv, flag);
    }
    let mut one_choice = f::FINDING_ESCALATE_CALL.to_vec();
    let at = one_choice.iter().position(|word| *word == "--choice").unwrap();
    drop(one_choice.drain(at..at + 2));
    refused_escalation(&one_choice, "--choice");
}
fn refused_escalation(argv: &[&str], words: &str) {
    let mut root = root_at(2);
    let call = root.submit(argv);
    assert!(root.nothing_sent(), "sent an escalation despite {words}");
    let printed = root.answer(call).unwrap();
    assert_eq!(printed.status, 1, "{argv:?}");
    let text = String::from_utf8(printed.stderr.into_vec()).unwrap();
    assert!(text.contains(words), "{text}");
}

#[test]
fn finding_escalate_refuses_two_projects_or_a_repeated_finding() {
    for (finding, words) in [("3/5", "findings must be of one project"), ("2/4", "finding named twice")] {
        let mut argv = f::FINDING_ESCALATE_CALL.to_vec();
        argv[3] = finding;
        refused_escalation(&argv, words);
    }
}

#[test]
fn finding_escalate_usage_names_bounds_the_parser_checks() {
    const MAX_FINDINGS: usize = 16;
    const MAX_CHOICES: usize = 6;
    let mut no_findings = f::FINDING_ESCALATE_CALL.to_vec();
    drop(no_findings.drain(2..4));
    let mut too_many_findings = f::FINDING_ESCALATE_CALL.to_vec();
    drop(too_many_findings.splice(4..4, ["2/6"; MAX_FINDINGS - 1]));
    let mut too_many_choices = f::FINDING_ESCALATE_CALL.to_vec();
    drop(too_many_choices.splice(4..4, [["--choice", "Another"]; MAX_CHOICES - 1].into_iter().flatten()));
    let mut zero_repair = f::FINDING_ESCALATE_CALL.to_vec();
    let at = zero_repair.iter().position(|word| *word == "--repair").unwrap();
    zero_repair[at + 1] = "0";
    let mut invalid_because = f::FINDING_ESCALATE_CALL.to_vec();
    let at = invalid_because.iter().position(|word| *word == "--because").unwrap();
    invalid_because[at + 1] = "guess";
    for (argv, words) in [
        (no_findings, "findings"),
        (too_many_findings, "findings"),
        (too_many_choices, "--choice"),
        (zero_repair, "--repair"),
        (invalid_because, "--because"),
    ] {
        let text = usage_words(&argv);
        assert!(text.contains(words), "{text}");
    }
}

#[test]
fn finding_repair_sends_the_group_and_prints_the_committed_task() {
    for json in [false, true] {
        let mut root = root_at(2);
        let call = root.submit_call(
            f::call(&["finding", "repair", "2/3", "shop/5", "repair together", "--way", "goal", "--key", "repair"]),
            json,
        );
        assert_eq!(root.sends.len(), 1);
        assert_eq!(
            triage(&root, call),
            w::TriageFinding {
                project: 2,
                number: 3,
                act: w::Triage::Repair(w::FindingRepair {
                    more: List::from_boxed(Box::new([5])),
                    words: b"repair together".as_slice().into(),
                    answered: None,
                    way: Some(b"goal".as_slice().into()),
                })
            }
        );
        root.adoption_answer(call, w::Outcome::Triaged(w::Triaged { goal: Some(90), escalation: None }));
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""goal":90,"more":[5]"#));
        } else {
            assert_eq!(printed.stdout.as_ref(), b"repair started for 2/3, 2/5: task 90\n");
        }
        assert!(root.family_reads.is_empty(), "triage answers need no further read");
    }
    // The one-finding form must reserve its last positional, even when TEXT looks like a finding.
    let mut root = root_at(2);
    let call = root.submit(&["finding", "repair", "2/4", "2/5", "--answered", "31", "--key", "one"]);
    assert_eq!(
        triage(&root, call).act,
        w::Triage::Repair(w::FindingRepair {
            more: List::uncapped(),
            words: b"2/5".as_slice().into(),
            answered: Some(31),
            way: None
        })
    );
    root.adoption_answer(call, w::Outcome::Triaged(w::Triaged { goal: Some(91), escalation: None }));
    assert_eq!(root.answer(call).unwrap().stdout.as_ref(), b"repair started for 2/4: task 91\n");
}

#[test]
fn finding_repair_refuses_mixed_repeated_and_excess_findings_before_sending() {
    for findings in [["2/3", "3/5"], ["2/3", "shop/3"], ["2/3", "2/3"]] {
        let mut root = root_at(2);
        let call = root.submit(&["finding", "repair", findings[0], findings[1], "repair together", "--key", "repair"]);
        assert_eq!(root.answer(call).unwrap().status, 2);
        assert!(root.nothing_sent());
    }
    let names = [
        "2/1", "2/2", "2/3", "2/4", "2/5", "2/6", "2/7", "2/8", "2/9", "2/10", "2/11", "2/12", "2/13", "2/14", "2/15",
        "2/16", "2/17",
    ];
    for count in [16, 17] {
        let mut argv = List::uncapped();
        argv.push("finding").unwrap();
        argv.push("repair").unwrap();
        for name in names.iter().take(count) {
            argv.push(*name).unwrap();
        }
        for word in ["repair together", "--key", "repair"] {
            argv.push(word).unwrap();
        }
        if count == 17 {
            f::parse(argv.as_slice()).expect_err("at most sixteen findings");
        } else {
            let mut root = root_at(2);
            let call = root.submit(argv.as_slice());
            let w::Triage::Repair(repair) = triage(&root, call).act else { panic!("repair") };
            assert_eq!(repair.more.len(), 15);
            assert_eq!(repair.more.as_slice().last(), Some(&16));
        }
    }
    assert!(f::parse(&["finding", "repair", "2/3", "repair together"]).is_err(), "key required");
    assert!(f::parse(&["finding", "repair", "repair together", "--key", "repair"]).is_err(), "finding required");
    let mut root = root_at(2);
    let mut call = f::call(&["finding", "repair", "2/3", "repair together", "--key", "repair"]);
    let mut findings = List::uncapped();
    for _ in 0_u32..17 {
        findings.push(Value::Text(b"2/3".as_slice().into())).unwrap();
    }
    *call.values.get_mut(0).unwrap() = Some(Values::Many(findings.into_boxed()));
    let call = root.submit_call(call, false);
    assert_eq!(root.answer(call).unwrap().status, 2);
    assert!(root.nothing_sent());
    for words in ["", &"x".repeat(4097)] {
        let mut root = root_at(2);
        let call = root.submit(&["finding", "repair", "2/3", words, "--key", "repair"]);
        assert_eq!(root.answer(call).unwrap().status, 2);
        assert!(root.nothing_sent());
    }
}

#[test]
fn finding_blame_sends_both_commit_lengths_or_none_and_prints_the_landing() {
    for (commit, bytes, printed) in [
        (
            "1234567890abcdef1234567890abcdef12345678",
            &b"\x12\x34\x56\x78\x90\xab\xcd\xef\x12\x34\x56\x78\x90\xab\xcd\xef\x12\x34\x56\x78"[..],
            b"blamed: 2/3 on landing 1234567890ab\n".as_slice(),
        ),
        (
            "abababababababababababababababababababababababababababababababab",
            &[0xab; 32][..],
            b"blamed: 2/3 on landing abababababab\n".as_slice(),
        ),
    ] {
        let mut root = root_at(2);
        let call = root.submit(&["finding", "blame", "2/3", "--landing", commit, "this landing", "--key", "blame"]);
        assert_eq!(
            triage(&root, call),
            w::TriageFinding {
                project: 2,
                number: 3,
                act: w::Triage::Blame(w::FindingBlameAct {
                    landing: Some(bytes.into()),
                    why: b"this landing".as_slice().into()
                })
            }
        );
        assert_eq!(root.sends.len(), 1);
        root.adoption_answer(call, w::Outcome::Triaged(w::Triaged { goal: None, escalation: None }));
        assert_eq!(root.answer(call).unwrap().stdout.as_ref(), printed);
    }
    let mut root = root_at(2);
    let call = root.submit(&["finding", "blame", "2/3", "--none", "no landing", "--key", "blame"]);
    assert_eq!(
        triage(&root, call).act,
        w::Triage::Blame(w::FindingBlameAct { landing: None, why: b"no landing".as_slice().into() })
    );
    root.adoption_answer(call, w::Outcome::Triaged(w::Triaged { goal: None, escalation: None }));
    assert_eq!(root.answer(call).unwrap().stdout.as_ref(), b"blamed: 2/3 on no landing\n");
}

#[test]
fn finding_blame_refuses_missing_conflicting_flags_bad_commits_and_missing_keys() {
    for argv in [
        &["finding", "blame", "2/3", "why", "--key", "blame"][..],
        &[
            "finding",
            "blame",
            "2/3",
            "--landing",
            "1234567890abcdef1234567890abcdef12345678",
            "--none",
            "why",
            "--key",
            "blame",
        ][..],
        &["finding", "blame", "2/3", "--none", "why"][..],
        &["finding", "blame", "2/3", "--landing", "1234567890abcdef1234567890abcdef12345678", "why"][..],
    ] {
        assert!(f::parse(argv).is_err(), "{argv:?}");
    }
    for commit in [
        "1234",
        "z234567890abcdef1234567890abcdef12345678",
        "1234567890abcdef1234567890abcdef1234567",
        "1234567890abcdef1234567890abcdef123456789",
    ] {
        let mut root = root_at(2);
        let call = root.submit(&["finding", "blame", "2/3", "--landing", commit, "why", "--key", "blame"]);
        assert_eq!(root.answer(call).unwrap().status, 2);
        assert!(root.nothing_sent());
    }
    for why in ["", &"x".repeat(201)] {
        let mut root = root_at(2);
        let call = root.submit(&["finding", "blame", "2/3", "--none", why, "--key", "blame"]);
        assert_eq!(root.answer(call).unwrap().status, 2);
        assert!(root.nothing_sent());
    }
}

#[test]
fn finding_triage_prints_act_refusal_words_whole_but_keeps_field_refusals_named() {
    for argv in [
        &["finding", "repair", "2/3", "repair together", "--key", "repair"][..],
        &["finding", "blame", "2/3", "--none", "why", "--key", "blame"][..],
        f::FINDING_ESCALATE_CALL,
    ] {
        for words in ["x".repeat(1024), "why".into()] {
            let mut root = root_at(2);
            let call = root.submit(argv);
            root.adoption_answer(
                call,
                w::Outcome::FindingRefused(w::FindingRefused {
                    reason: w::FindingRefusal::Words(w::FindingWords { field: words.as_bytes().into() }),
                }),
            );
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 2);
            assert!(skein_lib::bytes::find(&printed.stderr, words.as_bytes()).is_some());
            assert_eq!(
                skein_lib::bytes::find(&printed.stderr, b"finding words past their bounds:").is_some(),
                words == "why"
            );
        }
    }
}

#[test]
fn finding_reads_print_areas_triager_and_the_whole_finding() {
    for json in [false, true] {
        let mut root = root();
        let list =
            root.submit_call(f::call(&["finding", "list", "--project", "shop", "--state", "new", "--mine"]), json);
        deliver(&mut root, Some(w::FindingState::New), true);
        let printed = root.answer(list).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""areas":[{"name":"tests""#));
            assert!(f::has(&printed, br#""cut":true"#));
        } else {
            assert_eq!(printed.stdout.as_ref(), "tests owner task 40, held by task 40: Tests and their fixtures\ntriager owner role 0, held by task 41\n3/12 · new · red · medium · tests · task 40 · - · Flaky boot\n[cut]\n".as_bytes());
        }
        let show = root.submit_prepared(f::call(&["finding", "show", "shop/12"]), json, None);
        let client::Readable::Family { scope, record, .. } = &root.family_reads.get(&show).unwrap().1 else {
            panic!("family read")
        };
        assert_eq!(*scope, c::Scope::Project(3));
        let reading = w::Reading::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&record.bytes)).unwrap();
        assert_eq!(&reading.read, &w::Read::Finding(w::FindingRead { project: 3, number: 12 }));
        let detail = w::FindingDetail {
            row: {
                let mut parts = row();
                parts.goal = Some(90);
                parts.reason = Some(b"duplicate".as_slice().into());
                parts.kind = w::FindingKind::Qa;
                parts.proof = w::FindingProof::Person;
                parts.proof_why = Some(b"needs a visual check".as_slice().into());
                parts
            },
            body: b"Boot twice".as_slice().into(),
            filer: w::Filer::Party(w::HolderParty { number: 8 }),
            blame: None,
            outlook: Box::new([]),
            rate: None,
            trials: None,
        };
        let answer = w::FindingAnswer { result: w::FindingResult::Finding(Box::new(detail)) };
        root.serve_readout(
            show,
            client::Readout::Family { family: wire::FORGE, record: Some(wire::finding_answer(&answer)) },
        );
        let printed = root.answer(show).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""body":"Boot twice""#));
            assert!(f::has(&printed, br#""proof":"person","proof_why":"needs a visual check""#));
        } else {
            assert!(f::has(&printed, b"\nproof: person, because needs a visual check\n"));
            assert!(f::has(&printed, b"filer: party 8\nfiled: 77\nhanded on: words, not code\ngoal: task 90\ndropped: duplicate\n\nBoot twice\n"));
        }
        assert_eq!(root.watches.len(), 0, "reads close the findings watch");
    }
}
fn goal_document(rows: Vec<w::FindingRow>, cut: bool) -> w::Findings {
    let mut parts = document();
    parts.project = 2;
    parts.rows = List::from_boxed(rows.into_boxed_slice());
    parts.cut = cut;
    parts
}
fn goal_filter() -> client::Watchable {
    filtered(2, w::FindingsFilter::Goal(w::FindingsGoal { goal: 820 }))
}
fn red(number: u32, state: w::FindingState, title: &[u8]) -> w::FindingRow {
    let mut parts = row();
    parts.number = number;
    parts.state = state;
    parts.title = title.into();
    parts.goal = if parts.state == w::FindingState::Routed { Some(830) } else { None };
    parts.reason = if parts.state == w::FindingState::Dropped { Some(b"duplicate".as_slice().into()) } else { None };
    parts
}
fn goal_task() -> c::Task {
    let mut task = f::goal(820, c::WaitsOn::Nothing);
    task.project = 2;
    task
}
#[test]
fn goal_show_reads_the_task_then_its_reds_uncleared_first_in_every_place() {
    let mut cleared = red(9, w::FindingState::Routed, b"1 test fails in nightly since S7 landed");
    cleared.cleared = Some(clearing());
    let rows = vec![
        cleared,
        red(14, w::FindingState::Routed, b"3 tests fail in nightly since S7 landed"),
        red(13, w::FindingState::New, b"Waiting"),
        red(12, w::FindingState::Backlog, b"Backlogged"),
        red(11, w::FindingState::Dropped, b"Dropped"),
        {
            let mut parts = red(10, w::FindingState::Routed, b"Repairing");
            parts.goal = None;
            parts
        },
    ];
    for json in [false, true] {
        let mut root = root();
        let call = root.submit_prepared(f::call(&["goal", "show", "820"]), json, None);
        assert_eq!(root.reads.get(&call).unwrap().1, c::Read::Task { task: 820 });
        assert!(root.watches.is_empty(), "read the task before the findings");
        root.serve(call, f::task_result(goal_task()));
        assert!(root.answer(call).is_none(), "the task alone does not complete goal show");
        deliver_document(&mut root, &goal_filter(), &goal_document(rows.clone(), true));
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        let ordinary = root.submit_prepared(f::call(&["task", "show", "820"]), json, None);
        root.serve(ordinary, f::task_result(goal_task()));
        let task = root.answer(ordinary).unwrap();
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            let text = String::from_utf8(printed.stdout.into_vec()).unwrap();
            assert!(
                text.starts_with(&format!(
                    "{{\"task\":{},\"reds\":[",
                    String::from_utf8(task.stdout.into_vec()).unwrap()
                ))
            );
            for place in [
                r#""stands":{"kind":"repairing","goal":830}"#,
                r#""stands":{"kind":"waiting"}"#,
                r#""stands":{"kind":"backlog"}"#,
                r#""stands":{"kind":"dropped","reason":"duplicate"}"#,
                r#""stands":{"kind":"repairing"}"#,
                r#""stands":{"kind":"cleared","tier":"nightly","run":412}"#,
            ] {
                assert!(text.contains(place), "{place}: {text}");
            }
            let order: Vec<usize> =
                [14u32, 13, 12, 11, 10, 9].iter().map(|n| text.find(&format!("\"number\":{n},")).unwrap()).collect();
            assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(text.ends_with("],\"cut\":true}"));
        } else {
            let suffix = printed.stdout.strip_prefix(task.stdout.as_ref()).expect("task show's document, unchanged");
            assert_eq!(suffix, "reds after landing:\n  2/14 3 tests fail in nightly since S7 landed · being repaired by goal 830\n  2/13 Waiting · waiting for triage\n  2/12 Backlogged · in the backlog\n  2/11 Dropped · dropped: duplicate\n  2/10 Repairing · being repaired\n  2/9 1 test fails in nightly since S7 landed · cleared by nightly run 412\n[cut]\n".as_bytes());
        }
        assert!(root.watches.is_empty());
    }
}
#[test]
fn goal_show_prints_none_and_cut_for_a_goal_or_other_task_live_or_ended() {
    for goal in [false, true] {
        for ended in [false, true] {
            for cut in [false, true] {
                for json in [false, true] {
                    let mut root = root();
                    let mut task = goal_task();
                    if !goal {
                        task.goal = None;
                    }
                    let page = if ended { f::ended_task_result(task, c::Ending::Done) } else { f::task_result(task) };
                    let ordinary = root.submit_prepared(f::call(&["task", "show", "820"]), json, None);
                    root.serve(ordinary, page.clone());
                    let document = root.answer(ordinary).unwrap();
                    let call = root.submit_prepared(f::call(&["goal", "show", "820"]), json, None);
                    root.serve(call, page);
                    deliver_document(&mut root, &goal_filter(), &goal_document(vec![], cut));
                    let printed = root.answer(call).unwrap();
                    assert_eq!(printed.status, 0);
                    if json {
                        let expected = format!(
                            "{{\"task\":{},\"reds\":[],\"cut\":{cut}}}",
                            String::from_utf8(document.stdout.into_vec()).unwrap()
                        );
                        assert_eq!(printed.stdout.as_ref(), expected.as_bytes());
                    } else {
                        let suffix = printed.stdout.strip_prefix(document.stdout.as_ref()).unwrap();
                        assert_eq!(
                            suffix,
                            if cut {
                                b"reds after landing: none\n[cut]\n".as_slice()
                            } else {
                                b"reds after landing: none\n"
                            }
                        );
                    }
                    assert!(root.watches.is_empty());
                }
            }
        }
    }
}
#[test]
fn goal_show_keeps_supplemental_task_words_and_refuses_a_missing_task() {
    let mut root = root();
    let call = root.submit(&["goal", "show", "820"]);
    let mut task = goal_task();
    task.spec.specification.words = f::document_text(b"First");
    task.spec.specification.words.cut = true;
    root.serve(call, f::task_result(task));
    assert_eq!(
        root.reads.get(&call).unwrap().1,
        c::Read::TaskText { task: 820, field: c::TaskTextField::Specification, from: 5 }
    );
    assert!(root.watches.is_empty(), "finish the task's source before its findings");
    root.serve(call, c::ReadResult::None(c::ReadNone::Unknown));
    deliver_document(&mut root, &goal_filter(), &goal_document(vec![], false));
    let printed = root.answer(call).expect("refused supplemental words keep the prefix and continuation");
    assert_eq!(printed.status, 0);
    assert!(f::has(&printed, b"asked: First"));
    assert!(f::has(&printed, b"task text 820 --field specification --from 0"));
    assert!(printed.stdout.ends_with(b"reds after landing: none\n"));
    let missing = root.submit(&["goal", "show", "821"]);
    root.serve(missing, c::ReadResult::None(c::ReadNone::Unknown));
    assert_eq!(root.answer(missing).unwrap().status, 2);
    assert!(root.watches.is_empty());
}
fn blamed_goal(goal: u64, milestone: Option<u64>, person: Option<u64>) -> w::BlamedGoal {
    w::BlamedGoal { goal, milestone, person }
}
fn landing(goals: Vec<w::BlamedGoal>) -> w::BlamedLanding {
    let mut commit = [0; 32];
    commit[..6].copy_from_slice(&[0x1a, 0x2b, 0x3c, 0x4d, 0x5e, 0x6f]);
    w::BlamedLanding { members: List::with_capacity(0), commit, goals: List::from_boxed(goals.into_boxed_slice()) }
}
#[test]
fn finding_show_prints_blame_landings_and_clearing_before_the_body() {
    for (blame, text, json_blame) in [
        (
            Some((w::BlameStrength::Owned, vec![landing(vec![blamed_goal(820, Some(812), Some(4))])])),
            "blame: owned\n  landing 1a2b3c4d5e6f: goal 820 in milestone 812, person 4\ncleared: nightly run 412 at 2026-11-19T09:40Z\n",
            r#""blame":{"strength":"owned","landings":[{"commit":"1a2b3c4d5e6f0000000000000000000000000000000000000000000000000000","goals":[{"goal":820,"milestone":812,"person":4}]}]}"#,
        ),
        (
            Some((
                w::BlameStrength::Suspected,
                vec![
                    landing(vec![blamed_goal(820, None, Some(4)), blamed_goal(821, Some(812), None)]),
                    landing(vec![]),
                ],
            )),
            "blame: suspected\n  landing 1a2b3c4d5e6f: goal 820, person 4; goal 821 in milestone 812\n  landing 1a2b3c4d5e6f: no goal\ncleared: nightly run 412 at 2026-11-19T09:40Z\n",
            r#""blame":{"strength":"suspected","landings":[{"commit":"1a2b3c4d5e6f0000000000000000000000000000000000000000000000000000","goals":[{"goal":820,"milestone":null,"person":4},{"goal":821,"milestone":812,"person":null}]},{"commit":"1a2b3c4d5e6f0000000000000000000000000000000000000000000000000000","goals":[]}]}"#,
        ),
        (
            Some((w::BlameStrength::Unblamed, vec![landing(vec![])])),
            "blame: none\n  landing 1a2b3c4d5e6f: no goal\ncleared: nightly run 412 at 2026-11-19T09:40Z\n",
            r#""blame":{"strength":"none","landings":[{"commit":"1a2b3c4d5e6f0000000000000000000000000000000000000000000000000000","goals":[]}]}"#,
        ),
        (None, "cleared: nightly run 412 at 2026-11-19T09:40Z\n", r#""blame":null"#),
    ] {
        for json in [false, true] {
            let mut root = root();
            let call = root.submit_prepared(f::call(&["finding", "show", "3/12"]), json, None);
            let mut parts = row();
            parts.reason = Some(b"duplicate".as_slice().into());
            parts.cleared = Some(clearing());
            let blame = blame.clone().map(|(strength, landings)| w::FindingBlame {
                strength,
                landings: List::from_boxed(landings.into_boxed_slice()),
            });
            let outlook: &[u8] = if blame.is_some() { b"Repair: you decide\nAttempts: 0 of 2" } else { b"" };
            let detail = w::FindingDetail {
                row: parts,
                body: b"Boot twice".as_slice().into(),
                filer: w::Filer::Party(w::HolderParty { number: 8 }),
                blame: blame.clone(),
                outlook: outlook.into(),
                rate: None,
                trials: None,
            };
            let answer = w::FindingAnswer { result: w::FindingResult::Finding(Box::new(detail)) };
            root.serve_readout(
                call,
                client::Readout::Family { family: wire::FORGE, record: Some(wire::finding_answer(&answer)) },
            );
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 0);
            if json {
                f::unique_keys(&printed.stdout).unwrap();
                assert!(f::has(&printed, json_blame.as_bytes()), "{}", String::from_utf8_lossy(&printed.stdout));
                assert!(f::has(&printed, br#""cleared":{"tier":"nightly","run":412,"at":1795081200000000000}"#));
                let field: &[u8] = if blame.is_some() {
                    br#""outlook":"Repair: you decide\nAttempts: 0 of 2""#
                } else {
                    br#""outlook":null"#
                };
                assert!(f::has(&printed, field));
            } else {
                assert!(
                    f::has(&printed, format!("dropped: duplicate\n{text}\nBoot twice\n").as_bytes()),
                    "{}",
                    String::from_utf8_lossy(&printed.stdout)
                );
                if blame.is_none() {
                    assert!(!f::has(&printed, b"blame:"));
                    assert!(printed.stdout.ends_with(b"\nBoot twice\n"));
                } else {
                    assert!(printed.stdout.ends_with(b"\nBoot twice\n\nRepair: you decide\nAttempts: 0 of 2\n"));
                }
            }
        }
    }
}
fn filtered(project: u32, filter: w::FindingsFilter) -> client::Watchable {
    let subject = w::FindingsSubject { project, filter };
    let watch = w::Watching { watch: w::Watch::Findings(subject) };
    client::Watchable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::watching(&watch) },
    }
}
fn clearing() -> w::FindingClearing {
    w::FindingClearing { tier: b"nightly".as_slice().into(), run: 412, at: 1_795_081_200_000_000_000 }
}
pub(super) fn deliver_document(root: &mut f::Harness, subject: &client::Watchable, document: &w::Findings) {
    let watch = root.watch_token(subject);
    root.client(client::Event::Up {
        up: client::Up::FamilyDelivered {
            watch,
            record: client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::findings(document),
            },
            digest: [0; 32],
        },
    });
}
#[test]
fn finding_list_prints_named_charter_owners_in_text_and_json() {
    let mut doc = document();
    let owner = w::AreaOwner::CharterNamed(w::AreaCharterNamed { name: b"triager".as_slice().into() });
    doc.areas.get_mut(0).unwrap().owner = Some(owner.clone());
    doc.triager = Some(owner);
    let subject = filtered(doc.project, w::FindingsFilter::Triage(w::FindingsTriage { state: None, mine: false }));
    for json in [false, true] {
        let mut root = root();
        let call = root.submit_call(f::call(&["finding", "list", "--project", "shop"]), json);
        deliver_document(&mut root, &subject, &doc);
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""owner":{"charter":"triager"}"#));
            assert!(f::has(&printed, br#""triager":{"charter":"triager"}"#));
        } else {
            assert!(f::has(&printed, b"tests owner charter triager, held by task 40"));
            assert!(f::has(&printed, b"triager owner charter triager, held by task 41"));
        }
    }
}

#[test]
fn finding_list_prints_the_home_revision_and_unowned_area() {
    let mut doc = document();
    let area = doc.areas.get_mut(0).unwrap();
    area.owner = None;
    area.holder = None;
    doc.areas_from =
        Some(w::FileRevision { number: 7, commit: b"abcdabcdabcd1111111111111111111111111111".as_slice().into() });
    let subject = filtered(doc.project, w::FindingsFilter::Triage(w::FindingsTriage { state: None, mine: false }));
    for json in [false, true] {
        let mut root = root();
        let call = root.submit_call(f::call(&["finding", "list", "--project", "shop"]), json);
        deliver_document(&mut root, &subject, &doc);
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""owner":null"#));
            assert!(f::has(
                &printed,
                br#""areas_from":{"number":7,"commit":"abcdabcdabcd1111111111111111111111111111"}"#
            ));
        } else {
            assert!(f::has(&printed, b"areas from .temper/areas.toml at abcdabcdabcd\ntests no owner: "));
        }
    }
}

#[test]
fn finding_list_filters_blame_and_prints_clearing_and_row_fields() {
    for (flag, task, filter) in [
        ("--goal", "820", w::FindingsFilter::Goal(w::FindingsGoal { goal: 820 })),
        ("--milestone", "812", w::FindingsFilter::Milestone(w::FindingsMilestone { milestone: 812 })),
    ] {
        for json in [false, true] {
            let mut root = root();
            let call = root.submit_call(f::call(&["finding", "list", "--project", "shop", flag, task]), json);
            let mut parts = document();
            let mut cleared = row();
            cleared.goal = Some(830);
            cleared.reason = Some(b"duplicate".as_slice().into());
            cleared.cleared = Some(clearing());
            parts.rows = List::from_boxed(Box::new([cleared, row()]));
            deliver_document(&mut root, &filtered(3, filter.clone()), &parts);
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 0);
            if json {
                f::unique_keys(&printed.stdout).unwrap();
                assert!(f::has(&printed, br#""goal":830,"reason":"duplicate","cleared":{"tier":"nightly","run":412,"at":1795081200000000000}"#));
                assert!(f::has(&printed, br#""goal":null,"reason":null,"cleared":null"#));
            } else {
                assert!(f::has(&printed, "Flaky boot · cleared by nightly run 412\n".as_bytes()));
            }
            assert!(root.watches.is_empty());
        }
    }
}
fn usage_words(argv: &[&str]) -> String {
    let why = f::parse(argv).expect_err("usage error");
    let bytes: Vec<&[u8]> = argv.iter().map(|word| word.as_bytes()).collect();
    let mut measure = skein_lib::Writer::measure(512);
    crate::table::refusal(why, &bytes, &mut measure).unwrap();
    let mut text = skein_lib::Writer::new(measure.written());
    crate::table::refusal(why, &bytes, &mut text).unwrap();
    String::from_utf8(text.finish().into_vec()).unwrap()
}
#[test]
fn finding_list_and_show_name_a_tier_no_longer_run() {
    let retired = w::FindingRow { no_longer_run: Some(b"nightly".as_slice().into()), ..row() };
    let ordinary = w::FindingRow { number: 11, ..row() };
    let mut doc = document();
    doc.rows = List::from_boxed(Box::new([retired.clone(), ordinary]));
    let subject = finding::subject(doc.project, None, false);
    for json in [false, true] {
        let mut root = root();
        let list = root.submit_call(f::call(&["finding", "list", "--project", "shop"]), json);
        deliver_document(&mut root, &subject, &doc);
        let list = root.answer(list).unwrap();
        assert_eq!(list.status, 0);
        if json {
            f::unique_keys(&list.stdout).unwrap();
            assert!(f::has(&list, br#""cleared":null,"no_longer_run":"nightly""#));
            assert!(f::has(&list, br#""cleared":null,"no_longer_run":null"#));
        } else {
            assert!(list.stdout.ends_with("3/12 · new · red · medium · tests · task 40 · - · Flaky boot · tier nightly, no longer run\n3/11 · new · red · medium · tests · task 40 · - · Flaky boot\n[cut]\n".as_bytes()));
        }
        let show = root.submit_prepared(f::call(&["finding", "show", "3/12"]), json, None);
        let detail = w::FindingDetail {
            row: retired.clone(),
            body: b"Boot twice".as_slice().into(),
            filer: w::Filer::Party(w::HolderParty { number: 8 }),
            blame: Some(w::FindingBlame { strength: w::BlameStrength::Unblamed, landings: List::uncapped() }),
            outlook: Box::new([]),
            rate: None,
            trials: None,
        };
        let answer = w::FindingAnswer { result: w::FindingResult::Finding(Box::new(detail)) };
        root.serve_readout(
            show,
            client::Readout::Family { family: wire::FORGE, record: Some(wire::finding_answer(&answer)) },
        );
        let show = root.answer(show).unwrap();
        assert_eq!(show.status, 0);
        if json {
            f::unique_keys(&show.stdout).unwrap();
            assert!(f::has(&show, br#""cleared":null,"no_longer_run":"nightly""#));
        } else {
            assert_eq!(show.stdout.as_ref(), "3/12 · new · red · medium · tests · task 40 · Flaky boot\nproof: runs\nfiler: party 8\nfiled: 77\nhanded on: words, not code\nblame: none\ntier nightly, no longer run\n\nBoot twice\n".as_bytes());
        }
    }
}
#[test]
fn finding_list_refuses_mixed_filters_naming_the_flags() {
    for (left, right) in [
        (&["--goal", "820"][..], &["--milestone", "812"][..]),
        (&["--goal", "820"][..], &["--state", "new"][..]),
        (&["--goal", "820"][..], &["--mine"][..]),
        (&["--milestone", "812"][..], &["--state", "new"][..]),
        (&["--milestone", "812"][..], &["--mine"][..]),
    ] {
        let mut argv = vec!["finding", "list", "--project", "2"];
        argv.extend_from_slice(left);
        argv.extend_from_slice(right);
        let text = usage_words(&argv);
        assert!(text.contains(left[0]) && text.contains(right[0]), "{text}");
        // Prepared calls bypass argv but must still be usage failures, sending nothing.
        let mut call = f::call(&["finding", "list", "--project", "2"]);
        for words in [left, right] {
            let (index, value) = match words[0] {
                "--goal" => (3, Value::Number(820)),
                "--milestone" => (4, Value::Number(812)),
                "--state" => (1, Value::Word(0)),
                "--mine" => (2, Value::Switch),
                _ => unreachable!(),
            };
            *call.values.get_mut(index).unwrap() = Some(Values::One(value));
        }
        let mut root = root();
        let number = root.submit_call(call, false);
        let printed = root.answer(number).unwrap();
        assert_eq!(printed.status, 1);
        let text = String::from_utf8(printed.stderr.into_vec()).unwrap();
        assert!(text.contains(left[0]) && text.contains(right[0]), "{text}");
        assert!(root.nothing_sent());
    }
}
#[test]
fn finding_refuses_other_forms_and_names_the_areas_on_refusal() {
    for name in ["12", "shop", "/12", "3/", "3/0", "3/12/2", "4294967296/12", "3/no"] {
        assert!(f::parse(&["finding", "drop", name, "duplicate", "--key", "drop"]).is_err(), "{name}");
    }
    let mut root = root();
    let mut invalid = f::call(&["finding", "drop", "3/12", "duplicate", "--key", "drop"]);
    *invalid.values.get_mut(0).unwrap() = Some(Values::One(Value::Text(b"12".as_slice().into())));
    let invalid = root.submit_call(invalid, false);
    assert_eq!(root.answer(invalid).unwrap().status, 1);
    assert!(root.nothing_sent());
    let call = root.submit(&["finding", "hand", "3/12", "--area", "missing", "wrong area", "--key", "missing"]);
    let why = w::FindingRefusal::NoArea(w::FindingAreas {
        areas: List::from_boxed(Box::new([b"tests".as_slice().into(), b"docs".as_slice().into()])),
    });
    root.adoption_answer(call, w::Outcome::FindingRefused(w::FindingRefused { reason: why }));
    let printed = root.answer(call).unwrap();
    assert_eq!(printed.status, 2);
    assert!(skein_lib::bytes::find(&printed.stderr, b"no area missing in project 3; its areas: tests, docs").is_some());
    assert_eq!(crate::table::TOOLS[usize::from(rows::FINDING_SHOW_AT)].name, b"finding show");
}

#[test]
fn finding_show_and_list_print_delivery_in_text_and_json() {
    use w::{FindingDeferUntil as Until, FindingDelivery as Delivery, FindingHoldingState as State};
    let held =
        |state, raised| Some(Delivery::Held(w::FindingHeld { task: 17817, generation: 2, since: 10, state, raised }));
    let deferred = |until| {
        held(State::Deferred(w::FindingDeferred { until, words: b"grouping with 2/162".as_slice().into() }), false)
    };
    let base = r#""task":17817,"generation":2,"since":10"#;
    for (delivery, short, holding_line, json_delivery) in [
        (
            held(State::Delivered, false),
            "unheard",
            "holding: task 17817, generation 2, unheard since 10\n",
            format!(r#"{{"state":"unheard",{base},"raised":false}}"#),
        ),
        (
            held(State::Delivered, true),
            "unheard",
            "holding: task 17817, generation 2, unheard since 10, raised to the project's owners\n",
            format!(r#"{{"state":"unheard",{base},"raised":true}}"#),
        ),
        (
            held(State::Blocked, false),
            "blocked",
            "holding: task 17817, generation 2, blocked since 10\n",
            format!(r#"{{"state":"blocked",{base},"raised":false}}"#),
        ),
        (
            held(State::Blocked, true),
            "blocked",
            "holding: task 17817, generation 2, blocked since 10, raised to the project's owners\n",
            format!(r#"{{"state":"blocked",{base},"raised":true}}"#),
        ),
        (
            held(State::Heard(w::FindingHeard { attempt: 3, at: 20 }), false),
            "owed",
            "holding: task 17817, generation 2, owed: heard by attempt 3 at 20\n",
            format!(r#"{{"state":"owed",{base},"raised":false,"attempt":3,"at":20}}"#),
        ),
        (
            deferred(Until::Answer(w::FindingAnswerCondition { question: 41 })),
            "deferred until the answer to question 41",
            "holding: task 17817, generation 2, deferred until the answer to question 41, because grouping with 2/162\n",
            format!(
                r#"{{"state":"deferred",{base},"raised":false,"until":{{"answer":41}},"words":"grouping with 2/162"}}"#
            ),
        ),
        (
            deferred(Until::Task(w::FindingTaskCondition { task: 57 })),
            "deferred until task 57 ends",
            "holding: task 17817, generation 2, deferred until task 57 ends, because grouping with 2/162\n",
            format!(
                r#"{{"state":"deferred",{base},"raised":false,"until":{{"task":57}},"words":"grouping with 2/162"}}"#
            ),
        ),
        (
            deferred(Until::At(w::FindingTimeCondition { at: 30 })),
            "deferred until Unix-epoch ns 30",
            "holding: task 17817, generation 2, deferred until Unix-epoch ns 30, because grouping with 2/162\n",
            format!(
                r#"{{"state":"deferred",{base},"raised":false,"until":{{"at":30}},"words":"grouping with 2/162"}}"#
            ),
        ),
        (
            held(State::Settled, false),
            "settled",
            "holding: task 17817, generation 2, settled\n",
            format!(r#"{{"state":"settled",{base},"raised":false}}"#),
        ),
        (Some(Delivery::Unknown), "delivery unknown", "holding: delivery unknown\n", r#"{"state":"unknown"}"#.into()),
        (None, "-", "", "null".into()),
    ] {
        check_delivery_row(delivery, short, holding_line, &json_delivery);
    }
}

fn check_delivery_row(delivery: Option<w::FindingDelivery>, short: &str, holding_line: &str, json_delivery: &str) {
    let (holder, holder_words, holder_json) = if delivery.is_some() {
        (w::Holder::Task(w::HolderTask { number: 17817 }), "task 17817", r#"{"task":17817}"#)
    } else {
        (w::Holder::Party(w::HolderParty { number: 8 }), "party 8", r#"{"party":8}"#)
    };
    let row = w::FindingRow { holder, delivery, ..row() };
    let mut doc = document();
    doc.rows = List::from_boxed(Box::new([row.clone()]));
    let detail = w::FindingDetail {
        row,
        body: b"Boot twice".as_slice().into(),
        filer: w::Filer::Party(w::HolderParty { number: 8 }),
        blame: None,
        outlook: Box::new([]),
        rate: None,
        trials: None,
    };
    let answer = w::FindingAnswer { result: w::FindingResult::Finding(Box::new(detail)) };
    let subject = finding::subject(doc.project, None, false);
    let json_fields = format!(r#""holder":{holder_json},"delivery":{json_delivery},"at":77"#);
    for json in [false, true] {
        let mut root = root();
        let list = root.submit_call(f::call(&["finding", "list", "--project", "shop"]), json);
        deliver_document(&mut root, &subject, &doc);
        let list = root.answer(list).unwrap();
        assert_eq!(list.status, 0);
        let show = root.submit_prepared(f::call(&["finding", "show", "3/12"]), json, None);
        root.serve_readout(
            show,
            client::Readout::Family { family: wire::FORGE, record: Some(wire::finding_answer(&answer)) },
        );
        let show = root.answer(show).unwrap();
        assert_eq!(show.status, 0);
        if json {
            for printed in [&list, &show] {
                f::unique_keys(&printed.stdout).unwrap();
                assert!(f::has(printed, json_fields.as_bytes()), "{json_fields}");
            }
        } else {
            let expected =
                format!("3/12 · new · red · medium · tests · {holder_words} · {short} · Flaky boot\n[cut]\n");
            assert!(list.stdout.ends_with(expected.as_bytes()), "{expected}");
            let expected = format!(
                "3/12 · new · red · medium · tests · {holder_words} · Flaky boot\nproof: runs\nfiler: party 8\nfiled: 77\n{holding_line}handed on: words, not code\n\nBoot twice\n"
            );
            assert_eq!(show.stdout.as_ref(), expected.as_bytes());
        }
    }
}

#[test]
fn finding_accept_and_reject_send_an_answer_and_print_its_result() {
    let mut root = root();
    let accept = root.submit(&["finding", "accept", "3/12", "--key", "accept-fix"]);
    let reject = root.submit(&["finding", "reject", "shop/12", "reset still fails", "--key", "reject-fix"]);
    for (call, accept, why) in [(accept, true, None), (reject, false, Some(b"reset still fails".as_slice()))] {
        let w::Request::AnswerFinding(answer) = request(&root, call) else { panic!("AnswerFinding") };
        assert_eq!(answer, w::AnswerFinding { project: 3, number: 12, claim: None, accept, why: why.map(Box::from) });
        root.adoption_answer(call, w::Outcome::Triaged(w::Triaged { goal: None, escalation: None }));
    }
    assert_eq!(root.answer(accept).unwrap().stdout.as_ref(), b"accepted: 3/12\n");
    assert!(root.answer(reject).is_none(), "read the holder selected by rejection");
    serve(&mut root, reject);
    assert_eq!(root.answer(reject).unwrap().stdout.as_ref(), b"rejected: 3/12, back to task 40\n");
}

#[test]
fn finding_show_prints_the_person_asked_and_the_person_who_proved_it() {
    let mut root = root();
    let at = 60 * 1_000_000_000;
    for accepted in [false, true] {
        let call = root.submit(&["finding", "show", "3/12"]);
        let mut row = row();
        row.state = w::FindingState::Claimed;
        row.proof = w::FindingProof::Person;
        if accepted {
            row.proved = Some(w::FindingProvedRow {
                claim: 3,
                at,
                evidence: w::FindingEvidence::Person(w::ProvedPersonRow { party: 8 }),
            });
        } else {
            row.ask = Some(w::FindingAskRow { claim: 3, asked: Some(8), since: at, raised: true, why: None });
        }
        let detail = w::FindingDetail {
            row,
            body: b"Boot twice".as_slice().into(),
            filer: w::Filer::Party(w::HolderParty { number: 8 }),
            blame: None,
            outlook: Box::new([]),
            rate: None,
            trials: None,
        };
        let answer = w::FindingAnswer { result: w::FindingResult::Finding(Box::new(detail)) };
        root.serve_readout(
            call,
            client::Readout::Family { family: wire::FORGE, record: Some(wire::finding_answer(&answer)) },
        );
        let printed = root.answer(call).unwrap();
        let expected = if accepted {
            b"\nproved: by party 8 at 1970-01-01T00:01Z\n".as_slice()
        } else {
            b"\nasked: party 8 since 1970-01-01T00:01Z, raised to the project's owners\n".as_slice()
        };
        assert!(f::has(&printed, expected), "{}", String::from_utf8_lossy(&printed.stdout));
    }
}
