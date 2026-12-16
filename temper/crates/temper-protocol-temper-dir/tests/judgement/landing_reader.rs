use crate::support::LANDING_BOUNDS;
use temper_engine_domain_forge_vocabulary::{
    GateLast, GatePattern, JudgeFreshness,
    settings::{
        Bounds, Flakes, LandingRule, LandingWait, LandingWay, ProjectLanding, RepairSettings, RuleApproval, RuleGate,
    },
};
use temper_protocol_temper_dir::{Fault, FileRule, LANDING_TOML, landing_file_checks, read_landing_file};

const FROZEN: &[u8] = include_bytes!("../../formats/landing/1/landing.toml");
const RULE: &str = "[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'main' }\n\
                   enforce = true\nci = false\nup_to_date = true\n";
const PULL_REQUEST_RULE: &str = "format = 1\n\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'exact', value = 'main' }\n\
    enforce = true\n";

fn review_rule() -> LandingRule {
    // The explicit every-landing review (temper/docs/design/protocol/landing-file.md, 7).
    LandingRule {
        pattern: GatePattern {
            segments: Box::new([b"branch".as_slice().into()]),
            last: GateLast::Open(Box::default()),
        },
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Clean }]),
        approvals: Box::default(),
        sets: Box::default(),
    }
}

fn fault(line: u32, why: &str) -> Fault {
    Fault { path: LANDING_TOML.into(), line, why: why.as_bytes().into() }
}

#[test]
fn a_rule_reads_pull_request_or_defaults_to_true() {
    for (field, expected) in [("", true), ("pull_request = true\n", true), ("pull_request = false\n", false)] {
        let body = format!("{PULL_REQUEST_RULE}{field}ci = false\nup_to_date = false\n");
        let file = read_landing_file(body.as_bytes()).expect("rule reads without CI and update waits");
        assert_eq!(file.rules.first().expect("one rule").rule.pull_request, expected);
    }
}

#[test]
fn a_rule_without_pull_request_faults_each_asking_key() {
    let ci_fault = (7, "`ci`: a rule with pull_request = false asks no CI; CI runs on pull requests");
    let update_fault =
        (8, "`up_to_date`: a rule with pull_request = false asks no update; an update is a pull request's");
    for (ci, up_to_date, lines) in
        [(true, false, vec![ci_fault]), (false, true, vec![update_fault]), (true, true, vec![ci_fault, update_fault])]
    {
        let body = format!("{PULL_REQUEST_RULE}pull_request = false\nci = {ci}\nup_to_date = {up_to_date}\n");
        let expected: Vec<_> = lines.into_iter().map(|(line, why)| fault(line, why)).collect();
        assert_eq!(read_landing_file(body.as_bytes()).unwrap_err().as_ref(), expected, "{body}");
    }
}

#[test]
fn frozen_format_one_asks_for_review_and_omissions_leave_rules_to_the_caller() {
    let file = read_landing_file(FROZEN).expect("the frozen format reads");
    assert_eq!(file.rules.as_ref(), [FileRule { line: 4, rule: review_rule() }]);
    assert_eq!(file.landing, ProjectLanding::default());
    assert!(landing_file_checks(&file, &LANDING_BOUNDS).is_empty());

    for (body, expected) in [
        (b"".as_slice(), ProjectLanding::default()),
        (
            b"[landing]\nbatch = 2\nflakes = { rerun = 1 }\n".as_slice(),
            ProjectLanding { batch: 2, flakes: Some(Flakes::Rerun(1)), ..ProjectLanding::default() },
        ),
    ] {
        let file = read_landing_file(body).unwrap();
        assert_eq!(file.landing, expected);
        assert!(file.rules.is_empty(), "the reader signals that the caller lays the stock rule");
        assert!(landing_file_checks(&file, &LANDING_BOUNDS).is_empty());
    }
}

#[test]
fn fabrig_landing_reads_with_repairs_on() {
    let source = br#"format = 1

[[rules]]
pattern = { segments = ["branch"], last = "exact", value = "main" }
enforce = true
ci = true
up_to_date = true
gates = []
approvals = []

[[rules]]
pattern = { segments = ["branch"], last = "open", value = "temper" }
enforce = true
ci = false
up_to_date = false
gates = []
approvals = []

[landing]
by = "turn"
batch = 4
sign_off = false
flakes = "none"
wait = "landed"
repairs = {}
"#;
    let file = read_landing_file(source).expect("fabrig's landing file reads");
    let [main, temper] = file.rules.as_ref() else { panic!("expected two fabrig landing rules: {:?}", file.rules) };
    assert_eq!(
        main.rule,
        LandingRule {
            pattern: GatePattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: GateLast::Exact(b"main".as_slice().into()),
            },
            enforce: true,
            ci: true,
            up_to_date: true,
            pull_request: true,
            gates: Box::default(),
            approvals: Box::default(),
            sets: Box::default(),
        },
    );
    assert_eq!(
        temper.rule,
        LandingRule {
            pattern: GatePattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: GateLast::Open(b"temper".as_slice().into()),
            },
            enforce: true,
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::default(),
            approvals: Box::default(),
            sets: Box::default(),
        },
    );
    assert_eq!(
        file.landing,
        ProjectLanding {
            by: LandingWay::Turn,
            batch: 4,
            temper_dir_sign_off: false,
            flakes: Some(Flakes::Never),
            wait: LandingWait::Landed,
            repairs: Some(RepairSettings { goals: 2, attempts: 2, deadline_ms: 86_400_000 }),
            ..ProjectLanding::default()
        },
    );
    let faults = landing_file_checks(&file, &LANDING_BOUNDS);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
#[expect(clippy::too_many_lines, reason = "the table pins each form fault's key and line")]
fn form_faults_name_the_key_and_line() {
    const CASES: &[(&str, u32, &str)] = &[
        ("\nformat = 0\n", 2, "format: a whole number from 1"),
        ("\nformat = 0x1\n", 2, "format: a whole number from 1"),
        ("format = '1'\n", 1, "format: a whole number from 1"),
        (
            "format = 2\nrules = []\n",
            1,
            "format 2; this temper-engine reads format 1: upgrade it, or write the file at format 1",
        ),
        ("\n\nrules = []\n", 3, "`rules`: at least one rule; leave it out for the stock's rules"),
        ("[rules]\n", 1, "`rules`: an array of tables"),
        ("rules = [\n 4\n]\n", 2, "`rules`: an array of tables"),
        ("\nretries = 1\n", 2, "unknown key `retries`"),
        ("landing = false\n", 1, "`landing`: a table"),
        ("[landing]\nby = 'merge'\n", 2, "`by`: \"queue\" or \"turn\""),
        ("[landing]\nbatch = 1.0\n", 2, "`batch`: a whole number from 1 to 65535"),
        ("[landing]\nsign_off = 'yes'\n", 2, "`sign_off`: true or false"),
        ("[landing]\nflakes = 'rerun'\n", 2, "`flakes`: \"none\" or an inline table { rerun = N }"),
        ("[landing]\nflakes = {}\n", 2, "`flakes` has no `rerun`"),
        ("[landing]\nflakes = { rerun = 2, retries = 1 }\n", 2, "unknown key `retries`"),
        ("[landing]\nwait = 'forever'\n", 2, "`wait`: \"cleared\" or \"landed\""),
        ("[landing.repairs]\n", 1, "`repairs`: an inline table"),
        ("[landing]\nrepairs = { retries = 1 }\n", 2, "unknown key `retries`"),
        ("[landing]\ncombine = 'merge'\n", 2, "`combine` is .temper/ways.toml's, in its [defaults]"),
        (
            "[landing]\nhook_timeout_max_seconds = 42\n",
            2,
            "`hook_timeout_max_seconds`: moved to the deployment's limit forge.hook_timeout_max_ms (temper-limits)",
        ),
        (
            "[landing]\nlive_copies_per_person = 1\n",
            2,
            "`live_copies_per_person`: moved to the deployment's limit forge.live_copies_per_person (temper-limits)",
        ),
        ("[landing]\ntemper_dir_sign_off = false\n", 2, "`temper_dir_sign_off` is `sign_off` here"),
    ];
    for &(body, line, why) in CASES {
        assert_eq!(read_landing_file(body.as_bytes()).unwrap_err().as_ref(), [fault(line, why)], "{body}");
    }
    for key in
        ["prepare", "key", "pins", "dependencies_join", "suspects", "red_pauses", "findings", "questions_on_forge"]
    {
        let body = format!("[landing]\n{key} = true\n");
        assert_eq!(
            read_landing_file(body.as_bytes()).unwrap_err().as_ref(),
            [fault(2, &format!("unknown key `{key}`"))]
        );
    }
    for key in ["pattern", "enforce", "ci", "up_to_date"] {
        let body = RULE.lines().filter(|row| !row.starts_with(key)).collect::<Vec<_>>().join("\n");
        assert_eq!(
            read_landing_file(body.as_bytes()).unwrap_err().as_ref(),
            [fault(1, &format!("`[[rules]]` has no `{key}`"))]
        );
    }
    for (from, to, line, why) in [
        ("enforce = true", "enforce = 2", 3, "`enforce`: true or false"),
        ("ci = false", "ci = 'false'", 4, "`ci`: true or false"),
        ("up_to_date = true", "up_to_date = 2", 5, "`up_to_date`: true or false"),
        ("segments = ['branch']", "segments = 'branch'", 2, "`segments`: an array of texts"),
        ("segments = ['branch']", "segments = [true]", 2, "`segments`: an array of texts"),
        ("segments = ['branch'], ", "", 2, "`pattern` has no `segments`"),
        ("last = 'exact'", "last = 'fixed'", 2, "`last`: \"exact\" or \"open\""),
        ("last = 'exact', ", "", 2, "`pattern` has no `last`"),
        (", value = 'main'", "", 2, "`pattern` has no `value`"),
        ("value = 'main'", "value = 1", 2, "`value`: text"),
        ("value = 'main'", "value = 'main', retries = 1", 2, "unknown key `retries`"),
        (
            "pattern = { segments = ['branch'], last = 'exact', value = 'main' }",
            "pattern = 1",
            2,
            "`pattern`: an inline table",
        ),
    ] {
        let body = RULE.replace(from, to);
        assert_eq!(read_landing_file(body.as_bytes()).unwrap_err().as_ref(), [fault(line, why)], "{body}");
    }
    for (row, why) in [
        ("pull_request = 'yes'", "`pull_request`: true or false"),
        ("retries = 1", "unknown key `retries`"),
        ("sets = []", "`sets`: a landing rule names no path set: rules by path are written in .temper/ways.toml"),
        ("gates = false", "`gates`: an array of inline tables"),
        ("gates = ['one']", "`gates`: an array of inline tables"),
        ("[[rules.gates]]", "`gates`: an array of inline tables"),
        ("gates = [{ blocking = true, freshness = 'clean' }]", "`gates` has no `number`"),
        ("gates = [{ number = 1, freshness = 'clean' }]", "`gates` has no `blocking`"),
        ("gates = [{ number = 1, blocking = true }]", "`gates` has no `freshness`"),
        ("gates = [{ number = 1, blocking = 2, freshness = 'clean' }]", "`blocking`: true or false"),
        ("gates = [{ number = 1, blocking = true, freshness = 'clear' }]", "`freshness`: \"exact\" or \"clean\""),
        ("gates = [{ number = 1, blocking = true, freshness = 'exact', retries = 1 }]", "unknown key `retries`"),
        ("approvals = false", "`approvals`: an array of inline tables"),
        ("approvals = [1]", "`approvals`: an array of inline tables"),
        ("approvals = [{ people = 1, freshness = 'clean' }]", "`approvals` has no `role`"),
        ("approvals = [{ role = 1, freshness = 'clean' }]", "`approvals` has no `people`"),
        ("approvals = [{ role = 1, people = 1 }]", "`approvals` has no `freshness`"),
        ("approvals = [{ role = 1, people = 1, freshness = 1 }]", "`freshness`: \"exact\" or \"clean\""),
        ("approvals = [{ role = 1, people = 1, freshness = 'exact', retries = 1 }]", "unknown key `retries`"),
    ] {
        let body = format!("{RULE}{row}\n");
        assert_eq!(read_landing_file(body.as_bytes()).unwrap_err().as_ref(), [fault(6, why)], "{body}");
    }

    let at_bound = vec![b' '; 65_536];
    assert!(read_landing_file(&at_bound).expect("a full-size blank file reads").rules.is_empty());
    let past_bound = vec![b' '; 65_537];
    assert_eq!(
        read_landing_file(&past_bound).unwrap_err().as_ref(),
        [fault(1, "past what temper reads, 65,536 bytes")]
    );
    assert_eq!(read_landing_file(b"\xff").unwrap_err().as_ref(), [fault(1, "not UTF-8")]);

    let body = b"[landing]\nwait = 'never'\nretries = 1\nbatch = 0\n";
    assert_eq!(
        read_landing_file(body).unwrap_err().as_ref(),
        [
            fault(2, "`wait`: \"cleared\" or \"landed\""),
            fault(3, "unknown key `retries`"),
            fault(4, "`batch`: a whole number from 1 to 65535")
        ]
    );
}

#[test]
fn numeric_members_read_at_their_own_bounds_without_truncating() {
    for (batch, attempts, retries, timeout, verification, idle, goals, tries, deadline, n) in [
        (1, 1, 0, 60_000, 0, 3_600, 1, 1, 3_600_000, 0),
        (u16::MAX, u8::MAX, u8::MAX, 86_400_000, 9_223_372_036_854_775_807, 31_536_000, 16, 8, 604_800_000, u32::MAX),
    ] {
        let body = format!(
            "{RULE}gates = [{{ number = {n}, blocking = false, freshness = 'exact' }}]\n\
             approvals = [{{ role = {n}, people = {n}, freshness = 'clean' }}]\n\
             [landing]\nbatch = {batch}\nlanding_attempts = {attempts}\ngate_retries = {retries}\n\
             tier_retries = {retries}\ngate_timeout_ms = {timeout}\nverification_bound_ms = {verification}\n\
             copy_idle_ask_seconds = {idle}\nwait = 'landed'\nflakes = {{ rerun = {n} }}\n\
             repairs = {{ repair_goals = {goals}, repair_attempts = {tries}, repair_deadline_ms = {deadline} }}\n"
        );
        let file = read_landing_file(body.as_bytes()).unwrap();
        assert_eq!(
            file.rules[0].rule.gates.as_ref(),
            [RuleGate { number: n, blocking: false, freshness: JudgeFreshness::Exact }]
        );
        assert_eq!(
            file.rules[0].rule.approvals.as_ref(),
            [RuleApproval { role: n, people: n, freshness: JudgeFreshness::Clean }]
        );
        assert_eq!(
            file.landing,
            ProjectLanding {
                batch,
                landing_attempts: attempts,
                gate_retries: retries,
                tier_retries: retries,
                gate_timeout_ms: timeout,
                verification_bound_ms: verification,
                copy_idle_ask_seconds: idle,
                wait: LandingWait::Landed,
                flakes: Some(Flakes::Rerun(n)),
                repairs: Some(RepairSettings { goals, attempts: tries, deadline_ms: deadline }),
                ..ProjectLanding::default()
            }
        );
    }
    for (row, key, why) in [
        ("batch = 65536", "batch", "from 1 to 65535"),
        ("landing_attempts = 0", "landing_attempts", "from 1 to 255"),
        ("landing_attempts = 256", "landing_attempts", "from 1 to 255"),
        ("gate_retries = -1", "gate_retries", "from 0 to 255"),
        ("gate_retries = 256", "gate_retries", "from 0 to 255"),
        ("tier_retries = -1", "tier_retries", "from 0 to 255"),
        ("tier_retries = 256", "tier_retries", "from 0 to 255"),
        ("gate_timeout_ms = 59999", "gate_timeout_ms", "from 60000 to 86400000"),
        ("gate_timeout_ms = 86400001", "gate_timeout_ms", "from 60000 to 86400000"),
        ("verification_bound_ms = -1", "verification_bound_ms", "from 0"),
        ("copy_idle_ask_seconds = 3599", "copy_idle_ask_seconds", "from 3600 to 31536000"),
        ("copy_idle_ask_seconds = 31536001", "copy_idle_ask_seconds", "from 3600 to 31536000"),
        ("repairs = { repair_goals = 0 }", "repair_goals", "from 1 to 16"),
        ("repairs = { repair_goals = 17 }", "repair_goals", "from 1 to 16"),
        ("repairs = { repair_attempts = 0 }", "repair_attempts", "from 1 to 8"),
        ("repairs = { repair_attempts = 9 }", "repair_attempts", "from 1 to 8"),
        ("repairs = { repair_deadline_ms = 3599999 }", "repair_deadline_ms", "from 3600000 to 604800000"),
        ("repairs = { repair_deadline_ms = 604800001 }", "repair_deadline_ms", "from 3600000 to 604800000"),
        ("flakes = { rerun = -1 }", "rerun", "from 0 to 4294967295"),
        ("flakes = { rerun = 4294967296 }", "rerun", "from 0 to 4294967295"),
    ] {
        let body = format!("[landing]\n{row}\n");
        assert_eq!(
            read_landing_file(body.as_bytes()).unwrap_err().as_ref(),
            [fault(2, &format!("`{key}`: a whole number {why}"))]
        );
    }
    assert_eq!(
        read_landing_file(b"[landing]\nverification_bound_ms = 9223372036854775808\n").unwrap_err().as_ref(),
        [fault(2, "a TOML value is outside its range")]
    );
    for (row, key) in [
        ("gates = [{ number = 4294967296, blocking = true, freshness = 'exact' }]", "number"),
        ("approvals = [{ role = 4294967296, people = 1, freshness = 'exact' }]", "role"),
        ("approvals = [{ role = 0, people = 4294967296, freshness = 'exact' }]", "people"),
    ] {
        let body = format!("{RULE}{row}\n");
        assert_eq!(
            read_landing_file(body.as_bytes()).unwrap_err().as_ref(),
            [fault(6, &format!("`{key}`: a whole number from 0 to 4294967295"))]
        );
    }
}

#[test]
fn deployment_figures_and_rule_checks_fault_in_file_order() {
    let body = format!(
        "[landing]\nflakes = {{ rerun = 2 }}\nbatch = 4\nwait = 'landed'\nrepairs = {{}}\n\
        {RULE}gates = [{{ number = 1, blocking = true, freshness = 'exact' }}, {{ number = 0, blocking = false, freshness = 'clean' }}]\n\
        approvals = [{{ role = 2, people = 1, freshness = 'clean' }}]\n{RULE}"
    );
    let file = read_landing_file(body.as_bytes()).unwrap();
    let bounds = Bounds { landing_rules: 2, segments: 1, segment_bytes: 6, ..LANDING_BOUNDS };
    assert!(landing_file_checks(&file, &bounds).is_empty());
    assert_eq!(file.landing.repairs, Some(RepairSettings { goals: 2, attempts: 2, deadline_ms: 86_400_000 }));
    let lower = Bounds {
        landing_rules: 1,
        landing_members: 3,
        rerun_processes: 1,
        gates: 1,
        roles: 2,
        segment_bytes: 5,
        ..bounds
    };
    assert_eq!(
        landing_file_checks(&file, &lower).as_ref(),
        [
            fault(2, "`flakes`: 2 is past this deployment's checkout.rerun_processes, 1"),
            fault(3, "`batch`: 4 is past this deployment's forge.landing_members, 3"),
            fault(6, "`pattern`: a segment or value is past the pattern bound of 5 bytes"),
            fault(6, "`gates`: 2 is past this deployment's forge.change_policy.gates, 1"),
            fault(6, "`approvals`: role 2 must be below authority.roles, 2"),
            fault(13, "`rules`: 2 is past this deployment's forge.landing_rules, 1"),
            fault(13, "`pattern`: a segment or value is past the pattern bound of 5 bytes"),
        ]
    );
    for (body, line, why) in [
        (
            RULE.replace("['branch']", "['branch', 'extra']"),
            1,
            "`pattern`: 2 is past this deployment's authority.segments, 1",
        ),
        (RULE.replace("'main'", "'1234567'"), 1, "`pattern`: a segment or value is past the pattern bound of 6 bytes"),
        (
            RULE.replace("['branch']", "[]"),
            1,
            "`pattern`: a landing branch pattern starts with \"branch\" or \"forge\"",
        ),
        (
            format!(
                "{RULE}gates = [{{ number = 1, blocking = true, freshness = 'exact' }}, {{ number = 1, blocking = false, freshness = 'clean' }}]\n"
            ),
            1,
            "`gates`: gate 1 is given twice",
        ),
        (
            format!(
                "{RULE}approvals = [{{ role = 1, people = 1, freshness = 'exact' }}, {{ role = 1, people = 1, freshness = 'clean' }}]\n"
            ),
            1,
            "`approvals`: role 1 is given twice",
        ),
        (
            format!("{RULE}approvals = [{{ role = 0, people = 0, freshness = 'exact' }}]\n"),
            1,
            "`approvals`: role 0 needs at least one person",
        ),
        ("[landing]\nrepairs = {}\n".to_owned(), 2, "`repairs`: needs wait landed"),
        (
            format!(
                "{RULE}approvals = [\
            {{ role = 0, people = 1, freshness = 'clean' }},\
            {{ role = 1, people = 1, freshness = 'clean' }},\
            {{ role = 2, people = 1, freshness = 'clean' }},\
            {{ role = 2, people = 1, freshness = 'exact' }}]\n"
            ),
            1,
            "`approvals`: 4 is past this deployment's authority.roles, 3",
        ),
    ] {
        let file = read_landing_file(body.as_bytes()).unwrap();
        assert_eq!(landing_file_checks(&file, &bounds).as_ref(), [fault(line, why)], "{body}");
    }
}
