//! Standalone forge issue and CI admission (temper/docs/design/protocol/setup/playground.md, 9).
use super::{forge, forge_document};
use serde_json::{Value, json};
use skein_fake_forge_domain::{self as domain, api as a};
use skein_fake_peers::forge::Forge;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};

const REPO: &[u8] = b"fake/widget";
const MAIN: &[u8] = b"main";
const TOPIC: &[u8] = b"topic";
const FIRST: u64 = 12;
const ISSUE_COUNT: usize = 64;
const TITLE_BYTES: usize = 256;
const BODY_BYTES: usize = 4096;
const JOB_COUNT: usize = 8;
const HEAD_RULE_COUNT: usize = 16;
const NAME_BYTES: usize = 256;
const MAX_PACE: u64 = 60_000;

fn decode(value: &Value) -> Result<forge::Document, crate::Refusal> {
    forge::Document::decode(&serde_json::to_vec(value).unwrap())
}

fn call(fake: &mut Forge, op: a::Op) -> a::Answer {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: fake.config.clone() };
    let mut out = Queue::uncapped();
    domain::step(
        &mut fake.domain,
        &env,
        domain::Event::Call { reply_to: ReplyTo::new(Token::new(1)), user: forge::OWNER, repository: REPO.into(), op },
        &mut out,
    );
    let mut reply = None;
    while fake.domain.is_due(env.now) {
        domain::fire(&mut fake.domain, &env, &mut out);
        while let Some(event) = out.pop() {
            if let domain::Request::Reply { result, .. } = event {
                assert!(reply.replace(result).is_none(), "one terminal reply");
            }
        }
        fake.domain.reclaim();
    }
    reply.expect("reply").expect("admitted call")
}

#[test]
fn seeded_issues_start_at_first_and_share_live_pull_and_issue_numbers() {
    let mut doc = forge_document();
    doc["repositories"][0]["issues"] = json!({"first":FIRST,"entries":[
        {"title":"Not alphabetical", "body":"First issue"}, {"title":"A second issue", "body":""}
    ]});
    let (mut fake, config) = decode(&doc).unwrap().seed(23);
    assert!(fake.domain.pop_observation().is_none());
    assert_eq!(fake.domain.permission(REPO, forge::OWNER), Ok(a::Permission::None));
    let author = config.users.as_slice()[0].0;
    assert_eq!(
        fake.domain.inspect(&fake.config, REPO, &a::Read::Item { number: FIRST - 1, after: 0, since: None }),
        Err(a::Error::Missing(a::What::Item)),
    );
    for (number, title, body) in [(FIRST, "Not alphabetical", "First issue"), (FIRST + 1, "A second issue", "")] {
        let answer = fake.domain.inspect(&fake.config, REPO, &a::Read::Item { number, after: 0, since: None }).unwrap();
        let a::Answer::Item { item, comments, more } = answer else { panic!("issue {number}") };
        assert_eq!((item.number, item.author, item.kind, item.state), (number, author, a::Kind::Issue, a::State::Open));
        assert_eq!((&*item.title, &*item.body), (title.as_bytes(), body.as_bytes()));
        assert!(comments.is_empty() && !more);
    }
    domain::grant(&mut fake.domain, REPO, forge::OWNER, a::Permission::Write);
    let base = fake.domain.branch(REPO, MAIN).unwrap();
    call(&mut fake, a::Op::Git(a::Git::Create { branch: TOPIC.into(), commit: base }));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: fake.config.clone() };
    domain::advance(&mut fake.domain, &env, REPO, TOPIC, b"topic.txt", b"new work", forge::OWNER).unwrap();
    assert_eq!(
        call(
            &mut fake,
            a::Op::Write(a::Write::OpenPull {
                opens_empty: false,
                title: b"A pull".as_slice().into(),
                body: Box::new([]),
                head: TOPIC.into(),
                base: MAIN.into(),
            })
        ),
        a::Answer::Created(FIRST + 2),
    );
    assert_eq!(
        call(
            &mut fake,
            a::Op::Write(a::Write::CreateIssue {
                title: b"Live issue".as_slice().into(),
                body: Box::new([]),
                labels: Box::new([]),
            })
        ),
        a::Answer::Created(FIRST + 3),
    );
}

#[test]
fn issue_seed_checks_shape_counts_text_and_number_space() {
    let last_first = u64::MAX - u64::try_from(ISSUE_COUNT).unwrap();
    let entry = json!({"title":"issue","body":""});
    let mut doc = forge_document();
    let mut entries = vec![entry.clone(); ISSUE_COUNT];
    entries[0] = json!({"title":"t".repeat(TITLE_BYTES),"body":"b".repeat(BODY_BYTES)});
    doc["repositories"][0]["issues"] = json!({"first":last_first,"entries":entries});
    let (fake, _) = decode(&doc).expect("fits the bounds and leaves the next number").seed(23);
    fake.domain.inspect(&fake.config, REPO, &a::Read::Item { number: u64::MAX - 1, after: 0, since: None }).unwrap();

    for (pointer, replacement, suffix) in [
        ("", Value::Null, ": wrong value kind"),
        ("/entries", json!({}), ".entries: wrong value kind"),
        ("/entries", json!([]), ".entries: must be non-empty"),
        ("/entries", json!(vec![entry; ISSUE_COUNT + 1]), ".entries: past its bound"),
        ("/first", json!(0), ".first: must be positive"),
        ("/first", json!("12"), ".first: wrong value kind"),
        ("/first", json!(last_first + 1), ".first: past its bound"),
        ("/entries/0", json!({"title":"a"}), ".entries[0].body: missing"),
        ("/entries/0", json!({"title":"a","body":"","extra":0}), ".entries[0].extra: unknown member"),
        ("/entries/0/title", json!(""), ".entries[0].title: must be non-empty"),
        ("/entries/0/title", json!("t".repeat(TITLE_BYTES + 1)), ".entries[0].title: past its bound"),
        ("/entries/0/body", json!("b".repeat(BODY_BYTES + 1)), ".entries[0].body: past its bound"),
    ] {
        let mut bad = doc.clone();
        *bad["repositories"][0]["issues"].pointer_mut(pointer).unwrap() = replacement;
        let Err(why) = decode(&bad) else { panic!("admitted issues{pointer}") };
        assert_eq!(why.line().as_ref(), format!("repositories[0].issues{suffix}\n").as_bytes(), "{pointer}");
    }
}

const CONTEXTS: [&[u8]; 3] = [b"lint", b"unit", b"e2e"];

fn assert_states(fake: &Forge, head: u64, states: [a::Check; 3]) {
    let answer = fake.domain.inspect(&fake.config, REPO, &a::Read::Statuses { commit: head }).unwrap();
    let a::Answer::Statuses(statuses) = answer else { panic!("statuses") };
    assert_eq!(statuses.len(), CONTEXTS.len());
    for (context, want) in CONTEXTS.into_iter().zip(states) {
        let row = statuses.iter().find(|row| row.context.as_ref() == context).expect("declared context");
        assert_eq!(row.state, want, "{}", String::from_utf8_lossy(context));
    }
}

fn finish_next_job(fake: &mut Forge, env: &mut Env<domain::Config>, (min, max): (u64, u64)) {
    let earliest = env.now.saturating_add(Duration::from_millis(min));
    let latest = env.now.saturating_add(Duration::from_millis(max));
    let mut out = Queue::uncapped();
    for _ in 0..=env.limits.limits.hooks {
        let due = fake.domain.next_deadline().expect("one running job");
        assert!(due <= latest, "job deadline {due:?} later than {latest:?}");
        env.now = due;
        domain::fire(&mut fake.domain, env, &mut out);
        fake.domain.reclaim();
        // A delivery emits a request; a job's alarm changes its status and only schedules a delivery.
        if let Some(event) = out.pop() {
            let domain::Request::Hook { .. } = event else { panic!("expected a hook delivery") };
            assert!(out.is_empty());
        } else {
            assert!(due >= earliest, "job deadline {due:?} earlier than {earliest:?}");
            return;
        }
    }
    panic!("only bounded hook deliveries before the next job");
}

#[test]
fn a_forge_document_runs_three_jobs_in_order_at_the_heads_pace() {
    use a::Check::{Failed, Passed, Pending};
    let mut doc = forge_document();
    doc["pace"] = json!({"ci_ms":{"min":100,"max":200}});
    doc["repositories"][0]["ci"] = json!({"jobs":[
        {"context":"lint"}, {"context":"unit","pace":{"ci_ms":0}},
        {"context":"e2e","pace":{"ci_ms":300},"declared":".ci/e2e"}
    ],"head_pace":[{"path":".ci/e2e","pace":{"ci_ms":800}}]});
    let (mut fake, _) = decode(&doc).unwrap().seed(23);
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: fake.config.clone() };
    for (path, content, spans, end) in [
        (b"README.md".as_slice(), b"clean".as_slice(), [(100, 200), (0, 0), (300, 300)], Passed),
        (b".ci/e2e", b"fail\n", [(800, 800); 3], Failed),
    ] {
        let head = domain::advance(&mut fake.domain, &env, REPO, MAIN, path, content, forge::OWNER).unwrap();
        assert_states(&fake, head, [Pending; 3]);
        for (span, states) in
            spans.into_iter().zip([[Passed, Pending, Pending], [Passed, Passed, Pending], [Passed, Passed, end]])
        {
            finish_next_job(&mut fake, &mut env, span);
            assert_states(&fake, head, states);
        }
        let mut out = Queue::uncapped();
        while fake.domain.is_due(env.now) {
            domain::fire(&mut fake.domain, &env, &mut out);
            let Some(domain::Request::Hook { .. }) = out.pop() else { panic!("only hook deliveries remain") };
            fake.domain.reclaim();
        }
        assert_eq!(fake.domain.next_deadline(), None);
    }
}

#[test]
fn ci_sequences_refuse_bad_jobs_paths_and_ranges_at_their_members() {
    let jobs = (0..JOB_COUNT).map(|i| json!({"context":format!("job-{i}")})).collect::<Vec<_>>();
    let rules = (0..HEAD_RULE_COUNT)
        .map(|i| json!({"path":format!("rule-{i}"),"pace":{"ci_ms":{"min":0,"max":MAX_PACE}}}))
        .collect::<Vec<_>>();
    let mut doc = forge_document();
    doc["repositories"][0]["ci"] = json!({"jobs":jobs,"head_pace":rules});
    let ci = &mut doc["repositories"][0]["ci"];
    ci["jobs"][0] =
        json!({"context":"j".repeat(NAME_BYTES), "declared":"d".repeat(NAME_BYTES), "pace":{"ci_ms":MAX_PACE}});
    ci["head_pace"][0]["path"] = json!("p".repeat(NAME_BYTES));
    // The optional made_ci uses the same forms; omitting it still gives later repos no checks.
    let (fake, _) = decode(&doc).expect("fits all inclusive bounds").seed(23);
    assert!(fake.config.made_checks.contexts.is_empty());
    doc["made_ci"] = doc["repositories"][0]["ci"].clone();
    let (fake, _) = decode(&doc).expect("made_ci admits a sequence").seed(23);
    assert_eq!(fake.config.made_checks.contexts.len(), JOB_COUNT);
    assert_eq!(fake.config.made_checks.head_pace.len(), HEAD_RULE_COUNT);

    let mut too_many_jobs = jobs;
    too_many_jobs.push(json!({"context":"excess"}));
    let mut too_many_rules = rules;
    too_many_rules.push(json!({"path":"excess","pace":{"ci_ms":0}}));
    let relative = "expected a relative file path with no empty, . or .. component";
    for (pointer, replacement, suffix) in [
        ("/jobs", json!([]), ".jobs: must be non-empty"),
        ("/jobs", json!(too_many_jobs), ".jobs: past its bound"),
        ("/jobs/0", json!("lint"), ".jobs[0]: wrong value kind"),
        ("/jobs/0", json!({"context":"lint","green":"yes"}), ".jobs[0].green: unknown member"),
        ("/jobs/0/context", json!(""), ".jobs[0].context: must be non-empty"),
        ("/jobs/0/context", json!("j".repeat(NAME_BYTES + 1)), ".jobs[0].context: past its bound"),
        ("/jobs/0/context", json!("job-1"), ".jobs[1].context: must be unique"),
        ("/jobs/0/pace", json!({"ci_ms":{"min":2,"max":1}}), ".jobs[0].pace.ci_ms.max: must be at least min"),
        ("/jobs/0/pace/ci_ms", json!(MAX_PACE + 1), ".jobs[0].pace.ci_ms: past its bound"),
        ("/jobs/0/declared", json!("d".repeat(NAME_BYTES + 1)), ".jobs[0].declared: past its bound"),
        ("/jobs/0/declared", json!(".ci//e2e"), &format!(".jobs[0].declared: {relative}")),
        ("/head_pace", json!(too_many_rules), ".head_pace: past its bound"),
        ("/head_pace/0", json!({"path":"rule"}), ".head_pace[0].pace: missing"),
        ("/head_pace/0/path", json!("p".repeat(NAME_BYTES + 1)), ".head_pace[0].path: past its bound"),
        ("/head_pace/0/path", json!("../rule"), &format!(".head_pace[0].path: {relative}")),
        ("/head_pace/0/path", json!("rule-1"), ".head_pace[1].path: must be unique"),
        ("/head_pace/0/pace/ci_ms/max", json!(MAX_PACE + 1), ".head_pace[0].pace.ci_ms.max: past its bound"),
    ] {
        let mut bad = doc.clone();
        *bad["repositories"][0]["ci"].pointer_mut(pointer).unwrap() = replacement;
        let Err(why) = decode(&bad) else { panic!("admitted ci{pointer}") };
        assert_eq!(why.line().as_ref(), format!("repositories[0].ci{suffix}\n").as_bytes(), "{pointer}");
    }
}
