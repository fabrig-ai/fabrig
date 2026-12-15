//! A GitHub App without a listener (temper/docs/design/protocol/forge/README.md, 4.1).
use skein_fake_forge_domain::{Observation, api as raw};
use skein_fake_forge_forgejo::Route;
use skein_fake_forge_github::delivery::{Config, LogEntry};
use skein_forge::api::Change;
use skein_forge_connection::{Event, Fact};
use skein_forge_kit::joint::{self, REPO};
use skein_lib::{Duration, Wall};
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{
    LIMITS,
    changes::{branch_name, change_row},
    translate::commit,
};
use temper_engine_protocol_forge_world::{fixtures, protocol::Protocol};

const TASK: u64 = 51;
const HEAD: &[u8] = b"temper/51";
const BASE: &[u8] = b"main";
const POLICY: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = true\nup_to_date = true\n";
const LOG_POLL: Duration = Duration::from_secs(5);
const HINTED: Duration = Duration::from_secs(1);
const CI_TIME: Duration = Duration::from_secs(20);
const PATIENCE: Duration = Duration::from_secs(40);
const NO_POLL: Duration = Duration::from_secs(3600);
const PUSH: &[u8] = b"push";
const PULL: &[u8] = b"pull_request";
const SUITE: &[u8] = b"check_suite";
const CI_COMPANIONS: &[&[u8]] = &[b"check_run", b"workflow_job"];
const SETUP_EVENTS: &[&[u8]] = &[PUSH, PULL, SUITE, b"check_run", b"workflow_job"];

fn after(at: Wall, duration: Duration) -> Wall {
    Wall::from_nanos(at.as_nanos() + duration.as_nanos())
}

fn checks() -> raw::Checks {
    let mut checks = joint::checks(1000);
    checks.latency_min = CI_TIME;
    checks.latency_max = CI_TIME;
    checks
}

fn saved(world: &Protocol) -> &top::ChangeHot {
    let Some(top::Stored::ChangeHot(row)) = world.stored().get(&top::Key::ChangeHot(TASK)) else {
        panic!("the change is saved")
    };
    row
}

fn checking(world: &mut Protocol, pull: u64, head: u64) {
    let mut row = change_row();
    row.change.since = world.wall();
    row.change.gates = Box::new([]);
    row.change.last_head = Some(commit(head));
    row.change.state = change::State::Checking { head: commit(head) };
    row.pull = Some(pull);
    world.event(top::Event::Change { row });
    let branch = branch_name(HEAD);
    world.event(top::Event::Names {
        task: TASK,
        resources: Box::new([
            branch.clone(),
            top::Name { forge: REPO.forge, repository: REPO.repository, what: top::What::Pull(pull) },
        ]),
    });
    world.event(top::Event::Hold { entry: 0, task: TASK, resource: branch, from: None });
    world.run_for(0);
    world.take_seen();
}

struct Owner {
    entry: u64,
    due: bool,
    until: Option<Wall>,
    wakes: Vec<Wall>,
}

impl Owner {
    fn start() -> Self {
        Self { entry: 1, due: true, until: None, wakes: Vec::new() }
    }

    // Like the root, run a step on real news or the procedure's own wait. The
    // scenario never periodically steps a change in order to discover a verdict.
    fn turn(&mut self, world: &mut Protocol, deadline: Wall) {
        for request in world.take_seen() {
            match request {
                top::Request::WakeProcedure { task: TASK } => {
                    self.wakes.push(world.wall());
                    self.due = true;
                }
                top::Request::ChangeDecision { task: TASK, decision, entry, .. } => {
                    if let Some(entry) = entry {
                        world.event(top::Event::Committed { entry });
                    }
                    match decision {
                        change::Decision::Wait { until } => self.until = until,
                        change::Decision::Hold(cause) => panic!("healthy change held: {cause:?}"),
                        change::Decision::Ready | change::Decision::None => self.due = true,
                        change::Decision::Effect(_) | change::Decision::Finish { .. } => {}
                        other => panic!("unexpected change decision: {other:?}"),
                    }
                }
                _ => {}
            }
        }
        if self.until.is_some_and(|at| at <= world.wall()) {
            self.until = None;
            self.due = true;
        }
        if self.due {
            self.due = false;
            assert!(self.entry <= 24, "the procedure settles between wakes");
            super::protocol::step_change(world, self.entry, change::Status::Unknown, false);
            self.entry += 1;
            world.run_for(0);
        } else {
            world.run_until_output(deadline.min(self.until.unwrap_or(deadline)));
        }
    }
}

fn only_new_row(world: &mut Protocol, after_rows: usize, event: &[u8], action: Option<&[u8]>) -> LogEntry {
    let rows = world.github_log_entries();
    let [entry] = &rows.as_slice()[after_rows..] else {
        panic!("only the selected delivery is new: {:?}", &rows.as_slice()[after_rows..]);
    };
    assert_eq!(entry.row.event.as_ref(), event);
    assert_eq!(entry.row.action.as_deref(), action);
    assert_eq!(entry.row.status_code, 502, "App without a listener");
    LogEntry { row: entry.row.clone(), visible_at: entry.visible_at }
}

fn heard(world: &Protocol, row: &LogEntry, after_hints: usize, change: &Change) -> Wall {
    let [hint] = &world.hints()[after_hints..] else {
        panic!(
            "only the selected delivery hints: {:?}; selected row visible {:?}, now {:?}, log facts {:?}, statuses {:?}, reads {:?}",
            &world.hints()[after_hints..],
            row.visible_at,
            world.wall(),
            world.forge_facts(),
            world.github_log_statuses(),
            world
                .requests()
                .filter(|(_, line)| line.starts_with(b"GET /app/hook/deliveries"))
                .map(|(at, line)| (at, String::from_utf8_lossy(line)))
                .collect::<Vec<_>>()
        );
    };
    assert_eq!(hint.hint.repository, REPO);
    assert_eq!(&hint.hint.change, change);
    let route = format!("GET /app/hook/deliveries/{} HTTP/", row.row.id);
    let at = world.requests().find(|(_, line)| line.starts_with(route.as_bytes())).expect("read the selected row").0;
    assert!(at >= row.visible_at && at <= after(row.visible_at, LOG_POLL));
    at
}

fn updated(event: &[u8]) -> (Protocol, Owner, u64, u64, Wall) {
    let mut limits = LIMITS;
    limits.client.poll = NO_POLL;
    limits.client.poll_max = NO_POLL;
    limits.client.slow = NO_POLL;
    limits.client.fallback = NO_POLL;
    limits.client.hinted = HINTED;
    assert_eq!(fixtures::protocol_limits().log_poll, LOG_POLL);
    let mut deliveries = Config::standard();
    deliveries.update_min = HINTED;
    deliveries.update_max = Duration::from_secs(3);
    // Put the update's visibility and the log poll between the two timed
    // write lookups. The test checks that readback does not beat the hint.
    deliveries.log_min = Duration::from_millis(10);
    deliveries.log_max = deliveries.log_min;
    let mut world = Protocol::github_with_delivery_log(72, checks(), &limits, deliveries);
    world.adopt();
    world.run_for(5);
    assert!(world.github_log_entries().is_empty());
    assert_eq!(world.github_log_statuses().first(), Some(&200));
    // Leave the baseline empty until the delivery under test is made.
    world.omit_github_log_events(SETUP_EVENTS);
    world.push_file(BASE, b".temper/landing.toml", POLICY);
    world.produce(HEAD);
    let old = world.branch(HEAD);
    let pull = world.open_pull(HEAD, BASE);
    world.push_file(BASE, b"new-base", b"base advanced");
    world.run_for(25);
    let last_poll = world
        .requests()
        .filter(|(_, line)| line.starts_with(b"GET /app/hook/deliveries?"))
        .last()
        .expect("log polls")
        .0;
    world.run_until(after(last_poll, Duration::from_millis(3050)));
    assert!(passed(&world, old), "the old head already passed its checks");
    assert!(world.github_log_entries().is_empty());
    assert_eq!(world.delivery_hints(), 0);
    let (omitted, action) = if event == PUSH { (PULL, None) } else { (PUSH, Some(b"synchronize".as_slice())) };
    world.omit_github_log_events(&[omitted]);
    checking(&mut world, pull, old);
    let start = world.wall();
    let mut owner = Owner::start();
    let deadline = after(start, PATIENCE);
    while world.tally().routes.get(&Route::Update).copied().unwrap_or(0) == 0 && world.wall() < deadline {
        owner.turn(&mut world, deadline);
    }
    assert_eq!(world.tally().routes.get(&Route::Update), Some(&1), "the rule requires a real update");
    assert_eq!(world.branch(HEAD), old, "GitHub answered before applying the update");
    while saved(&world).change.last_head == Some(commit(old)) && world.wall() < deadline {
        owner.turn(&mut world, deadline);
    }
    let new = world.branch(HEAD);
    assert_ne!(new, old, "the fake applied its delayed update");
    let row = only_new_row(&mut world, 0, event, action);
    let expected = if event == PUSH {
        Change::BranchMoved { branch: HEAD.into(), head: commit(new), actor: 9 }
    } else {
        Change::Item(pull)
    };
    let read = heard(&world, &row, 0, &expected);
    let taken = world.wall();
    assert_eq!(saved(&world).change.last_head, Some(commit(new)), "change must take the updated head");
    assert!(owner.wakes.iter().any(|at| *at >= read && *at <= taken), "the delivery wakes the procedure");
    assert!(taken >= read && taken <= after(row.visible_at, LOG_POLL.saturating_add(HINTED)));
    // The +1 s lookup still saw the old head. The next timed lookup
    // is at +3 s; the selected delivery must beat it.
    assert!(row.row.delivered_at > after(start, HINTED));
    assert!(taken < after(start, Duration::from_secs(3)), "a timed update lookup must not win");
    eprintln!(
        "{} to updated head: {} ns",
        String::from_utf8_lossy(event),
        taken.as_nanos() - row.visible_at.as_nanos()
    );
    (world, owner, pull, new, row.row.delivered_at)
}

fn passed(world: &Protocol, head: u64) -> bool {
    world.observations().iter().any(|observation| {
        matches!(observation,
            Observation::Reported { commit, state: raw::Check::Passed, .. } if *commit == head
        )
    })
}

fn merged(world: &Protocol, pull: u64, head: u64) -> bool {
    world.observations().iter().any(|observation| {
        matches!(observation,
            Observation::Merged { number, head: merged, .. } if *number == pull && *merged == head
        )
    })
}

#[test]
fn a_logged_push_wakes_the_delayed_update() {
    let (mut world, ..) = updated(PUSH);
    assert!(matches!(world.forge_facts(), [Event::Fact { forge, fact: Fact::Delivering }] if *forge == REPO.forge));
    world.finish();
}

#[test]
fn a_logged_synchronize_wakes_the_delayed_update_without_a_push() {
    let (mut world, ..) = updated(PULL);
    world.finish();
}

#[test]
fn a_logged_check_suite_lands_the_updated_head_without_job_or_run_deliveries() {
    let (mut world, mut owner, pull, head, made) = updated(PULL);
    let log_before = world.github_log_entries().as_slice().len();
    let hints_before = world.delivery_hints();
    world.omit_github_log_events(CI_COMPANIONS);
    let verdict = after(made, CI_TIME);
    while world.wall() < verdict {
        owner.turn(&mut world, verdict);
    }
    assert!(passed(&world, head));
    assert!(!merged(&world, pull, head), "CI alone does not wake the change before the delivery");
    let row = only_new_row(&mut world, log_before, SUITE, Some(b"completed"));
    let deadline = after(row.visible_at, LOG_POLL.saturating_add(HINTED));
    while !merged(&world, pull, head) && world.wall() < deadline {
        owner.turn(&mut world, deadline);
    }
    let read = heard(&world, &row, hints_before, &Change::Commit(commit(head)));
    let landed = world.wall();
    assert!(merged(&world, pull, head), "the suite's verdict must land the change");
    assert!(owner.wakes.iter().any(|at| *at >= read && *at <= landed));
    assert!(landed >= read && landed <= after(row.visible_at, LOG_POLL.saturating_add(HINTED)));
    eprintln!("check_suite to merge: {} ns", landed.as_nanos() - row.visible_at.as_nanos());
    world.finish();
}

#[test]
fn unchanged_log_polls_are_free_and_ci_still_lands_without_hints() {
    let mut limits = LIMITS;
    limits.client = temper_limits_fixtures::small().forge.client;
    let mut world = Protocol::github_with_limits(71, checks(), &limits);
    world.adopt();
    world.run_for(5);
    assert_eq!(world.github_log_statuses(), &[200]);
    let pushed = world.wall();
    world.produce(HEAD);
    let head = world.branch(HEAD);
    let pull = world.open_pull(HEAD, BASE);
    checking(&mut world, pull, head);
    let verdict = after(pushed, CI_TIME);
    let deadline = after(verdict, limits.client.poll_max);
    let mut owner = Owner::start();
    while !merged(&world, pull, head) && world.wall() < deadline {
        owner.turn(&mut world, deadline);
    }
    assert!(passed(&world, head));
    assert!(merged(&world, pull, head), "regular polling lands within poll_max without log news");
    assert!(world.wall() >= verdict && world.wall() <= deadline);
    assert_eq!(world.delivery_hints(), 0);
    let polls = &world.github_log_statuses()[1..];
    // Like Answered.free, a bodyless 304 is one free exchange. The log reads
    // have no enclosing call, so count them separately from installation calls.
    let free = polls.iter().filter(|&&status| status == 304).count();
    assert!(free >= 2);
    assert_eq!(free, polls.len(), "every poll after the baseline is unchanged");
    let requests = world.requests().filter(|(_, line)| line.starts_with(b"GET /app/hook/deliveries")).count();
    assert_eq!(requests, 1 + free, "no other log requests or unanswered polls");
    eprintln!("CI verdict to merge: {} ns; {free} free log polls", world.wall().as_nanos() - verdict.as_nanos());
    world.finish();
}
