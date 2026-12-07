//! The reference case's judgements, played word for word (testing/reference-case.md).
use super::{
    A, A_REPORT, A_SPEC, Agent, DESIGN_DELEGATED, DESIGN_DOC, DESIGN_LINE, DESIGN_SPEC, DESIGN_TITLE, DESIGN_WORDS,
    DIRECTOR_REPORT, REVIEWED, SCHEDULED,
};
use serde_json::{Value, json};
use skein_fake_llm_domain::api::{Finish, Line, Rule, Script, Turn};
use std::net::SocketAddr;

/// Smith renders its opening in smith-domain-run/src/prompt.rs.
const BEGIN: &str = "Begin the work your brief describes.";
/// Smith returns crossed finish feedback in smith-domain-run/src/run.rs via prompt.rs.
const CROSSED: &str = "Finish was not accepted because messages arrived.";
/// Temper renders smith's delegation acknowledgement in temper-engine-smith/src/answers.rs.
const DELEGATED: &str = "Delegated tasks: ";
/// Smith renders labelled inbox deliveries in smith-domain-run/src/inbox.rs.
const DELIVERY: &str = ": ";

/// The turn rules for `step_4_1`'s scripts, index-parallel (skein's testing/fakes/llm.md, 2.4).
#[must_use]
pub fn step_4_1_rules() -> Box<[Box<[Rule]>]> {
    let director = [(A_REPORT, 2), (CROSSED, 2), (&format!("{DELEGATED}{A}"), 1), (DELIVERY, 1), (BEGIN, 0), ("", 1)]
        .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    let a = [
        (format!("Result from task {}:\n", super::DESIGN).as_str(), 2),
        (CROSSED, 2),
        (&format!("{DELEGATED}{}", super::DESIGN), 1),
        (DELIVERY, 1),
        (BEGIN, 0),
        ("", 1),
    ]
    .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    Box::new([Box::new(director), Box::new(a), Box::new([]), Box::new([])])
}

/// The opener and check judge fresh input, including messages beside tool results.
#[must_use]
pub fn step_4_1_4_3_rules() -> Box<[Box<[Rule]>]> {
    let mut rules = step_4_1_rules().into_vec();
    // The benchmark's message can arrive beside start's result, and B's
    // report beside cancel's result. Read them before choosing another wait.
    let check = [(super::B_REPORT, 4), (CROSSED, 4), (super::BENCHMARK_RUNNING, 2), ("Done", 3), (BEGIN, 0), ("", 1)]
        .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    let b = [(super::CHECK_REASON, 3), (CROSSED, 3), (DELEGATED, 1), (BEGIN, 0), ("", 2)]
        .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    rules.push(Box::new(check));
    rules.push(Box::new(b));
    rules.push(Box::default());
    rules.into_boxed_slice()
}

/// The chat follows fresh input across retry; A retains its counted conversation.
#[must_use]
pub fn step_4_6_rules() -> Box<[Box<[Rule]>]> {
    // The direct answer wakes A independently. Its result may already be in
    // the chat's next input, so a counted acknowledgement wait could wait
    // forever for a result it just read. Keep all turns, selecting that finish
    // from the result and the acknowledgement wait from the notice alone.
    let chat = [
        (super::PHASE_REPORT, 4),
        (CROSSED, 4),
        ("Person answered task", 3),
        (super::PHASE_QUESTION, 1),
        ("delivered", 5),
        (BEGIN, 0),
        ("", 2),
    ]
    .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    Box::new([Box::new(chat), Box::new([])])
}

fn call(name: &[u8], value: &Value) -> Turn {
    Turn {
        lines: Box::new([Line::Call {
            name: name.into(),
            arguments: serde_json::to_vec(value).expect("tool JSON").into_boxed_slice(),
        }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    }
}
fn wait(words: &str) -> Turn {
    Turn {
        lines: Box::new([
            Line::Text { text: words.as_bytes().into() },
            Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() },
        ]),
        finish: Finish::ToolCalls,
        tokens: 20,
    }
}
fn then_wait(mut turn: Turn, words: &str) -> Turn {
    let mut lines = turn.lines.into_vec();
    lines.extend(wait(words).lines);
    turn.lines = lines.into_boxed_slice();
    turn
}
fn report(words: &str) -> Turn {
    call(b"finish", &json!({"form":"report","text":words,"fields":{}}))
}
fn offer(way: &str, title: &str, body: &str) -> Turn {
    call(b"deliver", &json!({"fields":{"title":title,"body":body,"way":way}}))
}

fn start(recipe: &str, words: &str) -> Turn {
    call(b"start", &json!({"recipe":recipe,"words":words}))
}

#[must_use]
pub fn step_4_1(_forge: SocketAddr) -> Box<[Script]> {
    Box::new([
        Script {
            pace: None,
            cue: Agent::Director.cue().into(),
            turns: Box::new([start("owner", A_SPEC), wait(SCHEDULED), report(DIRECTOR_REPORT)]),
        },
        Script {
            pace: None,
            cue: Agent::A.cue().into(),
            turns: Box::new([start("change", DESIGN_SPEC), wait(DESIGN_DELEGATED), report(A_REPORT)]),
        },
        Script {
            pace: None,
            cue: Agent::Design.cue().into(),
            turns: Box::new([
                call(b"write", &json!({"path":DESIGN_DOC,"content":DESIGN_WORDS})),
                call(b"finish", &json!({"form":"change","fields":{"title":DESIGN_TITLE,"body":DESIGN_LINE}})),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::Review.cue().into(),
            turns: Box::new([call(
                b"finish",
                &json!({"form":"verdict","label":"1","text":REVIEWED,"fields":{},"items":[]}),
            )]),
        },
    ])
}

#[must_use]
pub fn step_4_3(_forge: SocketAddr) -> Box<[Script]> {
    use super::{B_REPORT, B_SPEC, BENCHMARK, BENCHMARK_RUNNING, BENCHMARK_SPEC, CHECK, CHECK_REASON, CHECK_REPORT};
    use skein_fake_llm_domain::api::Piece;
    let mut cancel = call(b"cancel", &json!({"target":BENCHMARK,"reason":CHECK_REASON}));
    let mut lines = vec![Line::Pieces {
        pieces: Box::new([Piece {
            text: b"All workers placed; cancel the stalled benchmark.".as_slice().into(),
            hold: Some(crate::cluster::PLACED.into()),
        }]),
    }];
    lines.extend(cancel.lines);
    cancel.lines = lines.into_boxed_slice();
    Box::new([
        Script {
            pace: None,
            cue: Agent::Check.cue().into(),
            turns: Box::new([
                call(b"start", &json!({"recipe":"owner","words":B_SPEC,"wake":true})),
                wait("B scheduled; awaiting the benchmark on s2."),
                cancel,
                wait("Awaiting B's report after the benchmark's cancellation."),
                report(CHECK_REPORT),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::B.cue().into(),
            turns: Box::new([
                call(b"start", &json!({"recipe":"benchmark","words":BENCHMARK_SPEC,"wake":true})),
                // A grandchild needs an introduction to message the director.
                call(b"introduce", &json!({"left":CHECK,"right":BENCHMARK})),
                wait("B's benchmark is delegated."),
                report(B_REPORT),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::Benchmark.cue().into(),
            turns: Box::new([then_wait(
                call(b"message", &json!({"target":CHECK,"form":"words","words":BENCHMARK_RUNNING})),
                BENCHMARK_RUNNING,
            )]),
        },
    ])
}

/// The opener and the check share a forge, with a script for each distinct cue.
#[must_use]
pub fn step_4_1_4_3(forge: SocketAddr) -> Box<[Script]> {
    let mut scripts = step_4_1(forge).into_vec();
    scripts.extend(step_4_3(forge));
    scripts.into_boxed_slice()
}

/// Commit the question read before waiting through a worker's ending.
#[must_use]
pub fn step_4_6(_forge: SocketAddr) -> Box<[Script]> {
    use super::{HANG, HANG_PERSON, HANG_READ, HANG_REPORT, PHASE_QUESTION, PHASE_REPORT, PHASE_SPEC};
    Box::new([
        Script {
            pace: None,
            cue: HANG_PERSON.as_bytes().into(),
            turns: Box::new([
                offer("next-phase", PHASE_SPEC, "Ask for the green light before further work."),
                // Consult the project's phase notes before directing A. Unlike
                // wait, the completed tool turn commits the question read.
                {
                    let mut consulted = call(
                        b"recall",
                        &json!({"kind":"search","scopes":[{"kind":"project","project":super::PROJECT}],"query":"Export's next phase"}),
                    );
                    let mut lines = vec![Line::Text { text: HANG_READ.as_bytes().into() }];
                    lines.extend(consulted.lines);
                    consulted.lines = lines.into();
                    consulted
                },
                wait("The committed question waits for its answer."),
                wait("The next phase has its answer."),
                report(HANG_REPORT),
                report("A's next phase is offered."),
            ]),
        },
        Script {
            pace: None,
            cue: PHASE_SPEC.as_bytes().into(),
            turns: Box::new([
                call(b"message", &json!({"target":HANG,"form":"question","words":PHASE_QUESTION})),
                wait("The next phase awaits its answer."),
                report(PHASE_REPORT),
            ]),
        },
    ])
}

// Act 2, step 5.1 (testing/reference-case.md)
#[must_use]
pub fn step_5_1(_forge: SocketAddr) -> Box<[Script]> {
    let director: Box<[Turn]> =
        Box::new([start("owner", super::SCOPE_SPEC), wait(super::RULES_DELEGATED), report(super::RULES_REPORT)]);
    Box::new([
        // Only the director remains live after A's report. Its next checkout reads the pushed guide.
        Script { pace: None, cue: super::NEW_RULES.as_bytes().into(), turns: director.clone() },
        Script { pace: None, cue: super::OLD_RULES.as_bytes().into(), turns: director },
        Script { pace: None, cue: super::Agent::Scope.cue().into(), turns: Box::new([report(super::SCOPE_REPORT)]) },
    ])
}

#[must_use]
pub fn step_5_1_rules() -> Box<[Box<[Rule]>]> {
    let director = [(CROSSED, 2), (DELEGATED, 1), (DELIVERY, 1), (BEGIN, 0), ("", 1)]
        .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    // The fresh checkout's brief selects the report without another conversation turn.
    let resumed = [Rule { cue: Box::new([]), turn: 2 }];
    Box::new([Box::new(resumed), Box::new(director), Box::new([])])
}

// Act 2, step 5.3 (testing/reference-case.md)
#[must_use]
pub fn step_5_3(_forge: SocketAddr) -> Box<[Script]> {
    use super::{
        MOVER, MOVER_AMENDMENT_REVISION, MOVER_ASKED, MOVER_QUESTION, MOVER_REPORT, MOVER_SPEC, NEW_BRIEF, SHAPE,
        SHAPE_AMENDED, SHAPE_REASON, SHAPE_REPORT,
    };
    Box::new([
        Script {
            pace: None,
            cue: Agent::Shape.cue().into(),
            turns: Box::new([
                offer("amend", MOVER_SPEC, "Apply the new instructions after asking about them."),
                report("A's task is offered."),
                call(
                    b"amend",
                    &json!({"target":MOVER,"revision":MOVER_AMENDMENT_REVISION - 1,
                    "amendment":{"instructions":NEW_BRIEF,"reason":SHAPE_REASON}}),
                ),
                wait(SHAPE_AMENDED),
                report(SHAPE_REPORT),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::Mover.cue().into(),
            turns: Box::new([
                call(b"message", &json!({"target":SHAPE,"form":"question","words":MOVER_QUESTION})),
                wait(MOVER_ASKED),
                report(MOVER_REPORT),
            ]),
        },
    ])
}

#[must_use]
pub fn step_5_3_rules() -> Box<[Box<[Rule]>]> {
    let director = [
        (super::MOVER_REPORT, 4),
        (CROSSED, 4),
        ("Done: task", 3),
        (super::MOVER_QUESTION, 2),
        ("delivered", 1),
        (BEGIN, 0),
        ("", 3),
    ]
    .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    Box::new([Box::new(director), Box::new([])])
}

// Act 2, step 5.2 (testing/reference-case.md)
#[must_use]
pub fn step_5_2_rules() -> Box<[Box<[Rule]>]> {
    use super::{BOWNER, BOWNER_REPORT, H1};
    let table = |rows: &[(&str, u32)]| {
        rows.iter().map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn: *turn }).collect()
    };
    Box::new([
        table(&[(BOWNER_REPORT, 2), (CROSSED, 2), (&format!("{DELEGATED}{BOWNER}"), 1), (BEGIN, 0), ("", 1)]),
        table(&[
            (&format!("Result from task {H1}:"), 2),
            (CROSSED, 2),
            (&format!("{DELEGATED}{H1}"), 1),
            (BEGIN, 0),
            ("", 1),
        ]),
        Box::new([]),
        Box::new([]),
    ])
}

#[must_use]
pub fn step_5_2(_forge: SocketAddr) -> Box<[Script]> {
    use super::{BOWNER_REPORT, BOWNER_SPEC, H1_DOC, H1_LINE, H1_SPEC, H1_WORDS, PAUSE_REPORT, REVIEW_HOLD};
    use skein_fake_llm_domain::api::Piece;
    let mut verdict = call(b"finish", &json!({"form":"verdict","label":"1","text":REVIEWED,"fields":{},"items":[]}));
    let mut lines = vec![Line::Pieces {
        pieces: Box::new([Piece { text: b"h1's review is held.".as_slice().into(), hold: Some(REVIEW_HOLD.into()) }]),
    }];
    lines.extend(verdict.lines);
    verdict.lines = lines.into();
    Box::new([
        Script {
            pace: None,
            cue: Agent::Pause.cue().into(),
            turns: Box::new([start("owner", BOWNER_SPEC), wait("B owns h1."), report(PAUSE_REPORT)]),
        },
        Script {
            pace: None,
            cue: Agent::Bowner.cue().into(),
            turns: Box::new([start("change", H1_SPEC), wait("h1 is delegated."), report(BOWNER_REPORT)]),
        },
        Script {
            pace: None,
            cue: H1_SPEC.as_bytes().into(),
            turns: Box::new([
                call(b"write", &json!({"path":H1_DOC,"content":H1_WORDS})),
                call(b"finish", &json!({"form":"change","fields":{"title":"h1","body":H1_LINE}})),
            ]),
        },
        Script { pace: None, cue: Agent::Review.cue().into(), turns: Box::new([verdict]) },
    ])
}

// Act 2, step 5.4 (testing/reference-case.md)
fn direction_held(name: &[u8], mut turn: Turn) -> Turn {
    use skein_fake_llm_domain::api::Piece;
    let mut lines = vec![Line::Pieces {
        pieces: Box::new([Piece { text: super::DIRECTION_HELD_WORDS.as_bytes().into(), hold: Some(name.into()) }]),
    }];
    lines.extend(turn.lines);
    turn.lines = lines.into();
    turn
}

#[must_use]
pub fn step_5_4(_forge: SocketAddr) -> Box<[Script]> {
    use super::{
        B_DELEGATE_HOLD, B_FILE, B_WORDS, DIRECTION_REPORT, OVERLAP_OWNER_REPORT, OVERLAP_OWNER_SPEC, PLANNED,
        PLANNED_CANCEL_REASON, PLANNED_CODING_HOLD, PLANNED_SPEC, STORY_CHANGE, STORY_GREEN, STORY_OWNER_REPORT,
        STORY_OWNER_SPEC, STORY_SPEC, STORY_WORDS, X3, X3_CANCEL_REASON, X3_FILE, X3_REVIEW_HOLD, X3_SPEC, X3_WORDS,
    };
    let verdict = || call(b"finish", &json!({"form":"verdict","label":"1","text":REVIEWED,"fields":{},"items":[]}));
    Box::new([
        Script {
            pace: None,
            cue: Agent::Direction.cue().into(),
            turns: Box::new([
                then_wait(
                    call(
                        b"start",
                        &json!({"batch":[{"recipe":"owner","words":STORY_OWNER_SPEC},{"recipe":"overlap","words":OVERLAP_OWNER_SPEC}]}),
                    ),
                    "A and B own kit's work.",
                ),
                report(DIRECTION_REPORT),
                wait("The director is waiting for direction or the owners' reports."),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::StoryOwner.cue().into(),
            turns: Box::new([
                start("change", X3_SPEC),
                wait("x3's review waits."),
                call(b"cancel", &json!({"target":X3,"reason":X3_CANCEL_REASON})),
                wait("x3's cancellation is settling before a1 starts."),
                start("change", STORY_SPEC),
                wait("a1 is delegated."),
                report(STORY_OWNER_REPORT),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::OverlapOwner.cue().into(),
            turns: Box::new([
                direction_held(B_DELEGATE_HOLD, then_wait(start("change", PLANNED_SPEC), "h1's planned path waits.")),
                then_wait(
                    call(b"cancel", &json!({"target":PLANNED,"reason":PLANNED_CANCEL_REASON})),
                    "h1's cancellation is settling.",
                ),
                report(OVERLAP_OWNER_REPORT),
            ]),
        },
        Script {
            pace: None,
            cue: task_cue(Agent::X3Writer.cue()),
            turns: Box::new([
                call(b"write", &json!({"path":X3_FILE,"content":X3_WORDS})),
                call(b"finish", &json!({"form":"change","fields":{"title":"x3","body":"The deferred plan."}})),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::PlannedWriter.cue().into(),
            turns: Box::new([direction_held(PLANNED_CODING_HOLD, report("h1 did not produce a change."))]),
        },
        Script {
            pace: None,
            cue: task_cue(Agent::StoryWriter.cue()),
            turns: Box::new([
                call(b"edit", &json!({"path":B_FILE,"edits":[{"old":B_WORDS,"new":STORY_WORDS}]})),
                call(b"finish", &json!({"form":"change","fields":{"title":"a1","body":STORY_GREEN}})),
            ]),
        },
        // Each review starts with a fresh transcript. Select x3's by its
        // requester in the system brief; a1's review needs no hold.
        Script {
            pace: None,
            cue: format!("[Requested by task {X3}]").into_bytes().into(),
            turns: Box::new([direction_held(X3_REVIEW_HOLD, verdict())]),
        },
        Script {
            pace: None,
            cue: format!("[Requested by task {STORY_CHANGE}]").into_bytes().into(),
            turns: Box::new([verdict()]),
        },
    ])
}

/// Notice-driven replies keep the owner waiting until each change ends.
#[must_use]
pub fn step_5_4_rules() -> Box<[Box<[Rule]>]> {
    use super::{DIRECTION_MESSAGE, OVERLAP_OWNER, STORY_CHANGE, STORY_OWNER, STORY_OWNER_REPORT, X3};
    let director = [
        (STORY_OWNER_REPORT, 1),
        (CROSSED, 1),
        ("Held since ", 2),
        (&format!("{DELEGATED}{STORY_OWNER}, {OVERLAP_OWNER}"), 2),
        (BEGIN, 0),
        ("", 2),
    ]
    .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    let owner = [
        (CROSSED, 6),
        (&format!("Result from task {STORY_CHANGE}:"), 6),
        (&format!("Result from task {X3}:"), 4),
        ("Nothing more will come", 4),
        ("Done", 3),
        (DIRECTION_MESSAGE, 2),
        (&format!("{DELEGATED}{STORY_CHANGE}"), 5),
        (&format!("{DELEGATED}{X3}"), 1),
        (BEGIN, 0),
        ("", 1),
    ]
    .map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn });
    Box::new([
        Box::new(director),
        Box::new(owner),
        Box::new([]),
        Box::new([]),
        Box::new([]),
        Box::new([]),
        Box::new([]),
        Box::new([]),
    ])
}

// Act 3, step 6.4 (testing/reference-case.md)
#[must_use]
pub fn step_6_4(_forge: SocketAddr) -> Box<[Script]> {
    use super::{
        Agent, RED_BASE, RED_BROKEN, RED_FILE, RED_FIRST_HEAD, RED_REPAIR, RED_REPAIR_HOLD, RED_REVIEW_HOLD,
        RED_UPDATED_HEAD, REVIEWED,
    };
    let verdict = || call(b"finish", &json!({"form":"verdict","label":"1","text":REVIEWED,"fields":{},"items":[]}));
    Box::new([
        Script {
            pace: None,
            cue: review_cue(RED_FIRST_HEAD),
            turns: Box::new([direction_held(RED_REVIEW_HOLD, verdict())]),
        },
        Script {
            pace: None,
            cue: task_cue(Agent::RedRepairCoder.cue()),
            turns: Box::new([direction_held(
                RED_REPAIR_HOLD,
                finish_change(
                    call(b"edit", &json!({"path":RED_FILE,"edits":[{"old":RED_BROKEN,"new":RED_BASE}]})),
                    "Repair kit CI",
                    "Restore the green cue.",
                ),
            )]),
        },
        Script {
            pace: None,
            cue: format!("[Requested by task {RED_REPAIR}]").into_bytes().into(),
            turns: Box::new([verdict()]),
        },
        Script { pace: None, cue: review_cue(RED_UPDATED_HEAD), turns: Box::new([verdict()]) },
    ])
}

#[must_use]
pub fn step_6_4_rules() -> Box<[Box<[Rule]>]> {
    Box::new([Box::new([]), Box::new([]), Box::new([]), Box::new([])])
}

// A review now includes the change's words before its requester and head.
// Select a producer by the start of its task, so its cue in a review's
// quoted change cannot hide the review script's later, more specific cue.
fn task_cue(words: &[u8]) -> Box<[u8]> {
    [b"## Task\n\n".as_slice(), words].concat().into()
}

fn review_cue(head: u64) -> Box<[u8]> {
    use std::fmt::Write;
    let mut hex = String::new();
    for byte in &skein_fake_forge_domain::object_bytes(head)[..20] {
        write!(hex, "{byte:02x}").expect("head hex");
    }
    format!("Pull request at head {hex}").into_bytes().into()
}

fn finish_change(mut work: Turn, title: &str, body: &str) -> Turn {
    let mut lines = work.lines.into_vec();
    lines.extend(call(b"finish", &json!({"form":"change","fields":{"title":title,"body":body}})).lines);
    work.lines = lines.into();
    work
}

// Act 3, step 6.6 (testing/reference-case.md)
#[must_use]
pub fn step_6_6(_forge: SocketAddr) -> Box<[Script]> {
    use super::waiting::{APP, E1_SPEC, FILE, FIXED, KIT, PIN, REPIN_HOLD, REPIN_SPEC, REPORT, pin_input};
    Box::new([
        Script {
            pace: None,
            cue: Agent::WaitingStarter.cue().into(),
            turns: Box::new([
                then_wait(
                    call(
                        b"start",
                        &json!({"batch":[
                            {"recipe":"change","name":"e1","repository":KIT,"words":E1_SPEC},
                            {"recipe":"change","repository":APP,"words":REPIN_SPEC,"after":["e1"]}
                        ]}),
                    ),
                    "Both changes started.",
                ),
                report(REPORT),
                wait("Waiting for app to land."),
            ]),
        },
        Script {
            pace: None,
            cue: task_cue(Agent::WaitingKitCoder.cue()),
            turns: Box::new([finish_change(
                call(b"write", &json!({"path":FILE,"content":FIXED})),
                "e1",
                "Fix the fake.",
            )]),
        },
        Script {
            pace: None,
            cue: task_cue(Agent::WaitingAppCoder.cue()),
            turns: Box::new([direction_held(
                REPIN_HOLD,
                finish_change(
                    call(b"write", &json!({"path":PIN,"content":pin_input()})),
                    "Repin kit",
                    "Use e1's landed kit commit.",
                ),
            )]),
        },
        Script {
            pace: None,
            cue: Agent::Review.cue().into(),
            turns: Box::new([call(
                b"finish",
                &json!({"form":"verdict","label":"1","text":REVIEWED,"fields":{},"items":[]}),
            )]),
        },
    ])
}

#[must_use]
pub fn step_6_6_rules() -> Box<[Box<[Rule]>]> {
    use super::waiting::REPIN;
    Box::new([
        Box::new([
            Rule { cue: format!("Result from task {REPIN}:").into_bytes().into(), turn: 1 },
            Rule { cue: CROSSED.as_bytes().into(), turn: 1 },
            Rule { cue: DELEGATED.as_bytes().into(), turn: 2 },
            Rule { cue: BEGIN.as_bytes().into(), turn: 0 },
            Rule { cue: Box::new([]), turn: 2 },
        ]),
        Box::new([]),
        Box::new([]),
        Box::new([]),
    ])
}

// Act 3, step 6.8 (testing/reference-case.md).
#[must_use]
pub fn step_6_8(_forge: SocketAddr) -> Box<[Script]> {
    use super::qa::{
        CHANGE_SPEC, DIRECTOR_REPORT, OWNER_REPORT, OWNER_SPEC, QA_TEST, QA_TEST_PATH, SUBOWNER_REPORT, SUBOWNER_SPEC,
        TEST_REPORT, TESTER_SPEC,
    };
    let change = json!({"recipe":"change", "words":format!("{CHANGE_SPEC}\n\n{TEST_REPORT}")});
    Box::new([
        Script {
            pace: None,
            cue: Agent::QaDirector.cue().into(),
            turns: Box::new([
                then_wait(start("owner", OWNER_SPEC), "A owns QA."),
                report(DIRECTOR_REPORT),
                wait("A is still working."),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::QaOwner.cue().into(),
            turns: Box::new([
                then_wait(start("subowner", SUBOWNER_SPEC), "A1 owns QA."),
                report(OWNER_REPORT),
                wait("A1's QA continues."),
            ]),
        },
        Script {
            pace: None,
            cue: Agent::QaSubowner.cue().into(),
            turns: Box::new([
                then_wait(start("tester", TESTER_SPEC), "T tests M1."),
                then_wait(call(b"start", &change), "c lands T's test."),
                report(SUBOWNER_REPORT),
                wait("QA's change is still working."),
            ]),
        },
        Script { pace: None, cue: Agent::QaTester.cue().into(), turns: Box::new([report(TEST_REPORT)]) },
        Script {
            pace: None,
            cue: Agent::QaCoder.cue().into(),
            turns: Box::new([finish_change(
                call(b"write", &json!({"path":QA_TEST_PATH,"content":QA_TEST})),
                "M1 QA",
                "Land T's regression test.",
            )]),
        },
        Script {
            pace: None,
            cue: Agent::Review.cue().into(),
            turns: Box::new([call(
                b"finish",
                &json!({"form":"verdict","label":"1","text":REVIEWED,"fields":{},"items":[]}),
            )]),
        },
    ])
}

#[must_use]
pub fn step_6_8_rules() -> Box<[Box<[Rule]>]> {
    use super::qa::{C, OWNER_REPORT, SUBOWNER_REPORT, T, TEST_REPORT};
    let table = |entries: &[(&str, u32)]| -> Box<[Rule]> {
        entries.iter().map(|(cue, turn)| Rule { cue: cue.as_bytes().into(), turn: *turn }).collect()
    };
    Box::new([
        table(&[(OWNER_REPORT, 1), (CROSSED, 1), (DELEGATED, 2), (BEGIN, 0), ("", 2)]),
        table(&[(SUBOWNER_REPORT, 1), (CROSSED, 1), (DELEGATED, 2), (BEGIN, 0), ("", 2)]),
        table(&[
            (&format!("Result from task {C}:"), 2),
            (CROSSED, 2),
            (&format!("Result from task {T}:"), 1),
            (TEST_REPORT, 1),
            ("Nothing more will come", 1),
            (DELEGATED, 3),
            (BEGIN, 0),
            ("", 3),
        ]),
        Box::new([]),
        Box::new([]),
        Box::new([]),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_fake_llm_domain::{self as fake, api};
    use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};

    fn answer(scripts: Box<[Script]>, rules: Box<[Box<[Rule]>]>, agent: Agent, fresh: &str) -> api::Answer {
        let mut recipe = crate::llm::played_by_input(scripts, rules);
        let message =
            |role, words: &[u8]| api::Message { role, parts: Box::new([api::Part::Text { text: words.into() }]) };
        let query = api::Query {
            credential: None,
            caching: api::Caching::Unscoped,
            model: b"fake".as_slice().into(),
            system: agent.cue().into(),
            tools: ["cancel", "finish", "wait"]
                .map(|name| api::ToolSpec {
                    name: name.as_bytes().into(),
                    description: Box::new([]),
                    parameters: b"{}".as_slice().into(),
                })
                .into(),
            choice: api::ToolChoice::Auto,
            messages: Box::new([
                message(api::Role::User, CROSSED.as_bytes()),
                message(api::Role::Assistant, b"The preceding feedback has been read."),
                message(api::Role::User, fresh.as_bytes()),
            ]),
            max_tokens: 4096,
        };
        let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: recipe.domain_limits };
        let mut out = Queue::uncapped();
        fake::step(
            &mut recipe.domain,
            &env,
            fake::Event::Call { reply_to: ReplyTo::new(Token::new(1)), call: Token::new(1), query },
            &mut out,
        );
        loop {
            if let Some(request) = out.pop() {
                match request {
                    fake::Request::Reply { result, .. } => return result.expect("script accepted the query"),
                    fake::Request::Hold { .. } => {
                        let name = crate::cluster::PLACED;
                        assert!(recipe.domain.is_held(name), "only cluster placement holds a scripted reply");
                        fake::step(&mut recipe.domain, &env, fake::Event::Release { name: name.into() }, &mut out);
                    }
                    fake::Request::Piece { .. } => {}
                }
            }
            env.now = recipe.domain.next_deadline().expect("a reply is scheduled");
            fake::fire(&mut recipe.domain, &env, &mut out);
        }
    }

    fn check_finish_feedback(scripts: &[Script], rules: &[Box<[Rule]>], agent: Agent, report: &str) {
        let crossed = format!("{CROSSED} Read them before finishing.\n2: forge landing 910a2dec -> 6e73e372");
        for (fresh, finishes) in [("2: forge landing 910a2dec -> 975835de", false), (crossed.as_str(), true)] {
            let reply = answer(scripts.into(), rules.into(), agent, fresh);
            assert_eq!(reply.finish, Finish::ToolCalls);
            let calls: Vec<_> = reply
                .parts
                .iter()
                .filter_map(|part| match part {
                    api::Part::ToolCall { name, arguments, .. } => Some((name.as_ref(), arguments.as_ref())),
                    api::Part::Opaque { .. } | api::Part::Text { .. } | api::Part::ToolOutput { .. } => None,
                })
                .collect();
            assert_eq!(calls.len(), 1, "one scripted judgement");
            let (name, arguments) = calls[0];
            let arguments: Value = serde_json::from_slice(arguments).expect("tool arguments");
            if finishes {
                assert_eq!(name, b"finish", "new feedback must complete the final report");
                assert_eq!(arguments, json!({"form":"report","text":report,"fields":{}}));
            } else {
                assert_eq!(name, b"wait", "ordinary fresh landing must not replay an older crossed finish");
                assert_eq!(arguments, json!({}));
            }
        }
    }

    #[test]
    fn case_4_3_reads_messages_beside_working_results_before_waiting() {
        use super::super::{B, B_REPORT, BENCHMARK, BENCHMARK_RUNNING, CHECK_REASON, CHECK_REPORT};
        let delegated = format!("{DELEGATED}{B}");
        let running = format!("{BENCHMARK}{DELIVERY}{BENCHMARK_RUNNING}");
        let cases = [
            (Agent::Check, delegated.clone(), "wait", json!({})),
            (
                Agent::Check,
                format!("{delegated}\n{running}"),
                "cancel",
                json!({"target":BENCHMARK,"reason":CHECK_REASON}),
            ),
            (Agent::Check, running, "cancel", json!({"target":BENCHMARK,"reason":CHECK_REASON})),
            (
                Agent::Check,
                format!("Done\n{B_REPORT}"),
                "finish",
                json!({"form":"report","text":CHECK_REPORT,"fields":{}}),
            ),
            (Agent::Check, "Done".to_owned(), "wait", json!({})),
            (
                Agent::B,
                format!("Tasks introduced\n{CHECK_REASON}"),
                "finish",
                json!({"form":"report","text":B_REPORT,"fields":{}}),
            ),
        ];
        for (agent, fresh, tool, arguments) in cases {
            let reply = answer(step_4_1_4_3(([127, 0, 0, 1], 3000).into()), step_4_1_4_3_rules(), agent, &fresh);
            let calls: Vec<_> = reply
                .parts
                .iter()
                .filter_map(|part| match part {
                    api::Part::ToolCall { name, arguments, .. } => Some((name.as_ref(), arguments.as_ref())),
                    api::Part::Opaque { .. } | api::Part::Text { .. } | api::Part::ToolOutput { .. } => None,
                })
                .collect();
            assert_eq!(calls.len(), 1, "one judgement for {agent:?}: {fresh}");
            assert_eq!(calls[0].0, tool.as_bytes(), "{agent:?}: {fresh}");
            assert_eq!(
                serde_json::from_slice::<Value>(calls[0].1).expect("arguments"),
                arguments,
                "{agent:?}: {fresh}"
            );
        }
    }

    #[test]
    fn case_5_4_owner_finishes_after_crossed_report_and_waits_on_fresh_landing() {
        check_finish_feedback(
            &step_5_4(([127, 0, 0, 1], 3000).into()),
            &step_5_4_rules(),
            Agent::StoryOwner,
            super::super::STORY_OWNER_REPORT,
        );
    }
}
