mod history;
use super::fixtures as f;
use crate::{jig, landing};
use jig_client::{self as client, contract as c};
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as w};

fn panel(phase: w::LandingPhase) -> w::LandingPanel {
    let mut gates = List::with_capacity(1);
    gates
        .push(w::GateProof {
            name: b"gate".as_slice().into(),
            blocking: true,
            key: Some([0x33; 32]),
            proof: w::Proof::Dispatched(w::Dispatched { attempt: 1, run: Some(7) }),
            faults: 0,
        })
        .unwrap();
    let mut members = List::with_capacity(1);
    members
        .push(w::Member {
            settled: None,
            head: None,
            left: None,
            judgement: None,
            change: 51,
            forge: 1,
            owner: b"work".as_slice().into(),
            name: b"hello".as_slice().into(),
            branch: b"temper/51".as_slice().into(),
            landing: b"main".as_slice().into(),
            pull: Some(w::Pull { number: 3, address: b"http://127.0.0.1:3000/work/hello/pulls/3".as_slice().into() }),
            base: Some([0x22; 32]),
            candidate: Some([0x11; 32]),
            landed: if phase == w::LandingPhase::Landed { Some([0x11; 32]) } else { None },
            gates,
        })
        .unwrap();
    let hold = if phase == w::LandingPhase::Held {
        Some(w::LandingHold::Faults(w::HeldFaults { member: 0, gate: 0 }))
    } else {
        None
    };
    w::LandingPanel {
        waits: if phase == w::LandingPhase::Landed || phase == w::LandingPhase::Cancelled {
            None
        } else {
            Some(wait(if phase == w::LandingPhase::Held {
                w::LandingWaitFor::Release
            } else {
                w::LandingWaitFor::Close
            }))
        },
        train: None,
        round: None,
        task: 61,
        project: 1,
        phase,
        hold,
        members,
        preparation: 1,
        stale_proofs: 0,
        turn: None,
    }
}
fn deliver(root: &mut f::Harness, subject: client::Watchable, bytes: Box<[u8]>) {
    let token = root.watch_token(&subject);
    root.client(client::Event::Up {
        up: client::Up::FamilyDelivered {
            watch: token,
            record: client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            digest: [0; 32],
        },
    });
}
fn read_panel(panel: &w::LandingPanel, json: bool) -> jig::Printed {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(if json {
        &["landing", "show", "61", "--project", "1", "--json"]
    } else {
        &["landing", "show", "61", "--project", "1"]
    });
    let subject = landing::subject(Some(61), 1, false, &root.limits);
    deliver(&mut root, subject, wire::landing_panel(panel));
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 0);
    assert_eq!(root.watches.len(), 0, "no application watch remains");
    answer
}
#[test]
fn a_landing_prints_its_members_gates_and_turn() {
    f::check_golden("landing_proving", &read_panel(&panel(w::LandingPhase::Proving), false).stdout);
}
#[test]
fn a_landed_landing_prints_main_at_its_candidate() {
    f::check_golden("landing_landed", &read_panel(&panel(w::LandingPhase::Landed), false).stdout);
}
#[test]
fn a_held_landing_names_its_gate() {
    f::check_golden("landing_held", &read_panel(&panel(w::LandingPhase::Held), false).stdout);
}
#[test]
fn a_read_hold_names_the_fact_in_text_and_json() {
    let mut value = panel(w::LandingPhase::Held);
    value.hold = Some(w::LandingHold::Read(w::HeldRead {
        reason: b"read: branch temper/51, for change 51: no answer".as_slice().into(),
    }));
    let text = read_panel(&value, false);
    assert!(
        skein_lib::bytes::find(&text.stdout, b"held: read: branch temper/51, for change 51: no answer\n").is_some()
    );
    let json = read_panel(&value, true);
    assert!(
        skein_lib::bytes::find(&json.stdout, br#""hold":{"read":"read: branch temper/51, for change 51: no answer"}"#)
            .is_some()
    );
}

fn with_gate(proof: w::Proof, key: Option<[u8; 32]>, blocking: bool, faults: u32) -> w::LandingPanel {
    let mut parts = panel(w::LandingPhase::Proving);
    let mut member = parts.members.get(0).unwrap().clone();
    let mut gate = member.gates.get(0).unwrap().clone();
    gate.proof = proof;
    gate.key = key;
    gate.blocking = blocking;
    gate.faults = faults;
    member.gates = List::with_capacity(1);
    member.gates.push(gate).unwrap();
    parts.members = List::with_capacity(1);
    parts.members.push(member).unwrap();
    parts
}
fn receipt() -> w::Receipted {
    w::Receipted { run: 7, number: 3, address: b"http://127.0.0.1:3000/work/hello/pulls/3".as_slice().into() }
}
#[test]
fn a_gate_passed_by_receipt_prints_its_run_and_address() {
    let panel = with_gate(w::Proof::Passed(receipt()), Some([0x33; 32]), true, 0);
    let answer = read_panel(&panel, false);
    assert!(contains(
        &answer.stdout,
        "  gate gate, blocking: key 3333333333333333, passed by run 7 · http://127.0.0.1:3000/work/hello/pulls/3\n"
    ));
    let json = read_panel(&panel, true);
    assert!(contains(
        &json.stdout,
        "\"proof\":{\"passed\":{\"run\":7,\"number\":3,\"address\":\"http://127.0.0.1:3000/work/hello/pulls/3\"}}"
    ));
}
#[test]
fn every_gate_proof_prints_its_state_and_runner_faults() {
    for (proof, key, expected) in [
        (w::Proof::Unkeyed, None, "no key yet"),
        (w::Proof::Keyed, Some([0x33; 32]), "key 3333333333333333, keyed"),
        (w::Proof::Waiting, Some([0x33; 32]), "key 3333333333333333, waiting on another landing's run"),
        (
            w::Proof::Dispatched(w::Dispatched { attempt: 1, run: None }),
            Some([0x33; 32]),
            "key 3333333333333333, dispatched (try 1)",
        ),
        (
            w::Proof::Failed(receipt()),
            Some([0x33; 32]),
            "key 3333333333333333, failed by run 7 · http://127.0.0.1:3000/work/hello/pulls/3",
        ),
    ] {
        let answer = read_panel(&with_gate(proof, key, false, 2), false);
        assert!(contains(&answer.stdout, "  gate gate, advisory: "));
        assert!(contains(&answer.stdout, ", 2 runner faults\n"));
        assert!(contains(&answer.stdout, expected));
    }
}
#[test]
fn a_landing_the_engine_does_not_know_fails_with_exit_2() {
    for end in [c::WatchEnd::Unknown, c::WatchEnd::SubjectEnded] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["landing", "show", "61", "--project", "1"]);
        root.end(call, &landing::subject(Some(61), 1, false, &root.limits), end);
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 2);
        assert_eq!(answer.stderr.as_ref(), b"no landing for task 61\n");
        assert_eq!(root.watches.len(), 0);
    }
}
#[test]
fn a_landed_queue_change_has_no_landing_in_text_or_json() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        root.pending_reads.push(1);
        let call = root.submit_prepared(f::call(&["landing", "show", "3"]), json, None);
        root.serve(call, f::task_result(f::goal(3, c::WaitsOn::Nothing)));
        let step = w::Step::Landed(w::Landed { merge: [34; 32] });
        let mut parts = super::change::panel(step);
        parts.task = 3;
        let subject = landing::subject(Some(3), 1, false, &root.limits);
        deliver(&mut root, subject, wire::change_panel(&parts));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 2, "json={json}");
        assert!(answer.stdout.is_empty());
        assert_eq!(
            answer.stderr.as_ref(),
            if json { b"{\"error\":\"no landing for task 3\"}".as_slice() } else { b"no landing for task 3\n" }
        );
        assert_eq!(root.watches.len(), 0, "no application watch remains");
    }
}
fn list(turn: Option<u64>, tasks: &[u64]) -> w::LandingsPanel {
    let mut landings = List::with_capacity(u32::try_from(tasks.len()).unwrap());
    for task in tasks {
        let mut changes = List::with_capacity(1);
        changes.push(task.checked_sub(10).unwrap()).unwrap();
        let mut repositories = List::with_capacity(1);
        repositories.push(b"work/hello".as_slice().into()).unwrap();
        let mut landed = List::with_capacity(1);
        if *task != 61 {
            landed.push([0x11; 32]).unwrap();
        }
        landings
            .push(w::LandingLine {
                waits: None,
                step: if *task == 61 { Some(w::LandingStep::Turn) } else { None },
                last_event: if *task == 61 { Some(1_000_000_000) } else { None },
                train: Some(w::Train {
                    forge: 1,
                    repository: 9,
                    owner: b"work".as_slice().into(),
                    name: b"hello".as_slice().into(),
                    branch: b"release".as_slice().into(),
                }),
                task: *task,
                phase: if *task == 61 { w::LandingPhase::Turn } else { w::LandingPhase::Landed },
                changes,
                repositories,
                landed,
            })
            .unwrap();
    }
    w::LandingsPanel {
        now: if turn.is_some() { 16_261_000_000_000 } else { 0 },
        turn_since: if turn.is_some() { Some(1_000_000_000) } else { None },
        project: 1,
        turn,
        landings,
        refused: List::with_capacity(0),
        refused_more: 0,
    }
}
fn read_list(panel: &w::LandingsPanel, json: bool) -> jig::Printed {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(if json {
        &["landing", "list", "--project", "1", "--ended", "--json"]
    } else {
        &["landing", "list", "--project", "1", "--ended"]
    });
    let subject = landing::subject(None, 1, true, &root.limits);
    deliver(&mut root, subject, wire::landings_panel(panel));
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 0);
    assert_eq!(root.watches.len(), 0);
    answer
}
#[test]
fn landings_print_live_first_then_newest() {
    let mut parts = list(Some(61), &[62, 60, 61, 63]);
    let mut newest = parts.landings.get(3).unwrap().clone();
    newest.phase = w::LandingPhase::Waiting;
    *parts.landings.get_mut(3).unwrap() = newest;
    let answer = read_list(&parts, false);
    assert!(contains(&answer.stdout, "train: work/hello on forge 1 into release"));
    let mut previous = 0;
    for prefix in ["\nlanding 63 ·", "\nlanding 61 ·", "\nlanding 62 ·", "\nlanding 60 ·"] {
        let at = skein_lib::bytes::find(&answer.stdout, prefix.as_bytes()).unwrap();
        assert!(at > previous);
        previous = at;
    }
}
#[test]
fn landings_with_none_print_no_landings() {
    assert_eq!(
        read_list(&list(None, &[]), false).stdout.as_ref(),
        "landings of project 1 · turn: free\nno landings\n".as_bytes()
    );
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(if json {
            &["landing", "list", "--project", "1", "--json"]
        } else {
            &["landing", "list", "--project", "1"]
        });
        root.end(call, &landing::subject(None, 1, false, &root.limits), c::WatchEnd::Unknown);
        assert_eq!(root.answer(call).unwrap().stdout, read_list(&list(None, &[]), json).stdout);
    }
}
#[test]
fn landing_json_prints_the_panel_record() {
    f::check_golden("landings_live", &read_list(&list(Some(61), &[60, 61]), false).stdout);
    f::check_golden("landing_json", &read_panel(&panel(w::LandingPhase::Proving), true).stdout);
    f::check_golden("landings_json", &read_list(&list(Some(61), &[60, 61]), true).stdout);
}
#[test]
fn landing_list_shows_refused_trains_even_without_landings() {
    const SINCE: u64 = 60_000_000_000;
    const RETRY: u64 = 120_000_000_000;
    let mut panel = list(None, &[]);
    let train = w::Train {
        forge: 1,
        repository: 9,
        owner: Box::from(b"work".as_slice()),
        name: Box::from(b"hello".as_slice()),
        branch: Box::from(b"release".as_slice()),
    };
    panel.refused = List::from_boxed(Box::new([
        w::RefusedTrain {
            train: train.clone(),
            since: SINCE,
            cause: w::RefusedTrainCause::Jig(w::RefusedTrainJig {
                make: 40,
                why: Box::from(b"Live".as_slice()),
                retry: RETRY,
            }),
            changes: List::from_boxed(Box::new([51, 52])),
        },
        w::RefusedTrain {
            train: w::Train { branch: Box::from(b"main".as_slice()), ..train },
            since: RETRY,
            cause: w::RefusedTrainCause::Landings(w::RefusedTrainLandings {
                landings: 2,
                holders: List::from_boxed(Box::new([40, 41])),
            }),
            changes: List::from_boxed(Box::new([53])),
        },
    ]));
    panel.refused_more = 3;
    assert_eq!(read_list(&panel, false).stdout.as_ref(), concat!(
        "landings of project 1 · turn: free\nno landings\n",
        "refused: train work/hello on forge 1 into release · jig refused landing 40's make: Live · since 1970-01-01 00:01 UTC · next try at 1970-01-01 00:02 UTC · its changes 51, 52 wait\n",
        "refused: train work/hello on forge 1 into main · the forge's landings are full, 2 of 2, held by landings 40, 41 · since 1970-01-01 00:02 UTC · its changes 53 wait\n",
        "… 3 more refused\n",
    ).as_bytes());
    let json = read_list(&panel, true);
    f::unique_keys(&json.stdout).expect("valid landings JSON");
    assert!(
        contains(
            &json.stdout,
            concat!(
                r#""landings":[],"refused":[{"train":{"forge":1,"repository":9,"owner":"work","name":"hello","branch":"release"},"since":60000000000,"cause":"jig","make":40,"why":"Live","retry":120000000000,"landings":null,"holders":[],"changes":[51,52]},"#,
                r#"{"train":{"forge":1,"repository":9,"owner":"work","name":"hello","branch":"main"},"since":120000000000,"cause":"landings","make":null,"why":null,"retry":null,"landings":2,"holders":[40,41],"changes":[53]}],"refused_more":3"#,
            )
        ),
        "{json:?}"
    );
}

#[test]
fn an_absent_project_reads_the_task_and_a_project_name_resolves_through_me() {
    let mut root = f::signed_in(f::PARTY);
    root.pending_reads.push(1);
    let call = root.submit(&["landing", "show", "61"]);
    assert_eq!(root.reads[&call].1, c::Read::Task { task: 61 });
    let task = f::goal(61, c::WaitsOn::Nothing);
    root.serve(call, c::ReadResult::Value(c::ReadValue::Task(Box::new(task))));
    let subject = landing::subject(Some(61), 1, false, &root.limits);
    deliver(&mut root, subject, wire::landing_panel(&panel(w::LandingPhase::Proving)));
    assert_eq!(root.answer(call).unwrap().status, 0);
    let mut me = f::me(f::PARTY);
    me.projects.get_mut(0).unwrap().name = f::document_text(b"work");
    root.deliver(c::Delivery::Me(Box::new(me)));
    let call = root.submit(&["landing", "show", "61", "--project", "work"]);
    let subject = landing::subject(Some(61), 1, false, &root.limits);
    deliver(&mut root, subject, wire::landing_panel(&panel(w::LandingPhase::Proving)));
    assert_eq!(root.answer(call).unwrap().status, 0);
}
#[test]
fn landing_calls_round_trip_and_reject_waits_and_zero_tasks() {
    for argv in [
        &["landing", "show", "61"][..],
        &["landing", "show", "61", "--project", "work"],
        &["landing", "list", "--project", "1", "--ended"],
    ] {
        let call = f::call(argv);
        assert_eq!(f::printed(&call), jig::call::Parsed::Call { call: call.clone(), json: false });
        assert_eq!(f::from_json(&jig::json::write_call(crate::table::TOOLS, &call).unwrap()), call);
    }
    for argv in [
        &["landing", "show", "0"][..],
        &["wait", "landing", "61"],
        &["landings"],
        &["landing", "show", "61", "--key", ""],
    ] {
        f::parse(argv).unwrap_err();
    }
}
#[test]
fn help_landing() {
    f::check_golden("help_landing_show", &f::help(Some(57)));
}
#[test]
fn help_landings() {
    f::check_golden("help_landing_list", &f::help(Some(58)));
}

#[test]
fn phases_preparation_and_each_turn_holder_print_in_the_owners_words() {
    for (phase, word) in [
        (w::LandingPhase::Waiting, "waiting"),
        (w::LandingPhase::Preparing, "preparing"),
        (w::LandingPhase::Proving, "proving"),
        (w::LandingPhase::Proved, "proved"),
        (w::LandingPhase::Turn, "in its turn"),
        (w::LandingPhase::Landed, "landed"),
        (w::LandingPhase::Held, "held"),
        (w::LandingPhase::Cancelled, "cancelled"),
    ] {
        let answer = read_panel(&panel(phase), false);
        assert!(
            answer
                .stdout
                .strip_prefix("landing 61 · project 1 · ".as_bytes())
                .unwrap()
                .strip_prefix(word.as_bytes())
                .unwrap()
                .starts_with(b"\n")
        );
    }
    for (turn, words) in
        [(None, "turn: free\n"), (Some(61), "turn: this landing's\n"), (Some(60), "turn: landing 60's\n")]
    {
        let mut parts = panel(w::LandingPhase::Waiting);
        parts.turn = turn;
        let mut member = parts.members.get(0).unwrap().clone();
        member.candidate = None;
        member.base = None;
        member.pull = None;
        parts.members = List::with_capacity(1);
        parts.members.push(member).unwrap();
        let answer = read_panel(&parts, false);
        assert!(contains(&answer.stdout, "  candidate: not prepared\n"));
        assert!(contains(&answer.stdout, words));
        assert!(!contains(&answer.stdout, "\n  pull request #"));
    }
}
#[test]
fn a_line_can_name_several_changes_repositories_and_landed_commits() {
    let mut parts = list(None, &[61]);
    let mut line = parts.landings.get(0).unwrap().clone();
    line.changes = List::with_capacity(2);
    line.changes.push(51).unwrap();
    line.changes.push(52).unwrap();
    line.repositories = List::with_capacity(2);
    line.repositories.push(b"work/hello".as_slice().into()).unwrap();
    line.repositories.push(b"work/lib".as_slice().into()).unwrap();
    line.landed = List::with_capacity(2);
    line.landed.push([0x11; 32]).unwrap();
    line.landed.push([0x22; 32]).unwrap();
    parts.landings = List::with_capacity(1);
    parts.landings.push(line).unwrap();
    let answer = read_list(&parts, false);
    assert_eq!(answer.stdout.as_ref(), "landings of project 1 · turn: free\nlanding 61 · in its turn · turn · last event 0s ago · change 51, 52 · work/hello, work/lib · train: work/hello on forge 1 into release · landed at 111111111111 · landed at 222222222222\n".as_bytes());
}

#[test]
fn unknown_task_and_malformed_panels_finish_the_read_and_close_the_watch() {
    for why in [c::ReadNone::Unknown, c::ReadNone::Gone] {
        let mut root = f::signed_in(f::PARTY);
        root.pending_reads.push(1);
        let call = root.submit(&["landing", "show", "61"]);
        root.serve(call, c::ReadResult::None(why));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 2);
        assert_eq!(answer.stderr.as_ref(), b"no landing for task 61\n");
    }
    let mut root = f::signed_in(f::PARTY);
    root.pending_reads.push(1);
    let call = root.submit(&["landing", "show", "61"]);
    root.serve(call, c::ReadResult::Value(c::ReadValue::Task(Box::new(f::goal(60, c::WaitsOn::Nothing)))));
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 1);
    assert_eq!(answer.stderr.as_ref(), b"unexpected task document\n");
    for wrong_task in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(&["landing", "show", "61", "--project", "1"]);
        let mut parts = panel(w::LandingPhase::Proving);
        if wrong_task {
            parts.task = 60;
        }
        let bytes = if wrong_task { wire::landing_panel(&parts) } else { Box::default() };
        let subject = landing::subject(Some(61), 1, false, &root.limits);
        deliver(&mut root, subject, bytes);
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, 1);
        assert_eq!(answer.stderr.as_ref(), b"unexpected landing document\n");
        assert_eq!(root.watches.len(), 0);
    }
}
#[test]
fn panel_printing_refuses_one_byte_past_the_text_window() {
    let panel = panel(w::LandingPhase::Proving);
    for json in [false, true] {
        let mut limits = f::limits_root();
        let answer = landing::print(&panel, json, &limits);
        limits.tools.text = u32::try_from(answer.stdout.len()).unwrap();
        assert_eq!(landing::print(&panel, json, &limits).status, 0);
        limits.tools.text = limits.tools.text.checked_sub(1).unwrap();
        let answer = landing::print(&panel, json, &limits);
        assert_eq!(answer.status, 1);
        assert!(contains(&answer.stderr, "result limit"));
    }
}

fn contains(bytes: &[u8], part: &str) -> bool {
    skein_lib::bytes::find(bytes, part.as_bytes()).is_some()
}

#[test]
fn an_invalid_direct_call_prints_invalid_landing_call() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let mut call = f::call(&["landing", "show", "61"]);
        *call.values.get_mut(0).unwrap() = Some(jig::call::Values::One(jig::call::Value::Number(0)));
        let number = root.submit_prepared(call, json, None);
        let answer = root.answer(number).unwrap();
        assert_eq!(answer.status, 1);
        assert!(answer.stdout.is_empty());
        assert_eq!(
            answer.stderr.as_ref(),
            if json { b"{\"error\":\"invalid landing call\"}".as_slice() } else { b"invalid landing call\n" }
        );
        assert_eq!(root.watches.len(), 0, "no application watch remains");
    }
}

#[test]
fn a_refused_landing_or_landings_watch_prints_not_allowed() {
    for (argv, task) in [
        (&["landing", "show", "61", "--project", "1"][..], Some(61)),
        (&["landing", "list", "--project", "1"][..], None),
    ] {
        for json in [false, true] {
            let mut root = f::signed_in(f::PARTY);
            let call = root.submit_prepared(f::call(argv), json, None);
            let subject = landing::subject(task, 1, false, &root.limits);
            root.end(call, &subject, c::WatchEnd::NotAllowed);
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 2);
            assert!(answer.stdout.is_empty());
            assert_eq!(
                answer.stderr.as_ref(),
                if json { b"{\"error\":\"not_allowed\"}".as_slice() } else { b"not_allowed\n" }
            );
            assert_eq!(root.watches.len(), 0, "no application watch remains");
        }
    }
}

#[test]
fn wrong_change_tasks_and_wrong_landing_projects_remain_document_errors() {
    let change = wire::change_panel(&super::change::panel(w::Step::Checking));
    let mut parts = panel(w::LandingPhase::Landed);
    parts.project = 2;
    let wrong_project = wire::landing_panel(&parts);
    for json in [false, true] {
        for bytes in [change.clone(), wrong_project.clone(), Box::default()] {
            let mut root = f::signed_in(f::PARTY);
            let call = root.submit_prepared(f::call(&["landing", "show", "61", "--project", "1"]), json, None);
            let subject = landing::subject(Some(61), 1, false, &root.limits);
            deliver(&mut root, subject, bytes);
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 1);
            assert!(answer.stdout.is_empty());
            assert_eq!(
                answer.stderr.as_ref(),
                if json {
                    b"{\"error\":\"unexpected landing document\"}".as_slice()
                } else {
                    b"unexpected landing document\n"
                }
            );
            assert_eq!(root.watches.len(), 0);
        }
    }
}

fn probing_panel(tests: w::SearchTests) -> w::LandingPanel {
    let mut parts = panel(w::LandingPhase::Proving);
    parts.round = Some(w::LandingRound {
        number: 1,
        branch: b"temper/61/1".as_slice().into(),
        pull: None,
        combined: None,
        step: w::LandingStep::Probing,
        upstream: Some([0x22; 32]),
        failure: Box::default(),
        search: Some(w::LandingSearch {
            tests,
            green: w::SearchBound { member: 0, prefix: [0x22; 32] },
            red: w::SearchBound { member: 3, prefix: [0x33; 32] },
            probe: Some([0x11; 32]),
        }),
    });
    parts
}

#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary test assembles expected round and wait lines")]
fn a_probing_landing_shows_its_prefix_and_numbered_search_bounds_in_text_and_json() {
    let panel = probing_panel(w::SearchTests::Whole);
    let text = read_panel(&panel, false);
    assert_eq!(text.status, 0);
    for words in ["step: probing at 11111111", "search: green member 0 at 22222222", "red member 3 at 33333333"] {
        assert!(contains(&text.stdout, words), "{words}");
    }
    assert!(contains(
        &text.stdout,
        &format!("upstream: {}\nwaits for: the round's pull request to close\nmember:", "22".repeat(32))
    ));
    let json = read_panel(&panel, true);
    assert_eq!(json.status, 0);
    for words in [
        "\"step\":\"probing\"",
        "\"search\":{\"green\":{\"member\":0,\"prefix\":\"22222222",
        "\"red\":{\"member\":3,\"prefix\":\"33333333",
        "\"probe\":\"11111111",
    ] {
        assert!(contains(&json.stdout, words), "{words}");
    }
}

#[test]
fn a_search_by_test_shows_its_selections_and_passes_in_text_and_json() {
    let gates = List::from_boxed(Box::new([
        w::SearchSelection {
            gate: 0,
            name: b"unit".as_slice().into(),
            count: 2,
            ids: List::from_boxed(Box::new([b"crate.a".as_slice().into(), b"crate.b".as_slice().into()])),
        },
        w::SearchSelection {
            gate: 1,
            name: b"lint".as_slice().into(),
            count: 4,
            ids: List::from_boxed(Box::new([
                b"crate.a".as_slice().into(),
                b"crate.b".as_slice().into(),
                b"crate.c".as_slice().into(),
            ])),
        },
    ]));
    let passes = List::from_boxed(Box::new([
        w::SearchPass { member: 1, prefix: [0x11; 32], gate: 0, name: b"unit".as_slice().into(), run: 7 },
        w::SearchPass { member: 1, prefix: [0x11; 32], gate: 1, name: b"lint".as_slice().into(), run: 8 },
    ]));
    let mut parts = probing_panel(w::SearchTests::ByTest(w::SearchByTest { gates, passes }));
    let mut round = parts.round.take().unwrap();
    round.step = w::LandingStep::ProbingByTest;
    parts.round = Some(round);
    let panel = parts;
    let text = read_panel(&panel, false);
    for words in [
        "step: probing by test at 11111111",
        "search by test: gate unit, 2 tests: crate.a, crate.b\n",
        "search by test: gate lint, 4 tests: crate.a, crate.b, crate.c, …\n",
        "gate unit green by test in run 7",
        "gate lint green by test in run 8",
    ] {
        assert!(contains(&text.stdout, words), "{words}");
    }
    let json = read_panel(&panel, true);
    for words in [
        "\"mode\":\"by_test\"",
        "\"gates\":[{\"gate\":0,\"name\":\"unit\",\"count\":2,\"ids\":[\"crate.a\",\"crate.b\"]},{\"gate\":1,\"name\":\"lint\",\"count\":4,\"ids\":[\"crate.a\",\"crate.b\",\"crate.c\"]}]",
        "\"passes\":[{\"member\":1,\"prefix\":\"11111111",
        "\"gate\":0,\"name\":\"unit\",\"run\":7}",
        "\"gate\":1,\"name\":\"lint\",\"run\":8}",
    ] {
        assert!(contains(&json.stdout, words), "{words}");
    }
    let again = probing_panel(w::SearchTests::WholeAgain);
    assert!(contains(&read_panel(&again, false).stdout, "search: whole again\n"));
    assert!(contains(&read_panel(&again, true).stdout, "\"tests\":{\"mode\":\"whole_again\"}"));
    let whole = probing_panel(w::SearchTests::Whole);
    let text = read_panel(&whole, false);
    assert!(!contains(&text.stdout, "by test"));
    assert!(!contains(&text.stdout, "whole again"));
    assert!(contains(&read_panel(&whole, true).stdout, "\"tests\":{\"mode\":\"whole\"}"));
}

#[test]
fn an_ended_landing_shows_blame_with_both_prefixes_in_text_and_json() {
    let mut parts = panel(w::LandingPhase::Landed);
    let mut member = parts.members.get(0).unwrap().clone();
    member.landed = None;
    member.left = Some(w::LandingLeave::Blamed(w::BlamedGate { gate: 2, run: 7, red: [0x33; 32], green: [0x22; 32] }));
    parts.members = List::from_boxed(Box::new([member]));
    let panel = parts;
    let text = read_panel(&panel, false);
    assert_eq!(text.status, 0);
    for words in ["left: blamed by gate 2 in run 7", "red at 33333333", "green at 22222222"] {
        assert!(contains(&text.stdout, words), "{words}");
    }
    let json = read_panel(&panel, true);
    assert_eq!(json.status, 0);
    for words in ["\"left\":{\"blamed\":{\"gate\":2,\"run\":7,\"red\":\"33333333", "\"green\":\"22222222"] {
        assert!(contains(&json.stdout, words), "{words}");
    }
    assert!(!contains(&json.stdout, "\"failed\""));
}

#[test]
fn ended_landings_show_round_evidence_and_outcomes_in_text_and_json() {
    let mut parts = panel(w::LandingPhase::Landed);
    parts.train = Some(w::Train {
        forge: 1,
        repository: 9,
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        branch: b"release".as_slice().into(),
    });
    parts.round = Some(w::LandingRound {
        search: None,
        number: 2,
        branch: b"temper/61/2".as_slice().into(),
        pull: Some(w::Pull { number: 8, address: b"https://forge.example/work/hello/pulls/8".as_slice().into() }),
        combined: Some(w::Combined::Squash),
        step: w::LandingStep::Landed,
        upstream: Some([0x44; 32]),
        failure: Box::default(),
    });
    let mut member = parts.members.get(0).unwrap().clone();
    member.head = Some([0x55; 32]);
    member.landing = b"release".as_slice().into();
    member.judgement = Some(w::PrefixJudgement {
        prefix: [0x11; 32],
        verdict: w::Ci::Passed,
        gates: List::from_boxed(Box::new([w::PrefixGate { number: 3, blocking: true, verdict: w::Ci::Passed }])),
    });
    parts.members = List::from_boxed(Box::new([member.clone()]));
    let landed = parts.clone();
    let text = read_panel(&landed, false);
    for words in [
        "train: work/hello on forge 1 into release",
        "round 2: temper/61/2 · pull request #8",
        " · squash · step: landed",
        "  round head: 55555555",
        "  landed: release at 11111111",
        "  candidate 11111111",
        " on release 22222222",
        "  judgement at 11111111",
        "    gate 3, blocking: passed",
    ] {
        assert!(contains(&text.stdout, words), "{words}");
    }
    let json = read_panel(&landed, true);
    for words in [
        "\"combined\":\"squash\"",
        "\"step\":\"landed\"",
        "\"landed\":\"1111111111111111111111111111111111111111111111111111111111111111\"",
        "\"number\":8",
        "\"prefix\":\"11111111",
        "\"head\":\"55555555",
        "\"branch\":\"release\"",
    ] {
        assert!(contains(&json.stdout, words), "{words}");
    }
    parts.phase = w::LandingPhase::Cancelled;
    member.landed = None;
    member.left = Some(w::LandingLeave::Failed(w::FailedGate { gate: 0, run: 7 }));
    parts.members = List::from_boxed(Box::new([member]));
    let left = parts;
    assert!(contains(&read_panel(&left, false).stdout, "left: gate 0 failed in run 7"));
    assert!(contains(&read_panel(&left, true).stdout, "\"left\":{\"failed\":{\"gate\":0,\"run\":7}}"));
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "the test formats text and JSON expectations for each batch member"
)]
fn a_stack_shows_each_head_prefix_and_outcome_in_order_in_text_and_json() {
    let mut parts = panel(w::LandingPhase::Proving);
    let template = parts.members.get(0).unwrap().clone();
    parts.members = List::with_capacity(3);
    for offset in 0_u8..3 {
        let mut member = template.clone();
        member.change = 51 + u64::from(offset);
        member.branch = format!("temper/{}", member.change).into_bytes().into();
        member.head = Some([0x30 + offset; 32]);
        member.candidate = Some([0x40 + offset; 32]);
        member.landed = if offset == 0 { member.candidate } else { None };
        member.left =
            if offset == 2 { Some(w::LandingLeave::HeadMoved(w::MovedHead { head: [0x99; 32] })) } else { None };
        member.gates = List::with_capacity(0);
        parts.members.push(member).unwrap();
    }
    let panel = parts;
    let text = read_panel(&panel, false);
    let text = core::str::from_utf8(&text.stdout).unwrap();
    let json = read_panel(&panel, true);
    let json = core::str::from_utf8(&json.stdout).unwrap();
    let mut text_position = 0;
    let mut json_position = 0;
    for offset in 0_u8..3 {
        let change = 51 + u64::from(offset);
        let at = text.find(&format!("member: change {change}")).expect("member text");
        assert!(at >= text_position);
        text_position = at;
        let at = json.find(&format!("\"change\":{change}")).expect("member JSON");
        assert!(at >= json_position);
        json_position = at;
        let head = format!("{:02x}", 0x30 + offset).repeat(32);
        let prefix = format!("{:02x}", 0x40 + offset).repeat(32);
        assert!(text.contains(&format!("round head: {head}")));
        assert!(text.contains(&format!("candidate {prefix}")));
        assert!(json.contains(&format!("\"head\":\"{head}\"")));
        assert!(json.contains(&format!("\"candidate\":\"{prefix}\"")));
    }
    assert!(text.contains("landed: main at 40404040"));
    assert!(text.contains("left: head moved to 99999999"));
    assert!(json.contains("\"landed\":\"40404040"));
    assert!(json.contains("\"head_moved\":\"99999999"));
}

#[test]
fn a_members_settlement_shows_the_file_sample_cut_or_unknown_in_text_and_json() {
    for (count, cut, words, expected) in [
        (None, false, None, None),
        (
            Some(3),
            false,
            Some("  settled in the stack: 3 files: a, b, c\n"),
            Some(br#"{"count":3,"files":["a","b","c"],"cut":false}"#.as_slice()),
        ),
        (
            Some(5),
            true,
            Some("  settled in the stack: 5 files: a, b, c, …\n"),
            Some(br#"{"count":5,"files":["a","b","c"],"cut":true}"#.as_slice()),
        ),
        (
            Some(0),
            false,
            Some("  settled in the stack: files unknown\n"),
            Some(br#"{"count":0,"files":[],"cut":false}"#.as_slice()),
        ),
    ] {
        let mut panel = panel(w::LandingPhase::Proving);
        if let Some(count) = count {
            let files = if count == 0 {
                List::with_capacity(0)
            } else {
                List::from_boxed(Box::new([
                    Box::from(b"a".as_slice()),
                    Box::from(b"b".as_slice()),
                    Box::from(b"c".as_slice()),
                ]))
            };
            panel.members.get_mut(0).unwrap().settled = Some(w::LandingSettlement { count, files, cut });
        }
        let text = read_panel(&panel, false);
        match words {
            Some(words) => assert!(f::has(&text, words.as_bytes())),
            None => assert!(!f::has(&text, b"  settled in the stack:")),
        }
        let json: serde_json::Value = serde_json::from_slice(&read_panel(&panel, true).stdout).unwrap();
        let expected = match expected {
            Some(bytes) => Some(serde_json::from_slice(bytes).unwrap()),
            None => None,
        };
        assert_eq!(json["members"][0].get("settled"), expected.as_ref());
    }
}

fn wait(on: w::LandingWaitFor) -> w::LandingWait {
    w::LandingWait { on, change: None, gate: None, run: None, landing: None, since: None, bound: None }
}

#[test]
fn landing_ages_use_engine_time_and_two_units() {
    use crate::jig::render::Text;
    for (seconds, expected) in [
        (183_600, "2d 3h"),
        (86_400, "1d 0h"),
        (16_260, "4h 31m"),
        (3_600, "1h 0m"),
        (3_599, "59m 59s"),
        (2_232, "37m 12s"),
        (60, "1m 0s"),
        (59, "59s"),
        (12, "12s"),
        (0, "0s"),
    ] {
        let mut out = Text::measure();
        landing::waits::age(seconds * 1_000_000_000, 0, &mut out);
        let mut out = Text::writing_exact(out);
        landing::waits::age(seconds * 1_000_000_000, 0, &mut out);
        assert_eq!(out.finish().as_ref(), expected.as_bytes());
    }
    let mut out = Text::measure();
    landing::waits::age(0, 1_000_000_000, &mut out);
    let mut out = Text::writing_exact(out);
    landing::waits::age(0, 1_000_000_000, &mut out);
    assert_eq!(out.finish().as_ref(), b"0s");
}
#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary test assembles expected wait words and JSON")]
fn landing_waits_name_the_needed_fact_or_the_next_step() {
    for (on, words, key) in [
        (w::LandingWaitFor::Release, "its release", "release"),
        (w::LandingWaitFor::Prepare, "the round's prepare job", "prepare"),
        (w::LandingWaitFor::Prefixes, "the prepared prefixes on the members' branches", "prefixes"),
        (w::LandingWaitFor::Open, "the round's pull request to open", "open"),
        (w::LandingWaitFor::Close, "the round's pull request to close", "close"),
        (w::LandingWaitFor::Merge, "the turn's merge", "merge"),
        (w::LandingWaitFor::Room, "room in the forge's outbox", "room"),
        (w::LandingWaitFor::Read, "a fresh read of its facts from the forge", "read"),
        (w::LandingWaitFor::Nothing, "nothing; it steps next", "nothing"),
    ] {
        let mut parts = panel(w::LandingPhase::Proving);
        parts.waits = Some(wait(on));
        let panel = parts;
        assert!(contains(&read_panel(&panel, false).stdout, &format!("\nwaits for: {words}\n")));
        assert!(contains(
            &read_panel(&panel, true).stdout,
            &format!(
                "\"waits\":{{\"for\":\"{key}\",\"change\":null,\"gate\":null,\"run\":null,\"landing\":null,\"since\":null,\"bound\":null}}"
            )
        ));
    }
    let mut parts = panel(w::LandingPhase::Proving);
    parts.waits = Some(w::LandingWait {
        on: w::LandingWaitFor::Run,
        since: None,
        bound: None,
        change: Some(8414),
        gate: Some(b"tests".as_slice().into()),
        run: Some(412),
        landing: None,
    });
    let running = parts.clone();
    assert!(contains(&read_panel(&running, false).stdout, "waits for: gate tests's run 412 at change 8414's prefix"));
    assert!(contains(
        &read_panel(&running, true).stdout,
        "\"waits\":{\"for\":\"run\",\"change\":8414,\"gate\":\"tests\",\"run\":412,\"landing\":null,\"since\":null,\"bound\":null}"
    ));
    let mut waiting = parts.waits.take().unwrap();
    waiting.run = None;
    parts.waits = Some(waiting);
    let unknown = parts.clone();
    assert!(contains(&read_panel(&unknown, false).stdout, "waits for: gate tests's run at change 8414's prefix"));
    parts.waits = None;
    let next = parts.clone();
    assert!(contains(&read_panel(&next, false).stdout, "waits for: nothing; it steps next\n"));
    assert!(contains(&read_panel(&next, true).stdout, "\"waits\":{\"for\":\"nothing\""));
    parts.waits = Some(wait(w::LandingWaitFor::Close));
    parts.phase = w::LandingPhase::Landed;
    let ended = parts;
    assert!(!contains(&read_panel(&ended, false).stdout, "waits for:"));
    assert!(contains(&read_panel(&ended, true).stdout, "\"waits\":null"));
}
#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary test assembles expected wait lines")]
fn landing_waits_resolve_member_gate_and_turn_names() {
    for (on, words, gate) in [
        (w::LandingWaitFor::Ready, "change 8414 to be ready", false),
        (w::LandingWaitFor::Delete, "change 8414's branch in the landing to be deleted", false),
        (w::LandingWaitFor::Judgement, "change 8414's judgement at its prefix", false),
        (w::LandingWaitFor::Record, "the record of change 8414's pull request as merged", false),
        (w::LandingWaitFor::Ancestry, "whether the branch holds change 8414's head", false),
        (w::LandingWaitFor::Post, "gate tests's status at change 8414's prefix", true),
        (w::LandingWaitFor::Receipt, "gate tests's receipt for change 8414's prefix", true),
    ] {
        let mut parts = panel(w::LandingPhase::Proving);
        let mut waiting = wait(on);
        waiting.change = Some(8414);
        waiting.gate = if gate { Some(b"tests".as_slice().into()) } else { None };
        parts.waits = Some(waiting);
        let panel = parts;
        assert!(contains(&read_panel(&panel, false).stdout, &format!("\nwaits for: {words}\n")));
    }
    for (holder, words, json) in
        [(None, "the turn", "\"landing\":null"), (Some(8458), "the turn, held by landing 8458", "\"landing\":8458")]
    {
        let mut parts = panel(w::LandingPhase::Proving);
        let mut waiting = wait(w::LandingWaitFor::Turn);
        waiting.landing = holder;
        parts.waits = Some(waiting);
        let panel = parts;
        assert!(contains(&read_panel(&panel, false).stdout, &format!("\nwaits for: {words}\n")));
        assert!(contains(&read_panel(&panel, true).stdout, json));
    }
}
#[test]
fn landing_list_shows_unknown_last_event_and_engine_relative_ages() {
    let mut parts = list(Some(61), &[61]);
    parts.now = 16_261_000_000_000;
    parts.turn_since = Some(1_000_000_000);
    let mut row = parts.landings.get(0).unwrap().clone();
    row.step = Some(w::LandingStep::Probing);
    row.phase = w::LandingPhase::Proving;
    row.last_event = Some(parts.now - 2_232_000_000_000);
    *parts.landings.get_mut(0).unwrap() = row.clone();
    let known = parts.clone();
    let text = read_list(&known, false);
    assert!(contains(&text.stdout, "turn: landing 61 for 4h 31m"));
    assert!(contains(&text.stdout, "proving · probing · last event 37m 12s ago · change 51"));
    row.last_event = None;
    *parts.landings.get_mut(0).unwrap() = row;
    let unknown = parts;
    assert!(contains(&read_list(&unknown, false).stdout, "last event unknown"));
    assert!(contains(
        &read_list(&unknown, true).stdout,
        concat!(
            r#""step":"probing","waits":{"for":"nothing","change":null,"gate":null,"run":null,"landing":null,"#,
            r#""since":null,"bound":null},"last_event":null"#,
        )
    ));
    let mut parts = known;
    let mut row = parts.landings.get(0).unwrap().clone();
    row.phase = w::LandingPhase::Landed;
    *parts.landings.get_mut(0).unwrap() = row;
    let ended = parts;
    assert!(!contains(&read_list(&ended, false).stdout, "last event"));
    assert!(contains(&read_list(&ended, true).stdout, r#""step":null,"waits":null,"last_event":14029000000000"#));
}

#[test]
fn landing_show_prints_timing_for_its_wait() {
    const TURN_HOLDER: u64 = 8458;
    let mut parts = panel(w::LandingPhase::Proving);
    let mut waiting = wait(w::LandingWaitFor::Run);
    waiting.change = Some(8414);
    waiting.gate = Some(b"checks".as_slice().into());
    waiting.run = Some(412);
    waiting.since = Some(60_000_000_000);
    waiting.bound =
        Some(w::LandingWaitBound::At(w::LandingWaitAt { at: 120_000_000_000, then: w::LandingWaitThen::Hold }));
    parts.waits = Some(waiting);
    assert!(contains(
        &read_panel(&parts, false).stdout,
        "\nwaits for: gate checks's run 412 at change 8414's prefix · since 1970-01-01 00:01 UTC · holds at 1970-01-01 00:02 UTC\n"
    ));
    assert!(contains(
        &read_panel(&parts, true).stdout,
        r#""waits":{"for":"run","change":8414,"gate":"checks","run":412,"landing":null,"since":60000000000,"bound":{"at":120000000000,"then":"hold"}}"#
    ));

    for (kind, landing, reason, line, json) in [
        (
            w::LandingWaitFor::Turn,
            Some(TURN_HOLDER),
            w::LandingWaitUnbounded::Behind(w::LandingWaitBehind { task: TURN_HOLDER }),
            "\nwaits for: the turn, held by landing 8458 · since 1970-01-01 00:01 UTC · no bound: behind task 8458\n",
            r#""waits":{"for":"turn","change":null,"gate":null,"run":null,"landing":8458,"since":60000000000,"bound":{"none":{"behind":8458}}}"#,
        ),
        (
            w::LandingWaitFor::Merge,
            None,
            w::LandingWaitUnbounded::Outage,
            "\nwaits for: the turn's merge · since 1970-01-01 00:01 UTC · no bound: behind an outage\n",
            r#""waits":{"for":"merge","change":null,"gate":null,"run":null,"landing":null,"since":60000000000,"bound":{"none":"outage"}}"#,
        ),
    ] {
        let mut waiting = wait(kind);
        waiting.landing = landing;
        waiting.since = Some(60_000_000_000);
        waiting.bound = Some(w::LandingWaitBound::None(w::LandingWaitNone { reason }));
        parts.waits = Some(waiting);
        assert!(contains(&read_panel(&parts, false).stdout, line));
        assert!(contains(&read_panel(&parts, true).stdout, json));
    }

    parts.waits = Some(wait(w::LandingWaitFor::Prepare));
    assert!(contains(&read_panel(&parts, false).stdout, "\nwaits for: the round's prepare job\n"));
    assert!(contains(
        &read_panel(&parts, true).stdout,
        r#""waits":{"for":"prepare","change":null,"gate":null,"run":null,"landing":null,"since":null,"bound":null}"#
    ));
}

#[test]
fn landing_list_prints_wait_timing_after_the_step_only_while_live() {
    let mut parts = list(Some(61), &[61, 62]);
    let mut waiting = wait(w::LandingWaitFor::Merge);
    waiting.since = Some(60_000_000_000);
    waiting.bound =
        Some(w::LandingWaitBound::At(w::LandingWaitAt { at: 120_000_000_000, then: w::LandingWaitThen::Hold }));
    parts.landings.get_mut(0).unwrap().waits = Some(waiting.clone());
    parts.landings.get_mut(1).unwrap().waits = Some(waiting);
    let output = read_list(&parts, false);
    assert!(contains(
        &output.stdout,
        "landing 61 · in its turn · turn · since 1970-01-01 00:01 UTC · holds at 1970-01-01 00:02 UTC · last event "
    ));
    assert!(contains(&output.stdout, "landing 62 · landed · change 52"));
    let output = read_list(&parts, true);
    assert!(contains(
        &output.stdout,
        r#""task":61,"phase":"turn","step":"turn","waits":{"for":"merge","change":null,"gate":null,"run":null,"landing":null,"since":60000000000,"bound":{"at":120000000000,"then":"hold"}}"#
    ));
    assert!(contains(&output.stdout, r#""task":62,"phase":"landed","step":null,"waits":null"#));
}
