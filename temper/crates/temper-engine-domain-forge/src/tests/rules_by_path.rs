//! A file rule's gate covers the whole branch, whatever paths the change touches.
use super::*;
use crate::settings::{Asked, Edit, LandingRule, RuleGate, SizedValue, Value};
use skein_forge::api::{Answer, Commit, Op, Read};
use standing::{keep, queued_fixture, rule};
use temper_engine_domain_forge_change as change;
use temper_protocol_reaches::{Classes, PathSet};

const NEW: Commit = [8; 32];
const GATE: u32 = 9;

fn gated() -> LandingRule {
    let mut gated = rule();
    gated.ci = true;
    gated.up_to_date = true;
    gated.gates = Box::new([RuleGate { number: GATE, blocking: true, freshness: JudgeFreshness::Exact }]);
    gated
}

fn classes(number: u32, pattern: &[u8]) -> Asked {
    Asked {
        kind: 8,
        scope: 5,
        number,
        edit: Edit::Set(SizedValue {
            size: 128,
            value: Value::Classes(Classes {
                items: Box::new([]),
                sets: Box::new([PathSet {
                    number: 1,
                    name: b"protocol".as_slice().into(),
                    patterns: Box::new([pattern.into()]),
                }]),
            }),
        }),
    }
}

/// The queued change with the gated file rule and the legacy path classes kept.
fn fixture() -> Domain {
    let mut d = queued_fixture();
    d.keep_settings(&env(), 2, None, &[classes(1, b"src/protocol.*")], &mut Queue::uncapped());
    keep(&mut d, 5, 1, gated());
    d
}

fn step(d: &mut Domain, released: bool) {
    let mut event = fixtures::change_step();
    if let Event::StepChange { heard, .. } = &mut event {
        heard.released = released;
    }
    outputs(d, event);
}

/// What one step asked and decided.
struct Step {
    decisions: skein_lib::List<change::Decision>,
    writes: u32,
    paths: bool,
}

/// The forge's answer to one read: the branch and the pull at `head`, the base `behind` or not.
fn forge_answer(read: Read, head: Commit, behind: bool) -> Result<Answer, skein_forge::api::Error> {
    if let Read::File { .. } = read {
        return Err(skein_forge::api::Error::Missing);
    }
    if let Read::Branch { branch } = &read {
        let tip = if branch.as_ref() == b"temper/51" { head } else { fixtures::BASE };
        return Ok(Answer::Commit(tip));
    }
    if let Read::Pull { .. } = read {
        let mut pull = fixtures::open_pull();
        pull.commit = head;
        return Ok(Answer::Pull(pull));
    }
    if let Read::Checks { .. } = read {
        return Ok(fixtures::checks(skein_forge::api::Check::Passed));
    }
    if let Read::Commits { .. } = read {
        let mut commits = skein_lib::List::uncapped();
        if behind {
            let landed = skein_forge::api::CommitMessage {
                id: fixtures::BASE,
                time: 0,
                parents: Box::new([]),
                message: Box::new([]),
            };
            commits.push(landed).expect("uncapped");
        }
        return Ok(Answer::Commits { commits: commits.into_boxed(), more: false });
    }
    if let Read::Reviews { .. } = read {
        return Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false });
    }
    if let Read::Compare { before, after } = read {
        let touched: Box<[u8]> = b"src/protocol.h".as_slice().into();
        return Ok(Answer::Compare {
            base: None,
            before,
            after,
            files: Box::new([touched]),
            ahead: 1,
            behind: 0,
            changed: 1,
        });
    }
    panic!("unexpected read {read:?}")
}

/// Answer the step's reads until it has decided.
fn drive(d: &mut Domain, head: Commit, behind: bool) -> Step {
    let mut step = Step { decisions: skein_lib::List::uncapped(), writes: 0, paths: false };
    let mut open: Queue<Request> = Queue::uncapped();
    for request in ready(d) {
        open.push(request);
    }
    for _ in 0_u32..64 {
        let Some(request) = open.pop() else { break };
        if let Request::ChangeDecision { decision, .. } = request {
            step.decisions.push(decision).expect("uncapped");
        } else if let Request::Call { call, op: Op::Read(read), .. } = request {
            if let Read::Compare { .. } | Read::PullFiles { .. } = read {
                step.paths = true;
            }
            for next in fixtures::answer(d, call, forge_answer(read, head, behind)) {
                open.push(next);
            }
            for next in ready(d) {
                open.push(next);
            }
        } else if let Request::Call { op: Op::Write(_), .. } = request {
            step.writes = step.writes.saturating_add(1);
        }
    }
    step
}

fn gate_at(head: Commit) -> change::Decision {
    change::Decision::Delegate(change::Delegate::Gate { number: u64::from(GATE), head })
}

#[test]
fn a_file_rule_gate_is_asked_before_any_merge_or_update_without_reading_paths() {
    for behind in [false, true] {
        let mut d = fixture();
        step(&mut d, false);
        let asked = drive(&mut d, fixtures::HEAD, behind);
        assert_eq!(asked.decisions.as_slice(), [gate_at(fixtures::HEAD)], "behind {behind}");
        assert_eq!((asked.writes, asked.paths), (0, false), "no merge or update while its blocking gate is short");
        assert!(d.entries.is_empty());
    }
}

#[test]
fn a_new_head_holds_the_change_and_its_release_asks_the_gate_at_that_head() {
    let mut d = fixture();
    step(&mut d, false);
    assert_eq!(drive(&mut d, fixtures::HEAD, false).decisions.as_slice(), [gate_at(fixtures::HEAD)]);
    step(&mut d, false);
    let moved = drive(&mut d, NEW, false);
    assert_eq!(moved.decisions.as_slice(), [change::Decision::Hold(change::Cause::BranchMoved)]);
    assert_eq!(moved.writes, 0);
    step(&mut d, true);
    let released = drive(&mut d, NEW, false);
    assert_eq!(
        released.decisions.as_slice(),
        [gate_at(NEW)],
        "the released change asks the gate again at the head it found"
    );
    assert_eq!(released.writes, 0);
}

fn woke(out: &[Request]) -> bool {
    for request in out {
        if let Request::WakeProcedure { task: fixtures::CHANGE } = request {
            return true;
        }
    }
    false
}

#[test]
fn changing_legacy_classes_does_not_wake_a_change() {
    for (rule_changes, wakes) in [(false, false), (true, true)] {
        let mut d = fixture();
        step(&mut d, false);
        drive(&mut d, fixtures::HEAD, false);
        fire(&mut d, &env(), &mut Queue::uncapped());
        let item = if rule_changes {
            Asked {
                kind: 1,
                scope: 0,
                number: 1,
                edit: Edit::Set(SizedValue { value: Value::Rule(gated()), size: 128 }),
            }
        } else {
            classes(2, b"docs/**")
        };
        let mut out = Queue::uncapped();
        d.keep_settings(&env(), 3, None, &[item], &mut out);
        let mut due = Queue::uncapped();
        fire(&mut d, &env(), &mut due);
        let woken = woke(&collected(out)) || woke(&collected(due));
        assert_eq!(woken, wakes, "a changed rule wakes live changes; legacy classes do not");
    }
}
