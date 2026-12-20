use super::*;
use skein_forge::api::{Answer, Check, JobAttempt, Read, Status, Step};
use temper_engine_domain_forge_change as change;

#[path = "brief/ci_reads.rs"]
mod ci_reads;
#[path = "brief/landing_pin.rs"]
mod landing_pin;

#[test]
fn decided_brief_lists_stock_numbers_and_cuts_whole_lines() {
    let classes = temper_protocol_reaches::Classes::stock();
    let lines = brief_decided::lines(&classes).expect("stock worded items");
    let start = skein_lib::bytes::line_end(&lines).unwrap().saturating_add(1);
    assert_eq!(
        lines.get(start..).unwrap(),
        b"- 8, findings: routine repairs after landing; decided.\n\
          - 9, implementation: a product choice: what a person sees, reads or can do; asks whatever the dial.\n\
          - 10, departure: a departure that changes what a person sees, reads or can do; asks whatever the dial.\n"
    );
    brief_decided::render(&lines, 200).expect_err("no item fits");
    let cut = brief_decided::render(&lines, 275).expect("one line fits");
    let kept = cut.get(start..).unwrap();
    assert!(kept.starts_with(b"- 8, findings: routine repairs after landing; decided.\n["));
    assert_eq!(skein_lib::bytes::find(kept, b"- 9"), None);
    assert!(kept.ends_with(b" bytes cut]\n"));
}

#[test]
fn a_grouped_decided_brief_cuts_before_a_heading_without_an_item() {
    use temper_protocol_reaches::{Class, Classes, Item, Kind, Subject};

    let item =
        |words: &[u8]| Item { subject: Subject::Kind(Kind::Tests), words: words.into(), class: Class::Ask, act: None };
    let classes = |words: &[u8]| Classes { items: Box::new([item(words)]), sets: Box::default() };
    let different = Classes { items: Box::new([item(b"a"), item(b"")]), sets: Box::default() };
    let source = Domain::copy_decided_brief(Box::new([
        (10, classes(b"")),
        (20, classes(b"a")),
        (30, different),
        (40, classes(b"a")),
    ]));
    let Some(BriefSource::DecidedItems { lines }) = source else { panic!("worded groups") };
    let opening = skein_lib::bytes::line_end(&lines).expect("opening line") + 1;
    let first = b"For questions 20, 40:\n- 1, tests: a; asks.\n";
    let second = b"For question 30:\n- 1, tests: a; asks.\n";
    assert_eq!(&lines[opening..], skein_lib::bytes::concat(&[first, second]).as_ref());
    let marker = format!("[{} bytes cut]\n", second.len());
    let only_heading = u32::try_from(opening + b"For questions 20, 40:\n".len() + marker.len()).unwrap();
    brief_decided::render(&lines, only_heading).expect_err("a heading cannot stand as the only item");
    let dangling = u32::try_from(opening + first.len() + b"For question 30:\n".len() + marker.len()).unwrap();
    assert_eq!(
        brief_decided::render(&lines, dangling).unwrap().as_ref(),
        skein_lib::bytes::concat(&[&lines[..opening], first, marker.as_bytes()]).as_ref(),
    );
    assert!(Domain::copy_decided_brief(Box::new([(10, classes(b""))])).is_none());
}

// temper-service's shipped root.brief.budgets.ci; read_bytes is 4608 and
// forge.client.answer_bytes exceeds the five-check log share of 819 bytes.
const SHIPPED_CI: u32 = 4096;
pub(super) const SECTION: Token = Token::new(99);
const STEP: &[u8] = b"Each pull request adds changes/<its number>.md";
#[expect(clippy::disallowed_macros, reason = "the regression embeds recorded runner fixture bytes")]
const RUNNER_LOG: &[u8] = include_bytes!("fixtures/ci/red-changes.log");
pub(super) const HEAD: [u8; 32] = [
    0xc1, 0xfb, 0x35, 0x99, 0xfa, 0x12, 0xc9, 0x76, 0x6f, 0x9c, 0xc1, 0x62, 0x84, 0x44, 0x16, 0xe8, 0x7a, 0x92, 0x91,
    0x82, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

// Contexts, descriptions, links and attempt copied from g1's red.json.
fn red_checks() -> Box<[Status]> {
    Box::new([
        Status {
            at: env().now,
            context: b"/ check (pull_request)".as_slice().into(),
            check: Check::Passed,
            description: b"Successful in 0s".as_slice().into(),
            url: b"/playground/widget/actions/runs/4/jobs/0".as_slice().into(),
            job: None,
        },
        Status {
            at: env().now,
            context: b"/ changes (pull_request)".as_slice().into(),
            check: Check::Failed,
            description: b"Failing after 1s".as_slice().into(),
            url: b"/playground/widget/actions/runs/4/jobs/1".as_slice().into(),
            job: Some(JobAttempt { head: HEAD, run: 4, job: 6, attempt: 1 }),
        },
    ])
}

fn gather(checks: Box<[Status]>, log: &[u8], budget: u32) -> Domain {
    gather_run(checks, log, budget, None)
}

fn gather_run(checks: Box<[Status]>, log: &[u8], budget: u32, run: Option<skein_forge::api::Run>) -> Domain {
    let job_bound = (budget / 5)
        .min(
            budget
                .checked_div(u32::try_from(checks.len()).expect("bounded checks").max(1))
                .expect("positive check count")
                / 2,
        )
        .max(1);
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = temper_engine_domain_forge_change::State::Repairing {
        requested: true,
        why: temper_engine_domain_forge_change::Repair::Ci,
    };
    outputs(&mut d, Event::Change { row });
    outputs(
        &mut d,
        Event::PlanBrief {
            section: SECTION,
            partner: None,
            source: BriefSource::Ci {
                item: BriefItem { repository: REPO.repository, number: 1 },
                head: BriefCommit(HEAD),
            },
        },
    );
    let started = outputs(
        &mut d,
        Event::GatherPlanned {
            task: 9,
            section: SECTION,
            parts: 2,
            bytes: budget,
            ci_budget: budget,
            deadline: env().now.saturating_add(Duration::from_secs(30)),
        },
    );
    let [Request::BriefClient { event: skein_forge_client::Event::Read { owner, read, .. } }] = started.as_ref() else {
        panic!("one checks read: {started:?}")
    };
    assert_eq!(*read, Read::Checks { commit: HEAD });
    let owner = *owner;
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Checks(checks)), LIMITS.client.rows, env().now, &mut out));
    for _ in 0..LIMITS.client.rows.saturating_mul(2).saturating_add(1) {
        let Some(request) = out.pop() else { break };
        if let Request::BriefClient {
            event: skein_forge_client::Event::Read { read: Read::Job { attempt, max_bytes, .. }, .. },
        } = request
        {
            assert_eq!(max_bytes, job_bound, "the shipped five-check allowance reaches the provider");
            let tail = log.len().saturating_sub(usize::try_from(max_bytes).expect("u32"));
            assert!(brief::brief_answer(
                &mut d,
                owner,
                Ok(Answer::Job {
                    attempt,
                    step: match &run {
                        Some(run) => run.jobs.first().expect("job").step.clone(),
                        None => Some(Step { number: 2, name: STEP.into() }),
                    },
                    log: log[tail..].into(),
                    truncated: tail > 0,
                }),
                LIMITS.client.rows,
                env().now,
                &mut out
            ));
        } else if let Request::BriefClient { event: skein_forge_client::Event::Read { read: Read::Run { .. }, .. } } =
            request
        {
            let answer = match &run {
                Some(run) => Ok(Answer::Run(run.clone())),
                None => Err(skein_forge::api::Error::Missing),
            };
            assert!(brief::brief_answer(&mut d, owner, answer, LIMITS.client.rows, env().now, &mut out));
        } else if let Request::BriefSized { section: SECTION, size: Ok(size) } = request {
            assert!(size <= budget);
        } else {
            panic!("unexpected gather output: {request:?}");
        }
    }
    d
}

pub(super) fn take(d: &mut Domain) -> Box<[u8]> {
    d.take_brief(SECTION).expect("retained CI section")
}

#[test]
fn an_unrecorded_design_home_keeps_only_the_delivery_line() {
    const DESIGN_WRITER: u64 = 9;
    const HOME_PARTS: u32 = 1; // The Home section is gathered as one part.
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(
        &mut d,
        Event::PlanBrief {
            section: SECTION,
            source: BriefSource::Home {
                repository: REPO,
                design: true,
                dot_goal: DotGoal::Unrecorded,
                documents: None,
            },
            partner: None,
        },
    );
    outputs(
        &mut d,
        Event::GatherPlanned {
            task: DESIGN_WRITER,
            section: SECTION,
            parts: HOME_PARTS,
            bytes: LIMITS.brief_bytes,
            ci_budget: SHIPPED_CI,
            deadline: env().now.saturating_add(Duration::from_secs(30)),
        },
    );
    let home = d.take_brief(SECTION).expect("retained Home section");
    assert_eq!(home.as_ref(), b"deliver pushes the checkout's Markdown straight to the goal branch, merging its moved tip first; code goes through change.");
}

/// What a goal's design writer and its change are told of the goal's plan: where it lives, and for a change the
/// version it reads.
#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test builds its words and rows from owned text"
)]
fn a_goals_plan_lines_name_its_directory_and_the_commit_its_change_reads() {
    const DELIVERY: &str = "deliver pushes the checkout's Markdown straight to the goal branch, merging its moved tip first; code goes through change.";
    const SAVED: &str = "saved as you deliver and as each run ends, read by the goal's changes, and kept on the goal's record; they never land.";
    let plan = |dot_goal: DotGoal| {
        let documents = format!(
            "\nThe goal's plan is its documents, the directory documents in your workspace: Markdown files at its top level, at most 32, each at most 65,536 bytes and 262,144 in all, {SAVED}"
        );
        let goal = "\nThe goal's plan is .goal/ on the goal branch: Markdown files at its top level, delivered as design, left out of what lands and kept on the goal's record.".to_owned();
        let home = BriefSource::Home { repository: REPO, design: true, dot_goal, documents: Some(1) };
        (home, format!("{DELIVERY}{}", if dot_goal == DotGoal::Goal { goal } else { documents }))
    };
    let mut rows: Vec<(BriefSource, String)> =
        [DotGoal::Goal, DotGoal::Documents, DotGoal::Project, DotGoal::Unrecorded].into_iter().map(plan).collect();
    rows.push((
        BriefSource::Documents { directory: 1, from: DocumentsBrief::Goal(BriefCommit(HEAD)) },
        format!(
            "Your goal's documents, its plan, are the read-only directory documents in your workspace, at {} as the goal saved them when this run started; a correction reaches you as news.",
            String::from_utf8(commit_text(&HEAD)[..12].to_vec()).expect("hex digits")
        ),
    ));
    for (source, expected) in rows {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut d, Event::PlanBrief { section: SECTION, source: source.clone(), partner: None });
        outputs(
            &mut d,
            Event::GatherPlanned {
                task: 9,
                section: SECTION,
                parts: 1,
                bytes: LIMITS.brief_bytes,
                ci_budget: SHIPPED_CI,
                deadline: env().now.saturating_add(Duration::from_secs(30)),
            },
        );
        let line = d.take_brief(SECTION).expect("the retained line");
        assert_eq!(String::from_utf8_lossy(&line), expected, "{source:?}");
    }
}

#[test]
fn a_workflow_failure_reaches_the_repair_at_shipped_limits() {
    assert_eq!(RUNNER_LOG.len(), 553, "the runner's recorded bytes");
    let bytes = take(&mut gather(red_checks(), RUNNER_LOG, SHIPPED_CI));
    let words = text(&bytes);
    for expected in [
        "/ changes (pull_request)",
        "Description: Failing after 1s",
        "Link: /playground/widget/actions/runs/4/jobs/1",
        "Failed step: 2 Each pull request adds changes/<its number>.md",
        "Missing changes/1.md",
    ] {
        assert!(words.contains(expected), "{expected}: {words}");
    }
    assert!(!words.contains("cut]"));
    assert!(!words.contains("truncated"));
}

#[test]
fn a_long_log_is_cut_from_its_front_keeping_its_check() {
    let mut log = skein_lib::List::with_capacity(20_018);
    for _ in 0_u32..20_000 {
        log.push(b'x').expect("log room");
    }
    for byte in b"THE LAST LOG BYTES" {
        log.push(*byte).expect("log tail room");
    }
    let mut d = gather(red_checks(), log.as_slice(), SHIPPED_CI);
    let cut = outputs(&mut d, Event::CutBrief { section: SECTION, bytes: 512 });
    let [Request::BriefSized { size: Ok(size), .. }] = cut.as_ref() else { panic!("successful cut: {cut:?}") };
    assert!(*size <= 512);
    // Cutting again must use the same structured check, not a previous rendering.
    let cut = outputs(&mut d, Event::CutBrief { section: SECTION, bytes: 480 });
    let [Request::BriefSized { size: Ok(size), .. }] = cut.as_ref() else { panic!("successful cut: {cut:?}") };
    assert!(*size <= 480);
    let bytes = take(&mut d);
    let words = text(&bytes);
    assert!(words.contains("Failed check: / changes (pull_request)\nDescription: Failing after 1s\nLink: /playground/widget/actions/runs/4/jobs/1\nFailed step: 2 Each pull request adds changes/<its number>.md\nEnd of its log:\n[log bytes cut]\n"), "{words}");
    assert!(words.contains("THE LAST LOG BYTES\nRepair the failed check.\n"), "{words}");
    assert_eq!(words.matches("[log bytes cut]\n").count(), 1);
    assert!(!words.contains("omitted"));
}

#[test]
fn checks_past_the_budget_are_left_out_whole_and_counted() {
    let mut checks = skein_lib::List::with_capacity(8);
    for name in [b"check-0", b"check-1", b"check-2", b"check-3", b"check-4", b"check-5", b"check-6", b"check-7"] {
        checks
            .push(Status {
                at: env().now,
                context: name.as_slice().into(),
                check: Check::Failed,
                description: b"failed".as_slice().into(),
                url: b"/job".as_slice().into(),
                job: None,
            })
            .expect("eight checks");
    }
    let expected = b"Repair the failed check at change head c1fb3599fa12c976. Finish with the change: it becomes the pull request's new head.\nFailed check: check-0\nDescription: failed\nLink: /job\n[no pinned job log for this head]\nFailed check: check-1\nDescription: failed\nLink: /job\n[no pinned job log for this head]\n[6 failed checks omitted]\nRepair the failed check.\n";
    let budget = u32::try_from(expected.len()).expect("small budget");
    let checks = checks.into_boxed();
    let mut d = gather(checks.clone(), b"", SHIPPED_CI);
    outputs(&mut d, Event::CutBrief { section: SECTION, bytes: budget });
    assert_eq!(take(&mut d).as_ref(), expected);
    let mut short = gather(checks.clone(), b"", SHIPPED_CI);
    outputs(&mut short, Event::CutBrief { section: SECTION, bytes: budget.saturating_sub(1) });
    let bytes = take(&mut short);
    let words = text(&bytes);
    assert!(words.contains("Failed check: check-0\n"));
    assert!(!words.contains("Failed check: check-1\n"));
    assert!(words.contains("[7 failed checks omitted]\n"));
    let mut tiny = gather(checks.clone(), b"", SHIPPED_CI);
    let notice = b"[8 failed checks omitted]\n";
    outputs(&mut tiny, Event::CutBrief { section: SECTION, bytes: u32::try_from(notice.len()).expect("notice size") });
    assert_eq!(take(&mut tiny).as_ref(), notice);
    // The gather's initial allocation follows the same rule as a parent's cut.
    assert_eq!(take(&mut gather(checks, b"", budget)).as_ref(), expected);
}

#[test]
fn a_log_cut_keeps_utf8_and_marks_the_missing_prefix() {
    let mut ci = brief_ci::Section::new(BriefCommit(HEAD), 1, SHIPPED_CI);
    ci.push(
        b"Failed check: unicode\nEnd of its log:\n".as_slice().into(),
        "αβγδεζηθικλμνξοπρστυφχψω".as_bytes().into(),
        false,
    );
    // Both sides of every UTF-8 boundary, including budgets too small for a head.
    for budget in 0..256 {
        if let Some(bytes) = ci.render(budget) {
            assert!(bytes.len() <= usize::try_from(budget).expect("small budget"));
            let words = text(&bytes);
            if let Some((_, log)) = words.split_once("End of its log:\n") {
                let log = log.strip_suffix("\nRepair the failed check.\n").expect("log ending");
                if let Some(tail) = log.strip_prefix("[log bytes cut]\n") {
                    assert!("αβγδεζηθικλμνξοπρστυφχψω".ends_with(tail));
                } else {
                    assert_eq!(log, "αβγδεζηθικλμνξοπρστυφχψω");
                }
            }
        }
    }
}

#[test]
fn large_check_heads_take_room_from_logs_before_a_check_is_omitted() {
    let mut checks = skein_lib::List::with_capacity(3);
    for context in [b"one", b"two", b"tri"] {
        checks
            .push(Status {
                at: env().now,
                context: context.as_slice().into(),
                check: Check::Failed,
                description: Box::new([b'd'; 130]),
                url: b"/job".as_slice().into(),
                job: Some(JobAttempt { head: HEAD, run: 4, job: 6, attempt: 1 }),
            })
            .expect("three checks");
    }
    let bytes = take(&mut gather(checks.into_boxed(), &[b'x'; 8192], 1024));
    let words = text(&bytes);
    assert_eq!(words.matches("Failed check:").count(), 3);
    assert_eq!(words.matches("Failed step: 2 Each pull request adds changes/<its number>.md\n").count(), 3);
    assert!(!words.contains("omitted"), "all whole heads fit: {words}");
    assert!(words.contains("[log bytes cut]\n"), "only the log tails are reduced: {words}");
}

#[expect(clippy::disallowed_methods, reason = "the test reader validates the rendered section's UTF-8")]
fn text(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).expect("UTF-8 CI")
}

pub(super) fn planned_read(d: &mut Domain, source: BriefSource, budget: u32) -> Token {
    planned_read_partner(d, source, budget, None)
}

pub(super) fn planned_read_partner(d: &mut Domain, source: BriefSource, budget: u32, partner: Option<Token>) -> Token {
    outputs(d, Event::PlanBrief { section: SECTION, source, partner });
    let mut env = env();
    env.limits.brief_bytes = 4608;
    let mut out = Queue::uncapped();
    step(
        d,
        &env,
        Event::GatherPlanned {
            task: 9,
            section: SECTION,
            parts: 2,
            bytes: budget,
            ci_budget: SHIPPED_CI,
            deadline: env.now.saturating_add(Duration::from_secs(30)),
        },
        &mut out,
    );
    let Some(Request::BriefClient { event: skein_forge_client::Event::Read { owner, .. } }) = out.pop() else {
        panic!("one planned forge read: {out:?}")
    };
    owner
}

fn pending_pull_item(body: &[u8], state: change::State, head: [u8; 32]) -> (Domain, Token) {
    pending_pull_item_partner(body, state, head, None)
}

fn pending_pull_item_partner(
    body: &[u8],
    state: change::State,
    head: [u8; 32],
    partner: Option<Token>,
) -> (Domain, Token) {
    pending_pull_item_partner_source(body, state, head, partner, false)
}

fn pending_pull_item_partner_source(
    body: &[u8],
    state: change::State,
    head: [u8; 32],
    partner: Option<Token>,
    reviews: bool,
) -> (Domain, Token) {
    let mut config = configured()[0].clone();
    config.git = b"https://forge.example".as_slice().into();
    let mut d = setup_domain(&[config], false);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(head);
    row.change.clean = Box::new([head]);
    row.change.state = state;
    outputs(&mut d, Event::Change { row });
    if let Some(section) = partner {
        outputs(
            &mut d,
            Event::PlanBrief {
                section,
                source: if reviews {
                    BriefSource::Reviews {
                        item: BriefItem { repository: REPO.repository, number: 1 },
                        head: BriefCommit(head),
                    }
                } else {
                    BriefSource::Ci {
                        item: BriefItem { repository: REPO.repository, number: 1 },
                        head: BriefCommit(head),
                    }
                },
                partner: None,
            },
        );
    }
    let owner = planned_read_partner(
        &mut d,
        BriefSource::Pull { item: BriefItem { repository: REPO.repository, number: 1 }, head: BriefCommit(head) },
        4608,
        partner,
    );
    let item = skein_forge::api::Summary {
        labels: Box::default(),
        kind: skein_forge::api::Kind::Pull,
        author: 7,
        key: None,
        updated: env().now,
        number: 1,
        title: b"Small fix".as_slice().into(),
        body: body.into(),
        state: skein_forge::api::State::Open,
    };
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Item { item, comments: Box::default(), more: false }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    (d, owner)
}

fn pending_pull(body: &[u8], state: change::State) -> (Domain, Token) {
    pending_pull_partner(body, state, None)
}

fn pending_pull_partner(body: &[u8], state: change::State, partner: Option<Token>) -> (Domain, Token) {
    let (mut d, owner) = pending_pull_item_partner(body, state, HEAD, partner);
    let mut out = Queue::uncapped();
    let mut pull = fixtures::open_pull();
    pull.commit = HEAD;
    pull.base_commit = None;
    assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Pull(pull)), LIMITS.client.rows, env().now, &mut out));
    (d, owner)
}

#[test]
fn stale_files_pause_a_pull_section_and_wake_its_change_even_with_a_partner() {
    const PARTNER: Token = Token::new(100);
    for (state, partner) in [
        (change::State::Resolving { requested: true, base: fixtures::BASE }, None),
        (change::State::Repairing { requested: true, why: change::Repair::Ci }, Some(PARTNER)),
    ] {
        let (mut d, owner) = pending_pull_partner(b"Whole body", state, partner);
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Err(skein_forge::api::Error::Stale),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        assert_eq!(
            out.pop(),
            Some(Request::BriefReadRefused {
                section: SECTION,
                stage: "files",
                reason: "the change's head moved",
                heads: None,
                error: Some(skein_forge::api::Error::Stale),
            })
        );
        assert_eq!(
            out.pop(),
            Some(Request::BriefSized {
                section: SECTION,
                size: Err(BriefUnread {
                    fate: BriefFate::Capacity,
                    words: Box::from(b"the change's head moved".as_slice())
                }),
            })
        );
        assert!(out.is_empty());
        assert!(d.take_brief(SECTION).is_none(), "capacity never becomes words");
        outputs(&mut d, Event::CatchUp);

        assert!(ready(&mut d).contains(&Request::WakeProcedure { task: fixtures::CHANGE }));
    }
}

#[test]
fn stale_at_other_pull_stages_stays_permanent() {
    for compared in [false, true] {
        let state = change::State::Resolving { requested: true, base: fixtures::BASE };
        let (mut d, owner) =
            if compared { pending_pull(b"Whole body", state) } else { pending_pull_item(b"Whole body", state, HEAD) };
        let mut out = Queue::uncapped();
        if compared {
            assert!(brief::brief_answer(
                &mut d,
                owner,
                Ok(Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false }),
                LIMITS.client.rows,
                env().now,
                &mut out,
            ));
            out.clear();
        }
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Err(skein_forge::api::Error::Stale),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        assert!(out.pop().is_some());
        assert_eq!(
            out.pop(),
            Some(Request::BriefSized {
                section: SECTION,
                size: Err(BriefUnread {
                    fate: BriefFate::Permanent,
                    words: Box::from(b"the forge refused this read".as_slice())
                }),
            })
        );
        assert!(out.is_empty());
        assert!(d.procedure_wakes.is_empty());
    }
}

#[test]
fn a_pull_section_reads_its_own_tasks_moved_head() {
    let pinned = [1; 32];
    let head = [99; 32];
    for (writer, state, before, after) in [
        (
            Writer::Run { task: 9, attempt: 3 },
            change::State::Gating { head: pinned, asked: Box::new([]) },
            fixtures::BASE,
            head,
        ),
        (
            Writer::Lost { task: 9, attempt: 1 },
            change::State::Resolving { requested: true, base: fixtures::BASE },
            head,
            fixtures::BASE,
        ),
        (
            Writer::Run { task: 9, attempt: 2 },
            change::State::Repairing { requested: true, why: change::Repair::Semantic },
            pinned,
            head,
        ),
    ] {
        let (mut d, owner) = pending_pull_item(b"Whole body", state, pinned);
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Hold(Hold {
                    name: run_branch(b"51"),
                    task: fixtures::CHANGE,
                    writer: Some(writer),
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: DotGoal::Unrecorded,
                    design_writers: Box::new([]),
                    drift: None,
                }),
            },
        );
        let mut pull = fixtures::open_pull();
        pull.commit = head;
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Pull(pull)), LIMITS.client.rows, env().now, &mut out));
        assert_eq!(
            out.pop(),
            Some(Request::BriefClient {
                event: skein_forge_client::Event::Read {
                    owner,
                    repository: REPO,
                    read: Read::PullFiles { number: 1, head, page: 1, skip: 0, sides: true },
                }
            }),
            "{writer:?}"
        );
        assert!(out.is_empty());
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::PullFiles { head, files: Box::new([]), more: false, cut: false }),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        assert_eq!(
            out.pop(),
            Some(Request::BriefClient {
                event: skein_forge_client::Event::Read {
                    owner,
                    repository: REPO,
                    read: Read::Compare { before, after },
                }
            })
        );
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::Compare { base: None, before, after, files: Box::new([]), ahead: 0, behind: 0, changed: 0 }),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        let bytes = take(&mut d);
        let words = text(&bytes);
        let notice = "[the pull's head is 636363636363, past the change's recorded 010101010101: an earlier attempt of this task pushed it, and this section reads at 636363636363]\n";
        assert!(words.contains(notice), "{words}");
        assert!(
            words.find(notice).expect("notice") < words.find("Title:").expect("content"),
            "the notice follows the identity, before content: {words}"
        );
        assert_eq!(d.hold(&run_branch(b"51")).expect("hold").writer, Some(writer));
        assert_eq!(d.change(fixtures::CHANGE).expect("change").change.last_head, Some(pinned));
    }
}

#[test]
fn another_writers_pull_head_pauses_the_brief_and_wakes_the_change() {
    for (writer, state, fate) in [
        (None, change::State::Resolving { requested: true, base: fixtures::BASE }, BriefFate::Transient),
        (
            Some(Writer::Run { task: 8, attempt: 2 }),
            change::State::Resolving { requested: true, base: fixtures::BASE },
            BriefFate::Transient,
        ),
        (
            Some(Writer::Lost { task: 8, attempt: 1 }),
            change::State::Resolving { requested: true, base: fixtures::BASE },
            BriefFate::Transient,
        ),
        (
            Some(Writer::Entry(17)),
            change::State::Resolving { requested: true, base: fixtures::BASE },
            BriefFate::Transient,
        ),
        (None, change::State::Gating { head: [1; 32], asked: Box::new([]) }, BriefFate::Capacity),
        (
            Some(Writer::Run { task: 8, attempt: 2 }),
            change::State::Repairing { requested: true, why: change::Repair::Ci },
            BriefFate::Capacity,
        ),
    ] {
        let (mut d, owner) = pending_pull_item(b"Whole body", state, [1; 32]);
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Hold(Hold {
                    name: run_branch(b"51"),
                    task: fixtures::CHANGE,
                    writer,
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: DotGoal::Unrecorded,
                    design_writers: Box::new([]),
                    drift: None,
                }),
            },
        );
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        let mut pull = fixtures::open_pull();
        pull.commit = [99; 32];
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Pull(pull)), LIMITS.client.rows, env().now, &mut out));
        assert_eq!(
            out.pop(),
            Some(Request::BriefReadRefused {
                section: SECTION,
                stage: "pull",
                reason: "the change's head moved",
                heads: Some(([1; 32], [99; 32])),
                error: None,
            })
        );
        assert_eq!(
            out.pop(),
            Some(Request::BriefSized {
                section: SECTION,
                size: Err(BriefUnread { fate, words: Box::from(b"the change's head moved".as_slice()) })
            })
        );
        assert!(out.is_empty());
        outputs(&mut d, Event::CatchUp);

        let resumed = ready(&mut d);
        assert!(resumed.contains(&Request::WakeProcedure { task: fixtures::CHANGE }), "{writer:?}: {resumed:?}");
    }
}

#[test]
fn a_review_brief_reads_on_at_the_cut_page_and_skip() {
    let (mut d, owner) = pending_pull(b"Whole body", change::State::Gating { head: HEAD, asked: Box::new([]) });
    for (path, cut, page, skip) in [(b"a", true, 1, 1), (b"b", true, 1, 2), (b"c", false, 2, 0)] {
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::PullFiles {
                head: HEAD,
                files: Box::new([skein_forge::api::File {
                    path: Box::from(path.as_slice()),
                    before: None,
                    after: None
                }]),
                more: true,
                cut,
            }),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        assert_eq!(
            out.pop(),
            Some(Request::BriefClient {
                event: skein_forge_client::Event::Read {
                    owner,
                    repository: REPO,
                    read: Read::PullFiles { number: 1, head: HEAD, page, skip, sides: true },
                }
            })
        );
    }
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let text = take(&mut d);
    for path in [b"File: a", b"File: b", b"File: c"] {
        assert!(skein_lib::bytes::find(&text, path).is_some());
    }
}

#[test]
fn a_late_brief_answer_for_completed_work_is_dropped() {
    for compared in [false, true] {
        let (mut d, owner) =
            pending_pull(b"Whole body", change::State::Resolving { requested: true, base: fixtures::BASE });
        let files = Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false };
        if compared {
            assert!(brief::brief_answer(
                &mut d,
                owner,
                Ok(files.clone()),
                LIMITS.client.rows,
                env().now,
                &mut Queue::uncapped()
            ));
        }
        let row = d.changes.get_mut(&fixtures::CHANGE).expect("live change");
        row.change.state = change::State::Landed { since: env().wall, merge: fixtures::BASE };
        let answer = if compared {
            Answer::Compare {
                base: None,
                before: HEAD,
                after: fixtures::BASE,
                files: Box::new([]),
                ahead: 0,
                behind: 1,
                changed: 0,
            }
        } else {
            files
        };
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(&mut d, owner, Ok(answer), LIMITS.client.rows, env().now, &mut out));
        assert!(out.is_empty(), "a completed change drops the late answer: {out:?}");
        assert!(d.brief_fetches.is_empty());
        assert!(d.brief_pending.is_empty());
        assert!(d.take_brief(SECTION).is_none());
    }
}

#[test]
fn a_planned_brief_does_not_start_after_its_change_completes() {
    let item = BriefItem { repository: REPO.repository, number: 1 };
    for source in [
        BriefSource::Pull { item, head: BriefCommit(HEAD) },
        BriefSource::Ci { item, head: BriefCommit(HEAD) },
        BriefSource::Reviews { item, head: BriefCommit(HEAD) },
        request_source(),
    ] {
        let mut d = request_domain();
        outputs(&mut d, Event::PlanBrief { section: SECTION, source, partner: None });
        d.changes.get_mut(&fixtures::CHANGE).expect("live change").change.state = change::State::Ended;
        let out = outputs(
            &mut d,
            Event::GatherPlanned {
                task: 9,
                section: SECTION,
                parts: 2,
                bytes: 2048,
                ci_budget: 2048,
                deadline: env().now.saturating_add(Duration::from_secs(30)),
            },
        );
        assert!(out.is_empty(), "completed work starts no brief read: {out:?}");
        assert!(d.brief_pending.is_empty());
        assert!(d.brief_fetches.is_empty());
    }
}

#[test]
fn a_completed_change_does_not_retry_a_busy_brief() {
    let (mut d, owner) =
        pending_pull(b"Whole body", change::State::Resolving { requested: true, base: fixtures::BASE });
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Busy),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    d.changes.get_mut(&fixtures::CHANGE).expect("live change").change.state = change::State::Ended;
    d.reclaim();
    brief::retry(&mut d, &mut out);
    assert!(out.is_empty(), "a completed change never retries admission: {out:?}");
    assert!(d.brief_fetches.is_empty());
}

fn pull_section(body: &[u8]) -> Box<[u8]> {
    let (mut d, owner) = pending_pull(
        body,
        temper_engine_domain_forge_change::State::Repairing {
            requested: true,
            why: temper_engine_domain_forge_change::Repair::Ci,
        },
    );
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::PullFiles { head: HEAD, files: Box::default(), more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    take(&mut d)
}

fn resolution_section(files: Box<[skein_forge::api::File]>) -> Box<[u8]> {
    let (mut d, owner) = pending_pull(
        b"Whole body",
        temper_engine_domain_forge_change::State::Resolving { requested: true, base: fixtures::BASE },
    );
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::PullFiles { head: HEAD, files, more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    assert_eq!(
        out.pop(),
        Some(Request::BriefClient {
            event: skein_forge_client::Event::Read {
                owner,
                repository: REPO,
                read: Read::Compare { before: HEAD, after: fixtures::BASE },
            },
        })
    );
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Compare {
            base: None,
            before: HEAD,
            after: fixtures::BASE,
            files: Box::default(),
            ahead: 0,
            behind: 1,
            changed: 0
        }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    take(&mut d)
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the table formats literal expected file contents")]
fn a_resolutions_files_are_carried_whole_or_named() {
    use skein_forge::api::File;
    type Row = (&'static str, Box<[File]>, Box<str>);
    let a =
        File { path: b"a".as_slice().into(), before: Some(Box::new([b'x'; 100])), after: Some(Box::new([b'y'; 120])) };
    let b = File { path: b"b".as_slice().into(), before: None, after: Some(Box::new([b'z'; 50])) };
    let codec = File {
        path: b"codec".as_slice().into(),
        before: Some(Box::new([b'p'; 3000])),
        after: Some(Box::new([b'q'; 3000])),
    };
    let whole_a = format!("File: a\nBefore:\n{}\nAfter:\n{}\n", "x".repeat(100), "y".repeat(120));
    let whole_b = format!("File: b\nBefore:\n\nAfter:\n{}\n", "z".repeat(50));
    let named = "File: codec\n[not carried, past the brief's room: 3000 bytes before, 3000 bytes after; read it in your checkout]\n";
    let rows: [Row; 4] = [
        ("small_files_whole", Box::new([a.clone(), b]), format!("{whole_a}{whole_b}").into()),
        ("a_large_file_named", Box::new([codec.clone()]), named.into()),
        ("named_then_whole", Box::new([codec, a]), format!("{named}{whole_a}").into()),
        ("an_added_large_file", Box::new([File { path: b"codec".as_slice().into(), before: None, after: Some(Box::new([b'q'; 6000])) }]),
            "File: codec\n[not carried, past the brief's room: absent before, 6000 bytes after; read it in your checkout]\n".into()),
    ];
    let mut failed = skein_lib::List::with_capacity(4);
    for (name, files, expected) in rows {
        let bytes = resolution_section(files);
        let opening =
            format!("Resolve the conflict from change head {}\nTitle: Small fix\n", text(&commit_text(&HEAD)));
        assert!(text(&bytes).contains(&opening), "{name}: the section opens on the head it resolves");
        let section = text(&bytes).split_once("Files and diff:\n").expect("files heading").1;
        let contents = match section.split_once("What landed in the base: 0 commits\n") {
            Some((files, _)) => Some(files),
            None => None,
        };
        if contents != Some(expected.as_ref()) {
            failed.push(name).expect("at most one failure per row");
        }
    }
    assert!(failed.is_empty(), "files must be whole or named; failed rows: {:?}", failed.as_slice());
}

/// The pull reader is exercised with its pinned head and real mode selection.
fn non_text_pull_section(state: change::State, head: [u8; 32], files: Box<[skein_forge::api::File]>) -> Box<[u8]> {
    let (mut d, owner) = pending_pull_item(b"Whole body", state, head);
    let mut pull = fixtures::open_pull();
    pull.commit = head;
    pull.base_commit = Some(fixtures::BASE);
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Pull(pull)), LIMITS.client.rows, env().now, &mut out));
    out.clear();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::PullFiles { head, files, more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let Some(Request::BriefClient {
        event: skein_forge_client::Event::Read { read: Read::Compare { before, after }, .. },
    }) = out.pop()
    else {
        panic!("pull compares: {out:?}")
    };
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Compare { base: None, before, after, files: Box::new([]), ahead: 0, behind: 1, changed: 0 }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    take(&mut d)
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the table formats literal expected file contents")]
fn a_resolutions_non_text_files_are_named_by_both_blob_ids() {
    use skein_forge::api::File;
    type Row = (&'static str, Option<&'static [u8]>, Option<&'static [u8]>, &'static str);
    let rows: [Row; 8] = [
        ("added", None, Some(b"\xff\xfe\0\x01"), "absent before, blob addec90a42e64feca765d123e18e4603ed982925 after"),
        (
            "replaced",
            Some(b"hello\n"),
            Some(b"\xff\xfe\0\x01"),
            "blob ce013625030ba8dba906f756967f9e9ca394464a before, blob addec90a42e64feca765d123e18e4603ed982925 after",
        ),
        ("nul", None, Some(b"a\0b"), "absent before, blob 20b5be91886d0b6f26dc98a225c0dac05fe2c86e after"),
        (
            "empty_before",
            Some(b""),
            Some(b"\xff\xfe\0\x01"),
            "blob e69de29bb2d1d6434b8b29ae775ad8c2e48c5391 before, blob addec90a42e64feca765d123e18e4603ed982925 after",
        ),
        (
            "empty_after",
            Some(b"\xff\xfe\0\x01"),
            Some(b""),
            "blob addec90a42e64feca765d123e18e4603ed982925 before, blob e69de29bb2d1d6434b8b29ae775ad8c2e48c5391 after",
        ),
        (
            "removed",
            Some(b"\xff\xfe\0\x01"),
            None,
            "blob addec90a42e64feca765d123e18e4603ed982925 before, absent after",
        ),
        (
            "before_nul",
            Some(b"a\0b"),
            Some(b"hello\n"),
            "blob 20b5be91886d0b6f26dc98a225c0dac05fe2c86e before, blob ce013625030ba8dba906f756967f9e9ca394464a after",
        ),
        ("past_room", None, Some(&[0; 6000]), "absent before, blob 71bc1246781ceca0fde1d7d10d7ad2af594d67a2 after"),
    ];
    for (name, before, after, expected) in rows {
        let before = match before {
            Some(bytes) => Some(bytes.into()),
            None => None,
        };
        let after = match after {
            Some(bytes) => Some(bytes.into()),
            None => None,
        };
        let file = File { path: b"store/log-1".as_slice().into(), before, after };
        // A named file takes only its own lines' room, leaving the text after it whole.
        let bytes = resolution_section(Box::new([
            File { path: b"a".as_slice().into(), before: None, after: Some(b"first\n".as_slice().into()) },
            file,
            File {
                path: b"z".as_slice().into(),
                before: Some(b"old\n".as_slice().into()),
                after: Some(b"last\n".as_slice().into()),
            },
        ]));
        let words = text(&bytes);
        let files = words
            .split_once("Files and diff:\n")
            .expect("files")
            .1
            .split_once("What landed in the base:")
            .expect("comparison")
            .0;
        let expected = format!(
            "File: a\nBefore:\n\nAfter:\nfirst\n\nFile: store/log-1\n[not carried, not text: {expected}; read it from the repository]\nFile: z\nBefore:\nold\n\nAfter:\nlast\n\n"
        );
        assert_eq!(files, expected, "{name}");
    }
}

#[test]
fn reviews_and_repairs_name_non_text_files_as_resolutions_do() {
    for state in [
        change::State::Gating { head: HEAD, asked: Box::new([]) },
        change::State::Repairing { requested: true, why: change::Repair::Semantic },
    ] {
        let bytes = non_text_pull_section(
            state,
            HEAD,
            Box::new([skein_forge::api::File {
                path: b"store/log-1".as_slice().into(),
                before: None,
                after: Some(b"\xff\xfe\0\x01".as_slice().into()),
            }]),
        );
        let files = text(&bytes).split_once("Files and diff:\n").expect("files").1;
        let files = match files.split_once("Against base:\n") {
            Some((files, _)) => files,
            None => files.split_once("What landed in the base:").expect("repair comparison").0,
        };
        assert_eq!(
            files,
            "File: store/log-1\n[not carried, not text: absent before, blob addec90a42e64feca765d123e18e4603ed982925 after; read it from the repository]\n"
        );
    }
}

#[test]
fn a_sha256_pinned_head_names_both_sides_with_sha256_blob_ids() {
    let bytes = non_text_pull_section(
        change::State::Resolving { requested: true, base: fixtures::BASE },
        [7; 32],
        Box::new([skein_forge::api::File {
            path: b"store/log-1".as_slice().into(),
            before: Some(Box::new([])),
            after: Some(b"\xff\xfe\0\x01".as_slice().into()),
        }]),
    );
    assert!(text(&bytes).contains("File: store/log-1\n[not carried, not text: blob 473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813 before, blob da7a3abdb5be5318ce09ac2b9918c3960105c1f74a095cbdb205c47e5b67c274 after; read it from the repository]\n"));
}

#[test]
fn a_repairs_pull_section_names_its_pull_request_before_its_contents() {
    let bytes = pull_section(b"Whole body");
    let words = text(&bytes);
    assert!(words.starts_with("Pull request: #1\nBranch: temper/51\nBase: main\nHead: c1fb3599fa12c9766f9cc162844416e87a929182\nAddress: https://forge.example/org/repo/pulls/1\n"), "{words}");
    assert!(words.contains("Title: Small fix\nBody: Whole body\n"));
}

fn remarks_section(remarks: &[u8]) -> Box<[u8]> {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.gate_remarks = Box::new([GateRemark { number: 1, head: HEAD, words: remarks.into() }]);
    outputs(&mut d, Event::Change { row });
    let owner = planned_read(
        &mut d,
        BriefSource::Reviews { item: BriefItem { repository: REPO.repository, number: 1 }, head: BriefCommit(HEAD) },
        4608,
    );
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Reviews { reviews: Box::default(), more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut Queue::uncapped()
    ));
    take(&mut d)
}

const REVIEWED: [u8; 32] = [7; 32];

fn request_source() -> BriefSource {
    BriefSource::Request {
        item: BriefItem { repository: REPO.repository, number: 1 },
        head: BriefCommit(HEAD),
        reviewed: BriefCommit(REVIEWED),
    }
}

fn request_domain() -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.gate_remarks = Box::new([GateRemark { number: 1, head: HEAD, words: b"not this gate".as_slice().into() }]);
    outputs(&mut d, Event::Change { row });
    d
}

fn request_review(id: u64, commit: [u8; 32], body: &[u8]) -> skein_forge::api::Review {
    skein_forge::api::Review {
        id,
        provenance: skein_forge::api::Provenance::Original,
        revision: 1,
        author: 42,
        verdict: skein_forge::api::Verdict::RequestChanges,
        commit,
        key: None,
        body: body.into(),
        at: env().now,
        official: false,
    }
}

#[test]
fn a_requests_section_quotes_only_the_reviewed_heads_body_and_line_remark() {
    let mut d = request_domain();
    let owner = planned_read(&mut d, request_source(), 4608);
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Reviews {
            reviews: Box::new([
                request_review(11, REVIEWED, b"Please retain the blank line."),
                request_review(12, HEAD, b"Other head's review"),
            ]),
            more: false,
            cut: false
        }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let Some(Request::BriefClient {
        event: skein_forge_client::Event::Read { owner: call, read: Read::Remarks { review: 11, .. }, .. },
    }) = out.pop()
    else {
        panic!("read the kept review's remarks: {out:?}")
    };
    assert_eq!(call, owner);
    assert!(out.is_empty());
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Remarks {
            remarks: Box::new([skein_forge::api::Remark {
                id: 21,
                author: 42,
                path: b"src/lib.rs".as_slice().into(),
                line: 9,
                body: b"Keep both appended lines.".as_slice().into(),
            }]),
            more: false,
            cut: false
        }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let bytes = take(&mut d);
    assert_eq!(
        bytes.as_ref(),
        b"Review: Please retain the blank line.\nRemark at src/lib.rs:9 Keep both appended lines.\n"
    );
}

#[test]
fn a_request_without_remarks_ends_with_an_explicit_marker() {
    for reviews in [
        [].as_slice(),
        [request_review(12, HEAD, b"Other head's review")].as_slice(),
        [request_review(11, REVIEWED, b"")].as_slice(),
    ] {
        let mut d = request_domain();
        let owner = planned_read(&mut d, request_source(), 4608);
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::Reviews { reviews: reviews.into(), more: false, cut: false }),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        if let Some(Request::BriefClient {
            event: skein_forge_client::Event::Read { read: Read::Remarks { review: 11, .. }, .. },
        }) = out.pop()
        {
            assert!(brief::brief_answer(
                &mut d,
                owner,
                Ok(Answer::Remarks { remarks: Box::new([]), more: false, cut: false }),
                LIMITS.client.rows,
                env().now,
                &mut out
            ));
        }
        let bytes = take(&mut d);
        assert!(bytes.ends_with(b"[the request for changes gave no remarks]\n"), "{}", text(&bytes));
        assert!(!text(&bytes).contains("Gate remarks:"));
        assert!(bytes.len() <= 4608);
    }
}

#[test]
fn a_requests_section_refuses_a_moved_change_head() {
    let mut d = request_domain();
    let source = BriefSource::Request {
        item: BriefItem { repository: REPO.repository, number: 1 },
        head: BriefCommit([8; 32]),
        reviewed: BriefCommit(REVIEWED),
    };
    outputs(&mut d, Event::PlanBrief { section: SECTION, source, partner: None });
    let out = outputs(
        &mut d,
        Event::GatherPlanned {
            task: 9,
            section: SECTION,
            parts: 2,
            bytes: 512,
            ci_budget: SHIPPED_CI,
            deadline: env().now.saturating_add(Duration::from_secs(30)),
        },
    );
    let [
        Request::BriefReadRefused {
            section: SECTION,
            stage: "reviews",
            reason: "the change's head moved",
            heads: Some((pinned, head)),
            error: None,
        },
        Request::BriefSized { section: SECTION, size: Err(why) },
    ] = out.as_ref()
    else {
        panic!("moved: {out:?}")
    };
    assert_eq!(*pinned, [8; 32]);
    assert_eq!(*head, HEAD);
    assert_eq!(d.procedure_wakes.get(&fixtures::CHANGE), Some(&true));
    assert_eq!(why.fate, BriefFate::Capacity);
    assert_eq!(why.words.as_ref(), b"the change's head moved");
}

#[test]
fn four_thousand_bytes_of_gate_remarks_reach_the_repair_whole() {
    let remarks = [b'r'; 4000];
    let bytes = remarks_section(&remarks);
    let body = bytes.strip_prefix(b"Gate remarks: ").expect("remarks heading");
    assert_eq!(body.strip_suffix(b"\n"), Some(remarks.as_slice()));
}

#[test]
fn five_thousand_bytes_of_gate_remarks_keep_their_prefix_and_mark_the_cut() {
    let remarks = [b'r'; 5000];
    let bytes = remarks_section(&remarks);
    let words = text(&bytes);
    let (kept, marker) = words.rsplit_once("\n[").expect("marked cut");
    assert!(remarks.starts_with(kept.strip_prefix("Gate remarks: ").expect("remarks heading").as_bytes()));
    let count = skein_lib::Decimal::of(
        u64::try_from(b"Gate remarks: ".len() + remarks.len() + 1 - kept.len()).expect("cut bytes"),
    );
    assert_eq!(marker.strip_suffix(" bytes cut]\n").expect("cut marker").as_bytes(), count.as_bytes());
    assert!(bytes.len() <= 4608);
}

#[test]
fn a_maximal_task_pull_and_remarks_fit_the_assembled_brief() {
    let task = [b't'; 4608];
    let pull = pull_section(&[b'p'; 5000]);
    let remarks = remarks_section(&[b'r'; 5000]);
    assert!(text(&pull).contains("Title: Small fix\nBody: "));
    assert!(pull.ends_with(b" bytes cut]\n"));
    assert!(remarks.ends_with(b" bytes cut]\n"));
    assert!(task.len() + pull.len() + remarks.len() + 768 <= 14_592);
}

fn landing_repair(why: change::Repair) -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = change::State::Repairing { requested: true, why };
    outputs(&mut d, Event::Change { row });
    d
}

fn landing_ci() -> BriefSource {
    BriefSource::Ci { item: BriefItem { repository: REPO.repository, number: 1 }, head: BriefCommit(HEAD) }
}

fn gather_landing_ci(d: &mut Domain, partner: Option<Token>) -> Box<[Request]> {
    outputs(d, Event::PlanBrief { section: SECTION, source: landing_ci(), partner });
    outputs(
        d,
        Event::GatherPlanned {
            task: 9,
            section: SECTION,
            parts: 2,
            bytes: SHIPPED_CI,
            ci_budget: SHIPPED_CI,
            deadline: env().now.saturating_add(Duration::from_secs(30)),
        },
    )
}

fn kept_landing_failure(d: &mut Domain) {
    kept_landing_failure_of(d, br#"{"failure":"kept round's failed step and log\n"}"#);
}

fn kept_landing_failure_of(d: &mut Domain, failure: &[u8]) {
    use temper_engine_domain_forge_landing as policy;
    let mut round = policy::Round::new(b"temper/1/l61".as_slice().into());
    round.failure = failure.into();
    let row = LandingRow {
        direct: false,
        push: None,
        formed: None,
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        step_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: policy::Landing {
            last_left: None,
            searched: None,
            round,
            task: 61,
            project: 5,
            phase: policy::Phase::Cancelled,
            preparation: 1,
            stale_proofs: 0,
            last_prepare: None,
            branch: b"main".as_slice().into(),
            members: Box::new([policy::Member {
                round: None,
                unit: 0,
                branch: b"temper/1/l61".as_slice().into(),
                combined: None,
                settled: None,
                recorded: false,
                told: false,
                judging: false,
                leave_told: false,
                left: Some(policy::Leave::Failed { gate: 0, run: 7 }),
                change: fixtures::CHANGE,
                repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
                pull: Some(1),
                head: Some(HEAD),
                base: Some(fixtures::BASE),
                candidate: Some([7; 32]),
                gates: Box::new([]),
                asked: None,
                landed: None,
            }]),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    };
    assert!(d.landing.remember(row).is_none());
}

fn kept_candidate_failure(d: &mut Domain) {
    use temper_engine_domain_forge_landing as policy;
    assert!(d.project_landing(
        5,
        change::Way::Turn,
        Box::new([RepositoryGates {
            repository: REPO,
            tiers: Box::new([]),
            gates: Box::new([policy::Gate {
                name: b"gate".as_slice().into(),
                workflow: b"gate.yml".as_slice().into(),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: None,
            }]),
        }]),
        policy::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_millis(7_200_000),
        },
    ));
    outputs(
        d,
        Event::Restore {
            record: Stored::Receipt {
                key: ReceiptKey {
                    project: 5,
                    repository: REPO,
                    check: crate::Check::Gate(b"gate".as_slice().into()),
                    key: [7; 32],
                },
                receipt: Receipt {
                    report: ReceiptReport::Unset,
                    base: None,
                    jobs: Box::new([]),
                    logs: b"receipt's failed step and log\n".as_slice().into(),
                    failures: None,
                    passed: false,
                    run: ReceiptRun { id: 7, number: 7, url: b"/actions/runs/7".as_slice().into() },
                    candidate: [7; 32],
                    ended: env().wall,
                },
            },
        },
    );
}

fn assert_gathered_landing(d: &mut Domain, out: &[Request], words: &[u8]) {
    assert_eq!(out, &[Request::BriefSized { section: SECTION, size: Ok(u32::try_from(words.len()).unwrap()) }]);
    assert_eq!(take(d).as_ref(), words);
    assert!(!d.brief_pending.contains_key(&SECTION));
    assert!(d.brief_fetches.is_empty());
    assert!(d.document_fetches.is_empty());
}

#[test]
fn a_landing_repair_reads_the_kept_round_failure_at_gather() {
    let mut d = landing_repair(change::Repair::Landing { gate: 0 });
    kept_landing_failure(&mut d);
    let out = gather_landing_ci(&mut d, None);
    assert_gathered_landing(&mut d, &out, b"kept round's failed step and log\n");
}

/// A gate's step prints its failure last: a cut keeps the failure's opening and its log's end.
#[test]
fn a_long_landing_failure_keeps_its_opening_and_its_logs_end() {
    let mut d = landing_repair(change::Repair::Landing { gate: 0 });
    let progress = [br"Compiling a package\n".as_slice(); 400];
    let failure = skein_lib::bytes::concat(&[
        br#"{"failure":"Gate: gate\nFailed test: gate build\n\nFailed job: gate\n"#,
        &skein_lib::bytes::concat(&progress),
        br#"error: could not compile\n"}"#,
    ]);
    kept_landing_failure_of(&mut d, &failure);
    gather_landing_ci(&mut d, None);
    let words = take(&mut d);
    assert!(words.len() <= usize::try_from(SHIPPED_CI).unwrap());
    assert!(words.starts_with(b"Gate: gate\nFailed test: gate build\n\n["));
    assert!(words.ends_with(b"Compiling a package\nerror: could not compile\n"));
}

#[test]
fn keep_ends_returns_words_that_fit_whole() {
    assert_eq!(brief::keep_ends(b"Gate: gate\n\nlog\n", 16).as_deref(), Some(b"Gate: gate\n\nlog\n".as_slice()));
}

#[test]
fn keep_ends_counts_the_bytes_it_cuts_between_the_opening_and_the_end() {
    let words = b"Gate: gate\n\n0123456789abcdefghijklmnopqrstuvwxyz last\n";
    let kept = brief::keep_ends(words, 40).unwrap();
    assert_eq!(kept.as_ref(), b"Gate: gate\n\n[30 bytes cut]\ntuvwxyz last\n".as_slice());
}

#[test]
fn keep_ends_spends_at_most_half_the_room_on_the_opening() {
    let words = b"a long opening line\n\nthe log's end\n";
    let kept = brief::keep_ends(words, 30).unwrap();
    assert_eq!(kept.as_ref(), b"a long \n[21 bytes cut]\n's end\n".as_slice());
}

#[test]
fn keep_ends_leaves_a_room_smaller_than_its_marker_to_the_plain_cut() {
    assert_eq!(brief::keep_ends(b"Gate: gate\n\nlog\n", 8), None);
}

#[test]
fn a_candidate_repair_reads_its_receipt_after_the_landing_retires() {
    let mut d = landing_repair(change::Repair::LandingAt { gate: 0, candidate: [7; 32], settled: None, below: None });
    kept_candidate_failure(&mut d);
    assert!(d.landing.rows.is_empty());
    let key = d.landing.receipts.iter().next().expect("failed receipt").0.clone();
    d.landing.receipts.get_mut(&key).expect("failed receipt").run.url = Box::new([]);
    let out = gather_landing_ci(&mut d, None);
    let expected = skein_lib::bytes::concat(&[
        b"Gate: gate\nGate run: 7 at ",
        &commit_text(&[7; 32]),
        b", base unknown\nFailed tests: not known (the gate names no report)\n\nreceipt's failed step and log\n",
    ]);
    assert_gathered_landing(&mut d, &out, &expected);
}

#[test]
fn rebuilding_a_repair_after_a_settings_change_keeps_the_receipts_labels() {
    use temper_engine_domain_forge_landing as policy;
    let why = change::Repair::LandingAt { gate: 0, candidate: [7; 32], settled: None, below: None };
    let mut d = landing_repair(why.clone());
    kept_candidate_failure(&mut d);
    let key = d.landing.receipts.iter().next().unwrap().0.clone();
    let report = GateReport {
        artifact: b"report".as_slice().into(),
        format: policy::Format::Lines,
        fuzzy: Some(b"slow::".as_slice().into()),
        matched: Some(b"slow".as_slice().into()),
        rest: Some(b"quick".as_slice().into()),
    };
    let gate = &mut d.landing.projects.get_mut(&5).unwrap().1[0].gates[0];
    gate.report = Some(report.clone());
    let definition = policy::definition(gate);
    d.landing.receipts.get_mut(&key).unwrap().report = ReceiptReport::Tests(ReceiptTests {
        tests: Box::new([
            ReceiptTest { key: b"test binary slow::a".as_slice().into(), matched: true },
            ReceiptTest { key: b"test binary b".as_slice().into(), matched: false },
        ]),
        matched: report.matched,
        rest: report.rest,
    });
    let gate = &mut d.landing.projects.get_mut(&5).unwrap().1[0].gates[0];
    gate.report = Some(GateReport {
        fuzzy: Some(b"x::".as_slice().into()),
        matched: Some(b"long".as_slice().into()),
        rest: Some(b"light".as_slice().into()),
        ..report
    });
    assert_eq!(policy::definition(gate), definition);
    for _ in 0..2_u32 {
        let failure = d.landing_failure(fixtures::CHANGE, &why).expect("pinned failure");
        let words = change_words::repair_words(d.change(fixtures::CHANGE).unwrap(), &why, Some(&failure), &[], 4096)
            .expect("repair words");
        assert!(
            skein_lib::bytes::find(
                &words,
                b"\nFailed test: test binary slow::a (slow)\nFailed test: test binary b (quick)"
            )
            .is_some()
        );
    }
}

#[test]
fn landing_repairs_without_their_failure_answer_at_gather() {
    const PULL: Token = Token::new(100);
    const REASON: &[u8] = b"the landing no longer keeps its failure";
    const MARKER: &[u8] = b"[the failed checks could not be read: the landing no longer keeps its failure]\n";
    for (why, keep_receipt, remove_repository) in [
        (change::Repair::Landing { gate: 0 }, false, false),
        (change::Repair::Landing { gate: 0 }, true, false),
        (change::Repair::LandingAt { gate: 0, candidate: [7; 32], settled: None, below: None }, false, false),
        (change::Repair::LandingAt { gate: 1, candidate: [7; 32], settled: None, below: None }, true, false),
        (change::Repair::LandingAt { gate: 0, candidate: [7; 32], settled: None, below: None }, true, true),
    ] {
        for partner in [None, Some(PULL)] {
            let mut d = landing_repair(why.clone());
            kept_candidate_failure(&mut d);
            if !keep_receipt {
                d.landing.receipts = skein_lib::Map::with_capacity(LIMITS.receipts_per_gate);
            }
            if remove_repository {
                d.repositories.remove(&REPO).expect("adopted repository");
            }
            if partner.is_some() {
                outputs(
                    &mut d,
                    Event::PlanBrief {
                        section: PULL,
                        partner: None,
                        source: BriefSource::Pull {
                            item: BriefItem { repository: REPO.repository, number: 1 },
                            head: BriefCommit(HEAD),
                        },
                    },
                );
            }
            let out = gather_landing_ci(&mut d, partner);
            let [
                Request::BriefReadRefused { section: SECTION, stage: "checks", reason, heads: None, error: None },
                Request::BriefSized { section: SECTION, size },
            ] = out.as_ref()
            else {
                panic!("one refusal and one immediate answer: {out:?}");
            };
            assert_eq!(reason.as_bytes(), REASON);
            if partner.is_some() {
                assert_eq!(*size, Ok(u32::try_from(MARKER.len()).unwrap()));
                assert_eq!(take(&mut d).as_ref(), MARKER);
            } else {
                assert_eq!(*size, Err(BriefUnread { fate: BriefFate::Permanent, words: REASON.into() }));
                assert!(d.take_brief(SECTION).is_none());
            }
            assert!(!d.brief_pending.contains_key(&SECTION));
            assert!(d.brief_fetches.is_empty());
            assert!(d.document_fetches.is_empty());
        }
    }
}

#[test]
fn a_deferred_section_requires_its_own_read() {
    let (mut d, owner) = pending_checks();
    let mut out = Queue::uncapped();
    brief::require_read(&mut d, SECTION, &landing_ci(), &mut out);
    assert!(out.is_empty(), "a section with its read stays pending");
    d.brief_fetches.remove(&owner).expect("section's checks read");
    outputs(
        &mut d,
        Event::GatherBriefHeld {
            section: Token::new(100),
            source: landing_ci(),
            parts: 2,
            bytes: SHIPPED_CI,
            max_job_bytes: 512,
        },
    );
    brief::require_read(&mut d, SECTION, &landing_ci(), &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::BriefReadRefused {
            section: SECTION,
            stage: "checks",
            reason: "the change cannot be named in its section",
            heads: None,
            error: None,
        })
    );
    assert_eq!(out.pop(), Some(Request::BriefSized { section: SECTION, size: Err(brief_words::unnamed()) }));
    assert!(out.is_empty());
    assert!(!d.brief_pending.contains_key(&SECTION));
    assert_eq!(d.brief_fetches.len(), 1, "another section's read cannot answer this section");
}

fn pending_checks() -> (Domain, Token) {
    pending_checks_with(domain())
}

pub(super) fn pending_checks_with(mut d: Domain) -> (Domain, Token) {
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = temper_engine_domain_forge_change::State::Repairing {
        requested: true,
        why: temper_engine_domain_forge_change::Repair::Ci,
    };
    outputs(&mut d, Event::Change { row });
    let owner = planned_read(
        &mut d,
        BriefSource::Ci { item: BriefItem { repository: REPO.repository, number: 1 }, head: BriefCommit(HEAD) },
        SHIPPED_CI,
    );
    (d, owner)
}

fn pending_job() -> (Domain, Token, Read) {
    let (mut d, owner) = pending_checks();
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Checks(red_checks())),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let Some(Request::BriefClient { event: skein_forge_client::Event::Read { read, .. } }) = out.pop() else {
        panic!("one pinned job read: {out:?}")
    };
    assert!(out.is_empty());
    let Read::Run { .. } = read else { panic!("classify the failed job's run first") };
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Missing),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let Some(Request::BriefClient { event: skein_forge_client::Event::Read { read, .. } }) = out.pop() else {
        panic!("one pinned job read after classification: {out:?}")
    };
    assert!(out.is_empty());
    (d, owner, read)
}

#[test]
fn a_busy_job_read_waits_for_reclaim_then_keeps_the_step_and_log_end() {
    let (mut d, owner, read) = pending_job();
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Busy),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    assert!(out.is_empty(), "a refusal cannot retry in the same drain");
    assert!(!brief::waiting(&d));
    brief::retry(&mut d, &mut out);
    assert!(out.is_empty(), "even another drain must wait for reclaim");
    d.reclaim();
    assert!(brief::waiting(&d));
    brief::retry(&mut d, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::BriefClient {
            event: skein_forge_client::Event::Read { owner, repository: REPO, read: read.clone() },
        })
    );
    let Read::Job { attempt, .. } = read else { panic!("pinned job") };
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Job {
            attempt,
            step: Some(Step { number: 2, name: STEP.into() }),
            log: RUNNER_LOG.into(),
            truncated: false,
        }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    let Some(Request::BriefSized { section: SECTION, size: Ok(size) }) = out.pop() else {
        panic!("completed CI section: {out:?}")
    };
    assert!(size <= SHIPPED_CI);
    let bytes = take(&mut d);
    let words = text(&bytes);
    assert_eq!(words.matches("Failed check:").count(), 1, "retry does not repeat the check head");
    assert!(words.contains("Failed step: 2 Each pull request adds changes/<its number>.md\nEnd of its log:\n"));
    assert!(words.contains(text(RUNNER_LOG)), "the complete log, including its end: {words}");
    assert!(words.ends_with("Repair the failed check.\n"));
    assert!(!words.contains("could not be read"));
    assert!(d.briefs_idle());
}

#[test]
fn a_job_read_busy_until_the_cutoff_keeps_the_marker() {
    let (mut d, owner, read) = pending_job();
    let cutoff = env().now.saturating_add(Duration::from_millis(22_500));
    let mut out = Queue::uncapped();
    for _ in 0_u32..3 {
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Err(skein_forge::api::Error::Busy),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        assert!(out.is_empty());
        d.reclaim();
        brief::retry(&mut d, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::BriefClient {
                event: skein_forge_client::Event::Read { owner, repository: REPO, read: read.clone() },
            })
        );
    }
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Busy),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    brief::expire(&mut d, Time::from_nanos(cutoff.as_nanos().checked_sub(1).unwrap()), &mut out);
    assert!(out.is_empty(), "the cutoff stays in force");
    assert_eq!(brief::next_deadline(&d), Some(cutoff));
    brief::expire(&mut d, cutoff, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::BriefReadRefused {
            section: SECTION,
            stage: "job",
            reason: "not read by the section's cutoff",
            heads: None,
            error: None
        })
    );
    let Some(Request::BriefSized { section: SECTION, size: Ok(size) }) = out.pop() else {
        panic!("completed CI section: {out:?}")
    };
    assert!(size <= SHIPPED_CI);
    let bytes = take(&mut d);
    let words = text(&bytes);
    assert!(words.contains("Failed check: / changes (pull_request)"));
    assert!(words.ends_with("[job log cut at the brief's deadline; read_ci what=checks names its job and read_ci what=job reads its log]\nRepair the failed check.\n"), "{words}");
    d.reclaim();
    brief::retry(&mut d, &mut out);
    assert!(out.is_empty());
    assert!(d.briefs_idle());
}

#[test]
fn checks_busy_until_the_gather_deadline_fail_the_section() {
    let (mut d, owner) = pending_checks();
    let deadline = env().now.saturating_add(Duration::from_secs(30));
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Busy),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    brief::expire(&mut d, env().now.saturating_add(Duration::from_millis(22_500)), &mut out);
    assert!(out.is_empty(), "an unpaired identity waits on without a refusal");
    assert_eq!(brief::next_deadline(&d), Some(deadline));
    brief::expire(&mut d, Time::from_nanos(deadline.as_nanos().checked_sub(1).unwrap()), &mut out);
    assert!(out.is_empty());
    brief::expire(&mut d, deadline, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::BriefReadRefused {
            section: SECTION,
            stage: "checks",
            reason: "the forge client is busy",
            heads: None,
            error: Some(skein_forge::api::Error::Busy)
        })
    );
    assert_eq!(out.pop(), Some(Request::BriefSized { section: SECTION, size: Err(brief_words::busy()) }));
    assert!(out.is_empty());
    assert!(d.briefs_idle());
}

#[test]
fn dropping_a_busy_section_ends_its_retry() {
    let (mut d, owner, _) = pending_job();
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Busy),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    assert!(outputs(&mut d, Event::DropBrief { section: SECTION }).is_empty());
    d.reclaim();
    brief::retry(&mut d, &mut out);
    assert!(out.is_empty());
    assert!(d.briefs_idle());
}

#[test]
fn github_gate_timestamp_survives_a_truncated_log_at_shipped_limits() {
    const LINE: &[u8] = b"Missing changes/31.md with the line: opened 2026-11-01T14:07:25Z";
    let mut log = skein_lib::List::with_capacity(9000);
    for _ in 0_u32..8192 {
        log.push(b'x').expect("log room");
    }
    for byte in b"\n".iter().chain(LINE).chain(b"\njob changes failed\n") {
        log.push(*byte).expect("log tail room");
    }
    for head in [HEAD, [0x31; 32]] {
        let mut checks = red_checks();
        checks[1].context = b"changes".as_slice().into();
        checks[1].url = b"https://github.com/acme/widgets/actions/runs/22/job/31".as_slice().into();
        checks[1].job = Some(JobAttempt { head, run: 22, job: 31, attempt: 2 });
        // gather's repair head is HEAD: a pin from another head must stay unread.
        let bytes = take(&mut gather(checks, log.as_slice(), SHIPPED_CI));
        let words = text(&bytes);
        if head == HEAD {
            assert!(words.contains(text(LINE)), "{words}");
            assert!(words.contains("[log bytes cut]"));
        } else {
            assert!(words.contains("[no pinned job log for this head]"));
            assert!(!words.contains(text(LINE)));
        }
    }
}

#[test]
fn each_unread_error_has_its_count_and_fixed_words() {
    use BriefFate::{Capacity, Permanent, Transient};
    use skein_forge::api::Error;
    let rows: &[(Error, BriefFate, &[u8])] = &[
        (Error::Busy, Capacity, b"the forge client is busy"),
        (Error::NotConnected, Capacity, b"the forge is not connected"),
        (Error::Unavailable, Capacity, b"the forge could not be reached"),
        (Error::Timeout, Capacity, b"the forge did not answer in time"),
        (Error::RateLimited { after: Duration::from_secs(1) }, Transient, b"the forge is limiting calls"),
        (Error::InvalidAnswer, Permanent, b"the forge's answer did not match its read"),
        (Error::Forbidden, Permanent, b"the forge forbids this read"),
        (Error::NotInstalled, Permanent, b"the forge App is not installed"),
        (Error::Missing, Permanent, b"the forge has no such object"),
        (Error::MissingJob, Permanent, b"the forge has no such object"),
        (
            Error::TooLarge(skein_forge::api::Excess::exact(skein_forge::api::Bound::Rows, 8, 9)),
            Permanent,
            b"the answer is past forge.client.rows (8): 9 rows",
        ),
        (Error::Full, Permanent, b"the forge refused this read"),
        (Error::Stale, Permanent, b"the forge refused this read"),
        (Error::Refused, Permanent, b"the forge refused this read"),
    ];
    for (error, fate, words) in rows {
        let unread = brief_words::unread_of(&Err(*error));
        assert_eq!(unread.fate, *fate, "{error:?}");
        assert_eq!(unread.words.as_ref(), *words, "{error:?}");
    }
    let mut pull = fixtures::open_pull();
    pull.commit = [99; 32];
    assert_eq!(
        brief_words::unread_of(&Ok(Answer::Pull(pull))),
        BriefUnread { fate: Capacity, words: Box::from(b"the change's head moved".as_slice()) }
    );
    assert_eq!(
        brief_words::unread_of(&Ok(Answer::Commit(HEAD))),
        BriefUnread { fate: Permanent, words: Box::from(b"the forge answered another read".as_slice()) }
    );
}

#[test]
fn local_section_failures_name_the_bound_or_room_that_failed() {
    let item = BriefItem { repository: REPO.repository, number: 1 };
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut out = Queue::uncapped();
    let unnamed = BriefUnread {
        fate: BriefFate::Permanent,
        words: Box::from(b"the change cannot be named in its section".as_slice()),
    };
    assert_eq!(
        brief::brief_pull(&mut d, SECTION, item, BriefCommit(HEAD), 1, 512, &mut out),
        Some(BriefRead::Failed(unnamed.clone()))
    );
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    outputs(&mut d, Event::Change { row });
    assert_eq!(
        brief::brief_pull(&mut d, SECTION, item, BriefCommit([99; 32]), 1, 512, &mut out),
        Some(BriefRead::Failed(BriefUnread {
            fate: BriefFate::Capacity,
            words: Box::from(b"the change's head moved".as_slice())
        }))
    );
    assert_eq!(
        brief::brief_pull(&mut d, SECTION, item, BriefCommit(HEAD), 1, 1, &mut out),
        Some(BriefRead::Failed(unnamed.clone()))
    );
    assert_eq!(
        brief::brief_pull(&mut d, SECTION, item, BriefCommit(HEAD), 0, 512, &mut out),
        Some(BriefRead::Failed(BriefUnread {
            fate: BriefFate::Permanent,
            words: Box::from(b"the connector cannot hold this section".as_slice())
        }))
    );
    d.brief_fetches = skein_lib::Map::with_capacity(0);
    assert_eq!(
        brief::brief_pull(&mut d, SECTION, item, BriefCommit(HEAD), 1, 512, &mut out),
        Some(BriefRead::Failed(BriefUnread {
            fate: BriefFate::Capacity,
            words: Box::from(b"the connector has no room for another read".as_slice())
        }))
    );
    assert_eq!(
        out.pop(),
        Some(Request::BriefReadRefused {
            section: SECTION,
            stage: "pull",
            reason: "the change's head moved",
            heads: Some(([99; 32], HEAD)),
            error: None
        })
    );
    assert_eq!(d.procedure_wakes.get(&fixtures::CHANGE), Some(&true));
    assert!(out.is_empty(), "no local refusal makes a forge read");
    held::ready_ci(&mut d, SECTION, brief_ci::Section::new(BriefCommit(HEAD), 0, 0), 0, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::BriefReady {
            owner: SECTION,
            read: BriefRead::Failed(BriefUnread {
                fate: BriefFate::Permanent,
                words: Box::from(b"the failed checks do not fit their section".as_slice())
            })
        })
    );
}

#[test]
fn a_runners_failure_reaches_the_repair_at_shipped_limits() {
    let first = JobAttempt { head: HEAD, run: 4, job: 6, attempt: 1 };
    let mut failed = change_ci::Failed::new(Box::new([Status {
        at: Time::ZERO,
        context: b"ci/test".as_slice().into(),
        check: Check::Failed,
        description: Box::new([]),
        url: Box::new([]),
        job: Some(first),
    }]));
    assert_eq!(failed.next(HEAD), Some(Read::Run { run: 4 }));
    failed.read(4, Ok(Answer::Run(fixtures::failed_run(first, Some(0)))));
    assert_eq!(failed.fault(HEAD, &[]), change::Fault::Runner { reruns: 0 });
    assert_eq!(LIMITS.change_policy.reruns, 1);
    let second = JobAttempt { attempt: 2, ..first };
    let checks = Box::new([Status {
        at: Time::ZERO,
        context: b"ci/test".as_slice().into(),
        check: Check::Failed,
        description: Box::new([]),
        url: Box::new([]),
        job: Some(second),
    }]);
    let bytes = take(&mut gather_run(
        checks,
        b"could not prepare job",
        SHIPPED_CI,
        Some(fixtures::failed_run(second, Some(0))),
    ));
    let words = text(&bytes);
    assert!(words.contains("the runner's: set-up failed; run again 1 time at this head, failed again"), "{words}");
    assert!(words.contains("could not prepare job"));
}

fn resolving() -> change::State {
    change::State::Resolving { requested: true, base: fixtures::BASE }
}

#[test]
fn oversized_files_name_the_count_only_when_the_pull_gave_one() {
    use skein_forge::api::{Bound, Excess};
    // The notice names the excess as the forge gave it: exactly, or at least.
    for (count, clause, excess, size) in [
        (Some(17), "the pull changes 17 files; ", Excess::exact(Bound::AnswerBytes, 4096, 5000), "5000 bytes"),
        (None, "", Excess::exact(Bound::AnswerBytes, 4096, 5000), "5000 bytes"),
        (
            Some(2),
            "the pull changes 2 files; ",
            Excess::at_least(Bound::AnswerBytes, 4096, 4097),
            "at least 4097 bytes",
        ),
    ] {
        let (mut d, owner) = pending_pull_item(b"Whole body", resolving(), HEAD);
        let mut pull = fixtures::open_pull();
        pull.commit = HEAD;
        pull.size = match count {
            Some(files) => Some(skein_forge::api::Size { files, additions: 0, deletions: 0 }),
            None => None,
        };
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Pull(pull)), LIMITS.client.rows, env().now, &mut out));
        out.clear();
        let error = skein_forge::api::Error::TooLarge(excess);
        assert!(brief::brief_answer(&mut d, owner, Err(error), LIMITS.client.rows, env().now, &mut out));
        assert_eq!(
            out.pop(),
            Some(Request::BriefReadRefused {
                section: SECTION,
                stage: "files",
                reason: "the answer is past",
                heads: None,
                error: Some(error),
            }),
            "the refusal comes first"
        );
        assert_eq!(
            out.pop(),
            Some(Request::BriefClient {
                event: skein_forge_client::Event::Read {
                    owner,
                    repository: REPO,
                    read: Read::Compare { before: HEAD, after: fixtures::BASE },
                },
            }),
            "the refused page ends the files reads and the comparison goes on"
        );
        assert!(out.is_empty());
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::Compare {
                base: None,
                before: HEAD,
                after: fixtures::BASE,
                files: Box::new([]),
                ahead: 2,
                behind: 0,
                changed: 0
            }),
            LIMITS.client.rows,
            env().now,
            &mut out,
        ));
        let bytes = take(&mut d);
        let notice = format!(
            "[files omitted from page 1: past forge.client.answer_bytes (4096): {size}; {clause}read_issues what=pull_files from page 2 lists the rest, and read_forge what=file reads a path at the head or the base]\n"
        );
        assert!(text(&bytes).contains(&notice), "{}", text(&bytes));
        assert!(text(&bytes).contains("What landed in the base: 2 commits"), "{}", text(&bytes));
        assert_eq!(text(&bytes).contains("the pull changes"), count.is_some());
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the table formats the expected base listing")]
fn a_resolutions_base_comparison_lists_its_rows_and_counts_the_rest() {
    let rows = LIMITS.client.rows;
    // (files the base changed, commits that landed in it): the listing stops at the client's rows.
    for (changed, ahead) in [(8_u32, 2_u64), (9, 2), (16, 2), (3, 8), (3, 9), (12, 22)] {
        let (mut d, owner) = pending_pull(b"Whole body", resolving());
        let mut out = Queue::uncapped();
        let ours = skein_forge::api::File {
            path: b"shared".as_slice().into(),
            before: Some(Box::new(*b"base")),
            after: Some(Box::new(*b"ours")),
        };
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::PullFiles { head: HEAD, files: Box::new([ours]), more: false, cut: false }),
            rows,
            env().now,
            &mut out
        ));
        assert_eq!(
            out.pop(),
            Some(Request::BriefClient {
                event: skein_forge_client::Event::Read {
                    owner,
                    repository: REPO,
                    read: Read::Compare { before: HEAD, after: fixtures::BASE },
                },
            }),
            "one pinned comparison"
        );
        assert!(out.is_empty());
        let mut listed = skein_lib::List::with_capacity(rows);
        listed.push(Box::<[u8]>::from(b"shared".as_slice())).expect("rows");
        for number in 1..changed.min(rows) {
            listed.push(Box::<[u8]>::from(format!("base-{number}").into_bytes())).expect("rows");
        }
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::Compare {
                base: None,
                before: HEAD,
                after: fixtures::BASE,
                files: listed.into_boxed(),
                ahead,
                behind: 0,
                changed: u64::from(changed),
            }),
            rows,
            env().now,
            &mut out
        ));
        assert!(matches!(out.pop(), Some(Request::BriefSized { section: SECTION, size: Ok(_) })));
        assert!(out.is_empty(), "the comparison is the last read");
        let bytes = take(&mut d);
        let words = text(&bytes);
        assert!(words.contains(&format!("What landed in the base: {ahead} commits")), "{words}");
        let mut listed = 0_u32;
        for line in words.lines() {
            if line.starts_with("Base file: ") {
                listed = listed.saturating_add(1);
            }
        }
        assert_eq!(listed, changed.min(rows), "{words}");
        assert!(words.contains("Base file: shared\nConflicting file: shared\n"), "{words}");
        assert_eq!(words.contains("Base file: base-1"), changed > 1, "{words}");
        let notice = format!(
            "[{} more base files not listed: past forge.client.rows ({rows}); read them in your checkout]",
            changed.saturating_sub(rows)
        );
        assert_eq!(words.contains(&notice), changed > rows, "{words}");
        assert!(!words.contains("comparison omitted"), "{words}");
    }
}

#[test]
fn a_comparison_read_error_fails_the_section_with_its_fixed_words() {
    let (mut d, owner) = pending_pull(b"Whole body", resolving());
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    assert_eq!(
        out.pop(),
        Some(Request::BriefClient {
            event: skein_forge_client::Event::Read {
                owner,
                repository: REPO,
                read: Read::Compare { before: HEAD, after: fixtures::BASE },
            },
        })
    );
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Err(skein_forge::api::Error::Missing),
        LIMITS.client.rows,
        env().now,
        &mut out
    ));
    assert!(matches!(out.pop(), Some(Request::BriefReadRefused { stage: "compare", .. })));
    assert_eq!(
        out.pop(),
        Some(Request::BriefSized {
            section: SECTION,
            size: Err(BriefUnread {
                fate: BriefFate::Permanent,
                words: Box::from(b"the forge has no such object".as_slice())
            }),
        })
    );
    assert!(out.is_empty());
    assert!(d.take_brief(SECTION).is_none(), "a failed section has no words");
}

#[test]
fn a_reviews_pull_item_read_failure_fails_its_section_with_the_forges_fixed_words() {
    use skein_forge::api::Error;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = change::State::Gating { head: HEAD, asked: Box::new([]) };
    outputs(&mut d, Event::Change { row });
    let owner = planned_read(
        &mut d,
        BriefSource::Pull { item: BriefItem { repository: REPO.repository, number: 1 }, head: BriefCommit(HEAD) },
        4608,
    );
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(&mut d, owner, Err(Error::Missing), LIMITS.client.rows, env().now, &mut out));
    assert_eq!(
        out.pop(),
        Some(Request::BriefReadRefused {
            section: SECTION,
            stage: "item",
            reason: "the forge has no such object",
            heads: None,
            error: Some(Error::Missing),
        }),
        "the refusal precedes sizing"
    );
    assert_eq!(
        out.pop(),
        Some(Request::BriefSized {
            section: SECTION,
            size: Err(BriefUnread {
                fate: BriefFate::Permanent,
                words: Box::from(b"the forge has no such object".as_slice())
            }),
        })
    );
    assert!(out.is_empty());
    assert!(d.take_brief(SECTION).is_none(), "a failed section has no words");
}

#[test]
fn the_pull_cutoff_is_three_quarters_rounded_down_and_saturating() {
    for (start, span, expected) in [
        (19, 30_000_000_000, 22_500_000_019),
        (19, 3, 21),
        (19, 1, 19),
        (0, u64::MAX, 13_835_058_055_282_163_711),
        (u64::MAX - 1, 30, u64::MAX - 1),
    ] {
        let (mut d, _) = pending_pull(b"Whole body", resolving());
        let now = Time::from_nanos(start);
        let deadline = now.saturating_add(Duration::from_nanos(span));
        brief::set_context(&mut d, SECTION, 9, deadline, now);
        assert_eq!(brief::next_deadline(&d), Some(Time::from_nanos(expected)));
    }
}

#[test]
fn busy_files_and_comparison_complete_at_the_cutoff_not_as_busy() {
    for compare in [false, true] {
        let (mut d, owner) = pending_pull(b"Whole body", resolving());
        if compare {
            let shared = skein_forge::api::File {
                path: b"shared".as_slice().into(),
                before: Some(Box::new(*b"base")),
                after: Some(Box::new(*b"ours")),
            };
            let files = Box::new([shared]);
            answer_at(&mut d, owner, Answer::PullFiles { head: HEAD, files, more: false, cut: false }, env().now);
        }
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Err(skein_forge::api::Error::Busy),
            LIMITS.client.rows,
            env().now,
            &mut out
        ));
        let cutoff = env().now.saturating_add(Duration::from_millis(22_500));
        assert_eq!(brief::next_deadline(&d), Some(cutoff));
        brief::expire(&mut d, Time::from_nanos(cutoff.as_nanos() - 1), &mut out);
        assert!(out.is_empty());
        brief::expire(&mut d, cutoff, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::BriefReadRefused {
                section: SECTION,
                stage: if compare { "compare" } else { "files" },
                reason: "not read by the section's cutoff",
                heads: None,
                error: None,
            })
        );
        assert!(matches!(out.pop(), Some(Request::BriefSized { section: SECTION, size: Ok(_) })));
        assert!(out.is_empty());
        let bytes = take(&mut d);
        let notice = if compare {
            "[comparison cut at the brief's deadline: not read; read it in your checkout]\n"
        } else {
            "[files cut at the brief's deadline: 0 files read; read_issues what=pull_files from page 1 lists the rest, and read_forge what=file reads a path at the head or the base]\n[comparison cut at the brief's deadline: not read; read it in your checkout]\n"
        };
        assert!(text(&bytes).ends_with(notice), "{}", text(&bytes));
        assert_eq!(text(&bytes).contains("File: shared"), compare, "the files read before the cut are kept");
        d.reclaim();
        brief::retry(&mut d, &mut out);
        assert!(out.is_empty());
        assert!(d.briefs_idle());
    }
}

#[test]
fn item_and_pull_reads_still_wait_to_the_deadline() {
    for item in [false, true] {
        for busy in [false, true] {
            let (mut d, mut owner) = pending_pull_item(b"Whole body", resolving(), HEAD);
            if item {
                outputs(&mut d, Event::DropBrief { section: SECTION });
                owner = planned_read(
                    &mut d,
                    BriefSource::Pull {
                        item: BriefItem { repository: REPO.repository, number: 1 },
                        head: BriefCommit(HEAD),
                    },
                    4608,
                );
            }
            let mut out = Queue::uncapped();
            if busy {
                assert!(brief::brief_answer(
                    &mut d,
                    owner,
                    Err(skein_forge::api::Error::Busy),
                    LIMITS.client.rows,
                    env().now,
                    &mut out
                ));
            }
            let deadline = env().now.saturating_add(Duration::from_secs(30));
            let cutoff = env().now.saturating_add(Duration::from_millis(22_500));
            assert_eq!(brief::next_deadline(&d), Some(cutoff));
            brief::expire(&mut d, cutoff, &mut out);
            assert!(out.is_empty());
            assert_eq!(brief::next_deadline(&d), if busy { Some(deadline) } else { None });
            brief::expire(&mut d, deadline, &mut out);
            if busy {
                assert_eq!(
                    out.pop(),
                    Some(Request::BriefReadRefused {
                        section: SECTION,
                        stage: if item { "item" } else { "pull" },
                        reason: "the forge client is busy",
                        heads: None,
                        error: Some(skein_forge::api::Error::Busy),
                    })
                );
                assert_eq!(out.pop(), Some(Request::BriefSized { section: SECTION, size: Err(brief_words::busy()) }));
            } else {
                assert!(out.is_empty());
                assert!(!d.briefs_idle());
            }
        }
    }
}

#[test]
fn an_answer_at_the_cutoff_starts_no_next_files_page_or_comparison() {
    for more in [false, true] {
        let (mut d, owner) = pending_pull(b"Whole body", change::State::Gating { head: HEAD, asked: Box::new([]) });
        let mut out = Queue::uncapped();
        let cutoff = env().now.saturating_add(Duration::from_millis(22_500));
        assert!(brief::brief_answer(
            &mut d,
            owner,
            Ok(Answer::PullFiles {
                head: HEAD,
                files: Box::new([skein_forge::api::File {
                    path: Box::from(b"too late".as_slice()),
                    before: None,
                    after: None,
                }]),
                more,
                cut: false
            }),
            LIMITS.client.rows,
            cutoff,
            &mut out,
        ));
        assert!(matches!(out.pop(), Some(Request::BriefReadRefused { stage: "files", .. })));
        assert!(matches!(out.pop(), Some(Request::BriefSized { size: Ok(_), .. })));
        assert!(out.is_empty(), "no next read");
        let bytes = take(&mut d);
        assert!(!text(&bytes).contains("too late"));
        assert!(text(&bytes).contains("[files cut at the brief's deadline: 0 files read; read_issues what=pull_files from page 1 lists the rest, and read_forge what=file reads a path at the head or the base]"));
    }
}

#[test]
fn an_answer_after_the_cutoff_does_not_size_again_or_touch_a_later_section() {
    const LATER: Token = Token::new(100);
    let (mut d, first) = pending_pull(b"Whole body", resolving());
    let mut out = Queue::uncapped();
    brief::expire(&mut d, cutoff_time(), &mut out);
    assert_cut(&drain_requests(out), SECTION, "files");
    // The next section takes a distinct token while the first still holds its words.
    let pull_source =
        BriefSource::Pull { item: BriefItem { repository: REPO.repository, number: 1 }, head: BriefCommit(HEAD) };
    outputs(&mut d, Event::PlanBrief { section: LATER, source: pull_source, partner: None });
    let mut clock = env();
    clock.limits.brief_bytes = 4608;
    let mut out = Queue::uncapped();
    step(
        &mut d,
        &clock,
        Event::GatherPlanned {
            task: 9,
            section: LATER,
            parts: 2,
            bytes: 4608,
            ci_budget: SHIPPED_CI,
            deadline: clock.now.saturating_add(Duration::from_secs(30)),
        },
        &mut out,
    );
    let Some(Request::BriefClient { event: skein_forge_client::Event::Read { owner: second, .. } }) = out.pop() else {
        panic!("the later section's first read: {out:?}")
    };
    assert_ne!(first, second);
    // The first section's late files answer is dropped: it sizes nothing and moves no other read.
    let late = Answer::PullFiles {
        head: HEAD,
        files: Box::new([skein_forge::api::File { path: b"late".as_slice().into(), before: None, after: None }]),
        more: false,
        cut: false,
    };
    let mut out = Queue::uncapped();
    assert!(!brief::brief_answer(&mut d, first, Ok(late), LIMITS.client.rows, cutoff_time(), &mut out));
    assert!(out.is_empty());
    // The later section completes on its own answers.
    let item = skein_forge::api::Summary {
        labels: Box::default(),
        kind: skein_forge::api::Kind::Pull,
        author: 7,
        key: None,
        updated: env().now,
        number: 1,
        title: b"Small fix".as_slice().into(),
        body: b"Whole body".as_slice().into(),
        state: skein_forge::api::State::Open,
    };
    let mut pull = fixtures::open_pull();
    pull.commit = HEAD;
    pull.base_commit = None;
    let compare = Answer::Compare {
        base: None,
        before: HEAD,
        after: fixtures::BASE,
        files: Box::default(),
        ahead: 2,
        behind: 0,
        changed: 0,
    };
    let none = Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false };
    let mut out = Queue::uncapped();
    for answer in [Answer::Item { item, comments: Box::default(), more: false }, Answer::Pull(pull), none, compare] {
        assert!(brief::brief_answer(&mut d, second, Ok(answer), LIMITS.client.rows, env().now, &mut out));
    }
    let mut sized = skein_lib::List::with_capacity(2);
    for request in drain_requests(out) {
        if let Request::BriefSized { section, size } = request {
            sized.push((section, size.is_ok())).expect("one size per section");
        }
    }
    assert_eq!(sized.as_slice(), [(LATER, true)], "the later section is sized once");
    let later = d.take_brief(LATER).expect("the later section's words");
    assert!(text(&later).contains("What landed in the base: 2 commits"), "{}", text(&later));
    let first = take(&mut d);
    assert!(!text(&first).contains("File: late"), "late files were dropped: {}", text(&first));
    assert!(text(&first).contains("[files cut at the brief's deadline: 0 files read;"), "{}", text(&first));
}

fn cutoff_time() -> Time {
    env().now.saturating_add(Duration::from_millis(22_500))
}

fn answer_at(d: &mut Domain, owner: Token, answer: Answer, now: Time) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(d, owner, Ok(answer), LIMITS.client.rows, now, &mut out));
    drain_requests(out)
}

fn assert_cut(out: &[Request], section: Token, stage: &'static str) {
    assert_eq!(out.len(), 2, "one refusal and one size: {out:?}");
    assert_eq!(
        out[0],
        Request::BriefReadRefused {
            section,
            stage,
            reason: "not read by the section's cutoff",
            heads: None,
            error: None,
        }
    );
    assert!(matches!(out[1], Request::BriefSized { section: found, size: Ok(_) } if found == section));
}

#[test]
fn files_cut_count_every_answered_row_and_keep_the_unanswered_page() {
    for count in [Some(17), None] {
        let (mut d, owner) =
            pending_pull_item(b"Whole body", change::State::Gating { head: HEAD, asked: Box::new([]) }, HEAD);
        let mut pull = fixtures::open_pull();
        pull.commit = HEAD;
        pull.base_commit = Some(fixtures::BASE);
        pull.size = match count {
            Some(files) => Some(skein_forge::api::Size { files, additions: 0, deletions: 0 }),
            None => None,
        };
        answer_at(&mut d, owner, Answer::Pull(pull), env().now);
        let mut files = skein_lib::List::with_capacity(8);
        for n in 0_u32..8 {
            files
                .push(skein_forge::api::File {
                    path: format!("file-{n}").into_bytes().into_boxed_slice(),
                    before: None,
                    after: None,
                })
                .expect("eight files");
        }
        let files = files.into_boxed();
        let next = answer_at(&mut d, owner, Answer::PullFiles { head: HEAD, files, more: true, cut: false }, env().now);
        assert!(matches!(
            next.as_ref(),
            [Request::BriefClient {
                event: skein_forge_client::Event::Read { read: Read::PullFiles { page: 2, .. }, .. }
            }]
        ));
        let mut out = Queue::uncapped();
        brief::expire(&mut d, cutoff_time(), &mut out);
        assert_cut(&drain_requests(out), SECTION, "files");
        assert!(
            !brief::brief_answer(
                &mut d,
                owner,
                Ok(Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false }),
                LIMITS.client.rows,
                cutoff_time(),
                &mut Queue::uncapped()
            ),
            "late answer is dropped"
        );
        let bytes = take(&mut d);
        let count = if count.is_some() { "8 of 17" } else { "8" };
        let notice = format!(
            "[files cut at the brief's deadline: {count} files read; read_issues what=pull_files from page 2 lists the rest, and read_forge what=file reads a path at the head or the base]\n[comparison cut at the brief's deadline: not read; read_issues what=pull_files lists the pull's files]\n"
        );
        assert!(text(&bytes).ends_with(&notice), "{}", text(&bytes));
    }
}

#[test]
fn a_late_pull_identity_completes_with_zero_files_and_the_comparison_it_would_read() {
    for (state, base, comparison) in [
        (resolving(), None, Some("read it in your checkout")),
        (
            change::State::Repairing { requested: true, why: change::Repair::Semantic },
            None,
            Some("read it in your checkout"),
        ),
        (
            change::State::Gating { head: HEAD, asked: Box::new([]) },
            Some(fixtures::BASE),
            Some("read_issues what=pull_files lists the pull's files"),
        ),
        (change::State::Repairing { requested: true, why: change::Repair::Ci }, None, None),
    ] {
        let (mut d, owner) = pending_pull_item(b"Whole body", state, HEAD);
        let mut out = Queue::uncapped();
        brief::expire(&mut d, cutoff_time(), &mut out);
        assert!(out.is_empty());
        assert_eq!(brief::next_deadline(&d), None, "a spent identity cutoff never wakes again");
        brief::expire(&mut d, cutoff_time(), &mut out);
        assert!(out.is_empty());
        let mut pull = fixtures::open_pull();
        pull.commit = HEAD;
        pull.base_commit = base;
        pull.size = Some(skein_forge::api::Size { files: 17, additions: 0, deletions: 0 });
        let out = answer_at(&mut d, owner, Answer::Pull(pull), cutoff_time().saturating_add(Duration::from_secs(1)));
        assert_cut(&out, SECTION, "files");
        let bytes = take(&mut d);
        let words = text(&bytes);
        assert!(words.contains("[files cut at the brief's deadline: 0 of 17 files read; read_issues what=pull_files from page 1 lists the rest, and read_forge what=file reads a path at the head or the base]"), "{words}");
        if let Some(how) = comparison {
            assert!(words.contains(&format!("[comparison cut at the brief's deadline: not read; {how}]")), "{words}");
        } else {
            assert!(!words.contains("comparison cut"), "{words}");
        }
    }
}

#[test]
fn remarks_cut_counts_answered_reviews_and_never_claims_no_remarks() {
    for request in [false, true] {
        for read in [0_u32, 1] {
            let mut d = request_domain();
            let source = if request {
                request_source()
            } else {
                BriefSource::Reviews {
                    item: BriefItem { repository: REPO.repository, number: 1 },
                    head: BriefCommit(HEAD),
                }
            };
            let owner = planned_read(&mut d, source, 4608);
            let head = if request { REVIEWED } else { HEAD };
            answer_at(
                &mut d,
                owner,
                Answer::Reviews {
                    reviews: Box::new([
                        request_review(11, head, b""),
                        request_review(12, [1; 32], b"other head"),
                        request_review(13, head, b""),
                    ]),
                    more: false,
                    cut: false,
                },
                env().now,
            );
            if read == 1 {
                answer_at(&mut d, owner, Answer::Remarks { remarks: Box::new([]), more: false, cut: false }, env().now);
            }
            let mut out = Queue::uncapped();
            brief::expire(&mut d, cutoff_time(), &mut out);
            assert_cut(&drain_requests(out), SECTION, "remarks");
            assert!(!brief::brief_answer(
                &mut d,
                owner,
                Ok(Answer::Remarks { remarks: Box::new([]), more: false, cut: false }),
                LIMITS.client.rows,
                cutoff_time(),
                &mut Queue::uncapped()
            ));
            let bytes = take(&mut d);
            let words = text(&bytes);
            assert!(words.contains(&format!("[remarks cut at the brief's deadline: {read} of 2 reviews' remarks read; read_issues what=remarks reads a review's remarks]")), "{words}");
            assert!(!words.contains("gave no remarks"), "{words}");
        }
    }
}

#[test]
fn job_cut_keeps_read_logs_and_marks_every_remaining_failed_check() {
    for job in [false, true] {
        let (mut d, owner) = pending_checks();
        let mut checks = skein_lib::List::with_capacity(3);
        for n in 0_u64..3 {
            checks
                .push(Status {
                    at: env().now,
                    context: format!("check-{n}").into_bytes().into_boxed_slice(),
                    check: Check::Failed,
                    description: Box::new([]),
                    url: Box::new([]),
                    job: Some(JobAttempt { head: HEAD, run: 4, job: n, attempt: 1 }),
                })
                .expect("three checks");
        }
        answer_at(&mut d, owner, Answer::Checks(checks.into_boxed()), env().now);
        // Classification may fail; the first log is still read and retained.
        let mut out = Queue::uncapped();
        brief::brief_answer(
            &mut d,
            owner,
            Err(skein_forge::api::Error::Missing),
            LIMITS.client.rows,
            env().now,
            &mut out,
        );
        answer_at(
            &mut d,
            owner,
            Answer::Job {
                attempt: JobAttempt { head: HEAD, run: 4, job: 0, attempt: 1 },
                step: None,
                log: b"first log".as_slice().into(),
                truncated: false,
            },
            env().now,
        );
        if job {
            brief::brief_answer(
                &mut d,
                owner,
                Err(skein_forge::api::Error::Missing),
                LIMITS.client.rows,
                env().now,
                &mut out,
            );
        }
        out.clear();
        brief::expire(&mut d, cutoff_time(), &mut out);
        assert_cut(&drain_requests(out), SECTION, if job { "job" } else { "run" });
        assert!(!brief::brief_answer(
            &mut d,
            owner,
            Err(skein_forge::api::Error::Missing),
            LIMITS.client.rows,
            cutoff_time(),
            &mut Queue::uncapped()
        ));
        let bytes = take(&mut d);
        let words = text(&bytes);
        assert_eq!(words.matches("Failed check:").count(), 3, "{words}");
        assert_eq!(
            words
                .matches("[job log cut at the brief's deadline; read_ci what=checks names its job and read_ci what=job reads its log]")
                .count(),
            2,
            "{words}"
        );
        assert!(words.contains("first log"), "{words}");
        assert!(!words.contains("could not be read"), "{words}");
    }
}

fn drain_requests(mut out: Queue<Request>) -> Box<[Request]> {
    let mut found = skein_lib::List::with_capacity(out.len());
    while let Some(request) = out.pop() {
        found.push(request).expect("sized from queue");
    }
    found.into_boxed()
}

const REASON_SECTION: Token = Token::new(100);

fn gather_reason(d: &mut Domain, deadline: Time) -> Token {
    let requests = outputs(
        d,
        Event::GatherPlanned {
            task: 9,
            section: REASON_SECTION,
            parts: 2,
            bytes: 2048,
            ci_budget: SHIPPED_CI,
            deadline,
        },
    );
    let [Request::BriefClient { event: skein_forge_client::Event::Read { owner, .. } }] = requests.as_ref() else {
        panic!("one reason identity read: {requests:?}")
    };
    *owner
}

fn take_section(d: &mut Domain, section: Token) -> Box<[u8]> {
    let out = outputs(d, Event::TakeBrief { section });
    let [Request::BriefTaken { bytes: Some(bytes), .. }] = out.as_ref() else { panic!("taken: {out:?}") };
    bytes.clone()
}

#[test]
fn both_short_identities_leave_the_pull_as_words_in_either_cutoff_order() {
    for reviews in [false, true] {
        for reason_first in [false, true] {
            let (mut d, pull) = pending_pull_item_partner_source(
                b"Whole body",
                change::State::Repairing { requested: true, why: change::Repair::Ci },
                HEAD,
                Some(REASON_SECTION),
                reviews,
            );
            let reason_deadline = env().now.saturating_add(Duration::from_secs(if reason_first { 28 } else { 32 }));
            let reason = gather_reason(&mut d, reason_deadline);
            let reason_cutoff = env().now.saturating_add(Duration::from_secs(if reason_first { 21 } else { 24 }));
            let mut out = Queue::uncapped();
            if reason_first {
                brief::expire(&mut d, reason_cutoff, &mut out);
                assert!(out.is_empty(), "a reason cannot stand on a short pull");
                assert_eq!(brief::next_deadline(&d), Some(cutoff_time()));
            }
            brief::expire(&mut d, cutoff_time(), &mut out);
            assert_cut(&drain_requests(out), SECTION, "pull");
            let bytes = take(&mut d);
            let words = text(&bytes);
            assert!(words.starts_with("Pull request: #1\n"), "{words}");
            assert!(
                words.ends_with("[the pull request could not be read: not read by the brief's deadline]\n"),
                "{words}"
            );
            assert!(!brief::brief_answer(
                &mut d,
                pull,
                Err(skein_forge::api::Error::Missing),
                LIMITS.client.rows,
                cutoff_time(),
                &mut Queue::uncapped()
            ));
            let mut out = Queue::uncapped();
            brief::expire(&mut d, reason_cutoff.max(cutoff_time()), &mut out);
            assert!(out.is_empty(), "the reason waits once the pull is words");
            assert_eq!(brief::next_deadline(&d), None, "spent cutoffs never wake again");
            assert!(d.brief_held.is_empty());
            // A still-refused identity retains the Busy deadline rather than becoming words.
            brief::brief_answer(
                &mut d,
                reason,
                Err(skein_forge::api::Error::Busy),
                LIMITS.client.rows,
                reason_cutoff.max(cutoff_time()),
                &mut out,
            );
            brief::expire(&mut d, reason_deadline, &mut out);
            let found = drain_requests(out);
            assert!(matches!(
                found.as_ref(),
                [
                    Request::BriefReadRefused { reason: "the forge client is busy", .. },
                    Request::BriefSized { section: REASON_SECTION, size: Err(_) }
                ]
            ));
        }
    }
}

#[test]
fn a_short_reason_stands_on_a_pull_only_past_its_identity_or_ready() {
    for reviews in [false, true] {
        for ready in [false, true] {
            let (mut d, pull) = pending_pull_item_partner_source(
                b"Whole body",
                change::State::Repairing { requested: true, why: change::Repair::Ci },
                HEAD,
                Some(REASON_SECTION),
                reviews,
            );
            let mut identity = fixtures::open_pull();
            identity.commit = HEAD;
            identity.base_commit = None;
            answer_at(&mut d, pull, Answer::Pull(identity), env().now);
            if ready {
                answer_at(
                    &mut d,
                    pull,
                    Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false },
                    env().now,
                );
            }
            // The reason's earlier cutoff must not depend on iteration order with the pull.
            gather_reason(&mut d, env().now.saturating_add(Duration::from_secs(28)));
            let mut out = Queue::uncapped();
            brief::expire(&mut d, env().now.saturating_add(Duration::from_secs(21)), &mut out);
            assert_cut(&drain_requests(out), REASON_SECTION, if reviews { "reviews" } else { "checks" });
            let bytes = take_section(&mut d, REASON_SECTION);
            let expected = if reviews {
                "[the reviews could not be read: not read by the brief's deadline]\n"
            } else {
                "[the failed checks could not be read: not read by the brief's deadline]\n"
            };
            assert!(text(&bytes).ends_with(expected), "{}", text(&bytes));
        }
    }
}

#[test]
fn landing_failure_pins_the_candidate_or_the_kept_rounds_run() {
    use temper_engine_domain_forge_landing::Leave;
    let why = change::Repair::LandingAt { gate: 0, candidate: [7; 32], settled: None, below: None };
    let mut d = landing_repair(why.clone());
    kept_candidate_failure(&mut d);
    let key = d.landing.receipts.iter().next().unwrap().0.clone();
    let receipt = d.landing.receipts.get_mut(&key).unwrap();
    receipt.base = Some(fixtures::BASE);
    receipt.jobs = Box::new([ReceiptJob { job: 9001, attempt: 2, name: b"gate".as_slice().into() }]);
    let expected = LandingFailure {
        report: ReceiptReport::Unset,
        gate: b"gate".as_slice().into(),
        run: receipt.run.clone(),
        prefix: receipt.candidate,
        base: receipt.base,
        jobs: receipt.jobs.clone(),
    };
    assert_eq!(d.landing_failure(fixtures::CHANGE, &why), Some(expected.clone()));
    let legacy = change::Repair::Landing { gate: 0 };
    assert_eq!(d.landing_failure(fixtures::CHANGE, &legacy), None, "no kept round names the receipt");
    kept_landing_failure(&mut d);
    assert_eq!(d.landing_failure(fixtures::CHANGE, &legacy), Some(expected.clone()));
    let blamed = change::Repair::LandingAt { gate: 0, candidate: [8; 32], settled: None, below: None };
    let mut row = d.landing(61).unwrap().clone();
    row.landing.members[0].left = Some(Leave::Blamed { gate: 0, run: 7, red: [8; 32], green: [6; 32] });
    assert!(d.landing.remember(row).is_some());
    assert_eq!(d.landing_failure(fixtures::CHANGE, &blamed), Some(expected.clone()));
    landing_routes::erase_landing(&mut d, 61);
    assert_eq!(d.landing_failure(fixtures::CHANGE, &blamed), None);
    assert_eq!(d.landing_failure(fixtures::CHANGE, &why), Some(expected));
    d.landing.receipts.get_mut(&key).unwrap().passed = true;
    assert_eq!(d.landing_failure(fixtures::CHANGE, &why), None, "a passed receipt is not a failure");
}
