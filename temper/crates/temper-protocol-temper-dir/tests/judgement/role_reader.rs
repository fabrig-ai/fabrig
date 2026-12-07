//! Role file values and their spec words (temper/docs/design/protocol/role-file.md, 2, 4–6).
use super::{BAD_FORMAT, NEWER, shown};
use skein_lib::{Duration, Wall};
use temper_protocol_temper_dir::{RoleLines, read_role_file};
use temper_protocol_ways::{GrantValue, read_grant, read_hears, write_hears};

const PATH: &str = ".temper/roles/triager.toml";
const BASE: &str = "# A role\ncharter = 'triager'\nbrief = 'Triage.'\nbudget = '25'\n";
const CHARTER_FORM: &str = "`charter`: a name of 1 to 32 lowercase letters, digits and `-`, from a letter";
const BRIEF_FORM: &str = "`brief`: 1 to 65,536 bytes of UTF-8 text";
const BUDGET_FORM: &str = "`budget`: an amount with at most two decimals, as \"130\" or \"1.25\"";
const CADENCE_FORM: &str = "`cadence`: a string TIME/PERIOD, as \"2026-12-14T06:00Z/7d\"";
const TIME_FORM: &str = "`cadence`: TIME is a UTC minute, as 2026-12-14T06:00Z";
const PERIOD_FORM: &str = "`cadence`: PERIOD is a whole number then `h` or `d`, from 1 hour to 366 days";
const HEARS_ARRAY: &str = "`hears`: an array of at most 4 topic strings";
const HEARS_FORM: &str = "`hears`: `Hears:` needs landings REPOSITORY BRANCH [PATH]..., ci REPOSITORY HEAD, pull REPOSITORY NUMBER, or participation REPOSITORY NUMBER";
const WAYS_ARRAY: &str = "`ways`: an array of 1 to 16 way names";
const SET_ARRAY: &str = "`may_set`: an array of 1 to 8 value names";
const TIGHTEN_ARRAY: &str = "`may_tighten`: an array of 1 to 8 value names";

const CASES: &[(&str, &str, u32, &str)] = &[
    ("", "brief = 'Triage.'\nbudget = '25'", 1, "no `charter`: name a charter of .temper/charters/"),
    ("", "charter = 'triager'\nbudget = '25'", 1, "no `brief`: write the role's brief"),
    ("", "charter = 'triager'\nbrief = 'Triage.'", 1, "no `budget`: name a budget per period"),
    (BASE, "bogus = 2", 5, "unknown key `bogus`"),
    (BASE, "\nperson = 2", 6, "unknown key `person`: a role's person is the project's owner with the lowest number"),
    (BASE, "format = 0", 5, BAD_FORMAT),
    (BASE, "format = '1'", 5, BAD_FORMAT),
    (BASE, "format = 0x1", 5, BAD_FORMAT),
    (BASE, "\nperson = 2\nformat = 2", 7, NEWER),
    (BASE, "\nways = ?", 6, "does not parse as TOML"),
    (BASE, "budget = '26'", 5, "a TOML key is defined twice"),
    ("", "brief = 'Triage.'\ncharter = 2\nbudget = '25'", 2, CHARTER_FORM),
    ("", "brief = 'Triage.'\ncharter = 'Triager'\nbudget = '25'", 2, CHARTER_FORM),
    ("", "charter = 'triager'\nbrief = []\nbudget = '25'", 2, BRIEF_FORM),
    ("", "charter = 'triager'\nbrief = ''\nbudget = '25'", 2, BRIEF_FORM),
    ("", "charter = 'triager'\nbrief = 'Triage.'\n\nbudget = 25", 4, BUDGET_FORM),
    ("", "charter = 'triager'\nbrief = 'Triage.'\n\nbudget = '12.345'", 4, BUDGET_FORM),
    ("", "charter = 'triager'\nbrief = 'Triage.'\n\nbudget = '184467440737095516.16'", 4, BUDGET_FORM),
    ("", "charter = 'triager'\nbrief = 'Triage.'\n\nbudget = '0.00'", 4, "`budget`: an amount above 0"),
    (BASE, "cadence = 2026-12-14T06:00:00Z", 5, CADENCE_FORM),
    (BASE, "cadence = '7d'", 5, CADENCE_FORM),
    (BASE, "cadence = '2026-12-14T06:00+00:00/7d'", 5, TIME_FORM),
    (BASE, "cadence = '2026-02-29T06:00Z/7d'", 5, TIME_FORM),
    (BASE, "cadence = '1969-12-31T23:59Z/1h'", 5, TIME_FORM),
    (BASE, "cadence = '9999-12-31T23:59Z/1h'", 5, TIME_FORM),
    (BASE, "cadence = '2026-12-14T06:00Z/60m'", 5, PERIOD_FORM),
    (BASE, "cadence = '2026-12-14T06:00Z/1.5h'", 5, PERIOD_FORM),
    (BASE, "cadence = '2026-12-14T06:00Z/0h'", 5, PERIOD_FORM),
    (BASE, "cadence = '2026-12-14T06:00Z/367d'", 5, PERIOD_FORM),
    (BASE, "hears = false", 5, HEARS_ARRAY),
    (BASE, "hears = [\n 2,\n]", 5, HEARS_ARRAY),
    (BASE, "hears = ['pull a/b 1', 'pull a/b 2', 'pull a/b 3', 'pull a/b 4', 'pull a/b 5']", 5, HEARS_ARRAY),
    (BASE, "hears = ['landings a b main']", 5, HEARS_FORM),
    (BASE, "hears = ['pull acme/shop 3', 'pull acme/shop 03']", 5, "`hears` names `pull acme/shop 03` twice"),
    (BASE, "ways = 'change'", 5, WAYS_ARRAY),
    (BASE, "ways = [false]", 5, WAYS_ARRAY),
    (BASE, "ways = ['a','b','c','d','e','f','g','h','i','j','k','l','m','n','o','p','q']", 5, WAYS_ARRAY),
    (BASE, "ways = []", 5, "`ways`: 1 to 16 ways"),
    (
        BASE,
        "ways = ['change, goal']",
        5,
        "`ways`: `change, goal` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
    ),
    (BASE, "ways = ['change', 'change']", 5, "`ways` names `change` twice"),
    (BASE, "ways = ['change']\nmay_set = 1", 6, SET_ARRAY),
    (BASE, "ways = ['change']\nmay_set = [1]", 6, SET_ARRAY),
    (BASE, "ways = ['change']\nmay_set = []", 6, "`may_set`: 1 to 8 values"),
    (
        BASE,
        "ways = ['change']\nmay_set = ['ci','up_to_date','approvals','llm','producer','priority','deadline','questions','bogus']",
        6,
        SET_ARRAY,
    ),
    (BASE, "ways = ['change']\nmay_set = ['bogus']", 6, "`may_set` names unknown value `bogus`"),
    (BASE, "ways = ['change']\nmay_set = ['ci', 'ci']", 6, "`may_set` names `ci` twice"),
    (BASE, "ways = ['change']\nmay_tighten = false", 6, TIGHTEN_ARRAY),
    (BASE, "ways = ['change']\nmay_tighten = [true]", 6, TIGHTEN_ARRAY),
    (BASE, "ways = ['change']\nmay_tighten = ['ci','a','b','c','d','e','f','g','h']", 6, TIGHTEN_ARRAY),
    (BASE, "ways = ['change']\nmay_tighten = []", 6, "`may_tighten`: 1 to 8 values"),
    (BASE, "ways = ['change']\n\nmay_tighten = ['llm']", 7, "`may_tighten` names `llm`, which only `may_set` gives"),
    (
        BASE,
        "ways = ['change']\nmay_set = ['ci']\nmay_tighten = ['ci']",
        7,
        "`may_tighten` names `ci`, which `may_set` already names",
    ),
    (BASE, "may_set = ['llm']", 5, "`may_set` without `ways`: a role sets values only in the ways it may start"),
    (BASE, "may_tighten = ['ci']", 5, "`may_tighten` without `ways`: a role sets values only in the ways it may start"),
    (
        "",
        "charter = 'triager'\nbudget = '25'\n\n\n\n\n\n\nbrief = '''\nFirst line\nSecond line\nWays: change\n'''\n",
        9,
        "`brief`: its line 3 is a grant's `Ways:`; name the ways in `ways`",
    ),
    (
        "",
        "charter = 'triager'\nbudget = '25'\nbrief = 'May set:'",
        3,
        "`brief`: its line 1 is a grant's `May set:`; name the values in `may_set`",
    ),
    (
        "",
        "charter = 'triager'\nbudget = '25'\nbrief = 'May tighten:'",
        3,
        "`brief`: its line 1 is a grant's `May tighten:`; name the values in `may_tighten`",
    ),
    (
        "",
        "charter = 'triager'\nbudget = '25'\nbrief = 'Hears:'",
        3,
        "`brief`: its line 1 is a topic's `Hears:`; name the topics in `hears`",
    ),
];

#[test]
fn role_file_faults_name_the_key_and_line() {
    for &(before, text, line, why) in CASES {
        let source = format!("{before}{text}\n");
        let faults = read_role_file(b"triager", source.as_bytes()).expect_err(&source);
        assert_eq!(faults.iter().map(shown).collect::<Vec<_>>(), [format!("{PATH}:{line}: {why}")], "{source}");
    }
    let bad_bytes = [BASE.as_bytes(), b"# \xff\n"].concat();
    let oversized = format!("{BASE}#{}", "x".repeat(65_536));
    for (bytes, why) in [
        (bad_bytes.as_slice(), format!("{PATH}:5: not UTF-8")),
        (oversized.as_bytes(), format!("{PATH}:1: past what temper reads, 65,536 bytes")),
    ] {
        let faults = read_role_file(b"triager", bytes).expect_err("bounded TOML input");
        assert_eq!(faults.iter().map(shown).collect::<Vec<_>>(), [why]);
    }
}

#[test]
fn format_one_role_fixture_is_pinned() {
    let bytes = include_bytes!("../../formats/roles/1/.temper/roles/triager.toml");
    let role = read_role_file(b"triager", bytes).expect("format 1 without a format key");
    assert_eq!(role.name.as_ref(), b"triager");
    assert_eq!(role.charter.as_ref(), b"triager");
    assert_eq!(role.budget, 1250);
    let cadence = role.cadence.expect("fixture cadence");
    assert_eq!(cadence.anchor, Wall::from_nanos(1_797_228_000_000_000_000));
    assert_eq!(cadence.period, Duration::from_secs(604_800));
    assert_eq!(
        role.lines,
        RoleLines {
            format: 0,
            charter: 2,
            budget: 3,
            cadence: 4,
            ways: 5,
            may_set: 6,
            may_tighten: 7,
            hears: 8,
            brief: 9
        }
    );
    assert_eq!(
        role.spec.as_ref(),
        concat!(
            "Write a \"résumé\" of unclaimed findings.\nSay who now owns them.\n\n",
            "Ways: change, goal\nMay set: priority, deadline\nMay tighten: approvals, ci\n",
            "Hears: landings acme/shop main\nHears: pull acme/shop 42\n",
        )
        .as_bytes()
    );
}

#[test]
fn spec_words_round_trip_with_and_without_grant_and_topics() {
    const GRANT: &str = "ways = ['land', 'change']\nmay_set = ['priority']\nmay_tighten = ['approvals']\n";
    const GRANT_WORDS: &str = "Ways: land, change\nMay set: priority\nMay tighten: approvals\n";
    const HEARS: &str = "hears = ['landings acme/shop main src/', 'pull acme/shop 42']\n";
    const HEARS_WORDS: &str = "Hears: landings acme/shop main src/\nHears: pull acme/shop 42\n";
    for trail in ["", "\\n\\n"] {
        for (fields, extra) in [
            (String::new(), String::new()),
            (GRANT.to_owned(), format!("\n\n{GRANT_WORDS}")),
            (HEARS.to_owned(), format!("\n\n{HEARS_WORDS}")),
            (format!("{HEARS}{GRANT}"), format!("\n\n{GRANT_WORDS}{HEARS_WORDS}")),
        ] {
            let text =
                format!("format = 1\ncharter = 'triager'\nbudget = '0.01'\nbrief = \"Triage.  {trail}\"\n{fields}");
            let role = read_role_file(b"triager", text.as_bytes()).expect(&text);
            assert_eq!(role.lines.format, 1);
            assert_eq!(role.budget, 1);
            assert_eq!(role.cadence, None);
            assert_eq!(role.spec.as_ref(), format!("Triage.  {extra}").as_bytes());
            let grant = read_grant(&role.spec).unwrap();
            assert_eq!(grant, role.grant);
            if let Some(grant) = grant {
                assert_eq!(grant.ways.as_ref(), [b"land".as_slice().into(), b"change".as_slice().into()]);
                assert_eq!(grant.gives(GrantValue::Priority), Some(false));
                assert_eq!(grant.gives(GrantValue::Approvals), Some(true));
            }
            let hears = read_hears(&role.spec);
            assert!(hears.fault.is_none());
            let expected = if fields.contains(HEARS) { HEARS_WORDS } else { "" };
            assert_eq!(write_hears(&hears.topics).as_ref(), expected.as_bytes());
        }
    }
}
