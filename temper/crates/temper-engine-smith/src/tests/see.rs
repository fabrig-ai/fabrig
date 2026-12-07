//! Tokens, whole texts and bounded parts (domain/agent/ask-temper.md, 1).
#![expect(
    clippy::disallowed_methods,
    reason = "test fixtures reconstruct UTF-8 parts and decode their decimal offsets"
)]
#![expect(clippy::disallowed_types, reason = "test fixtures join expected text in strings")]
use super::decided;
use crate::{ADDRESSES, SEE_PART, see_answer};
use jig_domain_core::{
    documents as d,
    reads::{Cursor, Scope},
    settings::Setting,
};
use skein_lib::List;
use temper_engine_domain::ways::{GalleryKind, GalleryRow, PathRules, WayRow, WaysDocument};
use temper_engine_domain::{SeeAnswer, SeeGroup, SeePage, Tool};
use temper_engine_domain_forge::CopyExitKind;

fn rendered(line: &str, from: u32, answer: SeeAnswer, maximum: u32) -> (String, bool) {
    let (body, error) =
        see_answer(line.as_bytes(), from, None, &answer, &[], maximum, crate::ForgeReadBounds::STOCK).into_parts();
    assert!(body.len() <= usize::try_from(maximum).unwrap());
    (String::from_utf8(body.into_vec()).unwrap(), error)
}

fn person(read: temper_engine_domain::SeeRead) -> SeeAnswer {
    SeeAnswer::Person(Box::new(temper_engine_domain::SeePerson {
        read,
        names: temper_engine_domain::SeeNames {
            project: temper_engine_domain::SeeName { number: 7, name: b"Shop".as_slice().into() },
            people: Box::new([]),
            charters: Box::new([]),
        },
    }))
}

#[test]
fn tokens_round_trip_and_malformed_tokens_stay_unknown() {
    for (line, from, token) in [
        ("settings policy 1", 6120, "settings+policy+1@6120"),
        ("a+b@c%d", 1, "a%2Bb%40c%25d@1"),
        ("settings charter-words 4", 12, "settings+charter-words+4@12"),
        ("settings project-areas", 12, "settings+project-areas@12"),
        ("settings project-triager", 12, "settings+project-triager@12"),
        ("settings project-status-agent", 12, "settings+project-status-agent@12"),
    ] {
        assert_eq!(crate::see::token(line.as_bytes(), from, None).unwrap().as_ref(), token.as_bytes());
        let input = format!(r#"{{"address":"more {token}"}}"#);
        assert_eq!(
            decided(b"see", input.as_bytes()).unwrap().tool,
            Tool::See { line: line.as_bytes().into(), from, page: None }
        );
    }
    assert_eq!(
        decided(b"see", br#"{"address":"more\tsettings+policy+1@6120"}"#).unwrap().tool,
        Tool::See { line: b"settings policy 1".as_slice().into(), from: 6120, page: None }
    );
    assert_eq!(
        decided(b"see", br#"{"address":" settings  policy 1 "}"#).unwrap().tool,
        Tool::See { line: b"settings  policy 1".as_slice().into(), from: 0, page: None }
    );
    for token in
        ["a", "a@", "a@4294967296", "a%20b@1", "a%@1", "a%2b@1", "+a@1", "a+@1", "a++b@1", "@1", "a@-1", "a@1@2"]
    {
        let line = format!("more {token}");
        let input = format!(r#"{{"address":"{line}"}}"#);
        assert_eq!(
            decided(b"see", input.as_bytes()).unwrap().tool,
            Tool::See { line: line.as_bytes().into(), from: 0, page: None },
            "{token}"
        );
    }
}

pub(super) fn task_cursor(group: SeeGroup, order: d::QueryOrder) -> Cursor {
    let query = d::TaskQuery {
        parts: List::uncapped(),
        project: Some(7),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: (group == SeeGroup::Ended).then_some(d::PhaseClass::Ended),
        executor: None,
        tracked: (order != d::QueryOrder::Activity).then_some(true),
        work_roots: false,
        order,
    };
    let scope = Scope::Tasks { query };
    if group == SeeGroup::Ended {
        Cursor::Store { scope, after: None }
    } else {
        Cursor::Live { scope, after: d::Cursor::Number { number: 12 }, store_after: None }
    }
}

pub(super) fn cursor_hex(cursor: &Cursor) -> String {
    use core::fmt::Write as _;
    let mut hex = String::new();
    for byte in jig_protocol_engine_clients::translate::encode(cursor, 1_024).unwrap() {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

#[test]
fn page_tokens_round_trip_and_reject_bad_groups_and_hex() {
    let cursor = task_cursor(SeeGroup::Ended, d::QueryOrder::Ended);
    let hex = cursor_hex(&cursor);
    let token = format!("goals+ended@0.e{hex}");
    assert_eq!(
        crate::see::token(b"goals ended", 0, Some((SeeGroup::Ended, &cursor))).unwrap().as_ref(),
        token.as_bytes()
    );
    let input = format!(r#"{{"address":"more {token}"}}"#);
    assert_eq!(
        decided(b"see", input.as_bytes()).unwrap().tool,
        Tool::See {
            line: b"goals ended".as_slice().into(),
            from: 0,
            page: Some(SeePage { group: SeeGroup::Ended, cursor })
        }
    );
    assert_ne!(hex, hex.to_ascii_uppercase());
    for token in [
        format!("goals+ended@0.e{hex}0"),
        format!("goals+ended@0.e{}", hex.to_ascii_uppercase()),
        format!("goals+ended@0.x{hex}"),
        format!("goals+ended@0.l{hex}"),
        format!("settings@0.e{hex}"),
        "goals+ended@0.e0000".to_owned(),
    ] {
        let line = format!("more {token}");
        let input = format!(r#"{{"address":"{line}"}}"#);
        assert_eq!(
            decided(b"see", input.as_bytes()).unwrap().tool,
            Tool::See { line: line.as_bytes().into(), from: 0, page: None },
            "{token}"
        );
    }
}

#[test]
fn a_cursor_too_long_for_see_has_no_next_token() {
    use jig_domain_core::reads::{Answer, EndedGroup, TaskPage};
    let cursor = Cursor::Store {
        scope: Scope::ScopedNotes {
            scope: jig_domain_core::notes::Scope::Goal { project: 7, goal: 12 },
            description: Some(Box::new([b'x'; 300])),
        },
        after: None,
    };
    assert!(format!("more goals+ended@0.e{}", cursor_hex(&cursor)).len() > 512);
    let answer = person(temper_engine_domain::SeeRead::Goals {
        ended: true,
        goals: Answer::Tasks(Box::new(TaskPage {
            ended_mark: 0,
            live: List::uncapped(),
            live_next: None,
            ended: EndedGroup::Rows { rows: List::uncapped(), next: Some(cursor), cut: false },
        })),
        reports: Answer::None(jig_domain_core::reads::Why::Busy),
    });
    let (body, error) = rendered("goals ended", 0, answer, 20_000);
    assert!(!error);
    assert!(body.lines().next().unwrap().contains("the rest cannot be read on from here"), "{body}");
    assert!(!body.contains("more:"), "{body}");
}

#[test]
fn a_text_cut_reads_the_same_page_before_going_to_the_next_page() {
    let current = SeePage { group: SeeGroup::Ended, cursor: task_cursor(SeeGroup::Ended, d::QueryOrder::Ended) };
    let text = "an ended goal\n".repeat(500);
    let next_page = b"a different page";
    let (body, error) = crate::see::page(
        b"goals ended",
        0,
        Some(&current),
        text.as_bytes(),
        Some(next_page),
        "task N · goals".as_bytes(),
        20_000,
    )
    .into_parts();
    assert!(!error);
    let (part, footer) = core::str::from_utf8(&body).unwrap().split_once("more: ").unwrap();
    assert!(!part.is_empty() && part.len() < text.len());
    let from = u32::try_from(part.len()).unwrap();
    let (token, following) = footer.split_once('\n').unwrap();
    let input = format!(r#"{{"address":"more {token}"}}"#);
    assert_eq!(following, "see: task N · goals\n");
    assert_eq!(
        decided(b"see", input.as_bytes()).unwrap().tool,
        Tool::See { line: b"goals ended".as_slice().into(), from, page: Some(current.clone()) }
    );
    let (body, error) = crate::see::page(
        b"goals ended",
        from,
        Some(&current),
        text.as_bytes(),
        Some(next_page),
        "task N · goals".as_bytes(),
        20_000,
    )
    .into_parts();
    assert!(!error);
    assert_eq!(
        core::str::from_utf8(&body).unwrap(),
        format!("{}more: a different page\nsee: task N · goals\n", &text[part.len()..])
    );
}

#[test]
fn parts_keep_lines_characters_offsets_and_the_reply_bound() {
    let long = "short line\n".repeat(700);
    let (body, error) =
        crate::see::page(b"help settings", 0, None, long.as_bytes(), None, b"help", 20_000).into_parts();
    assert!(!error);
    let text = core::str::from_utf8(&body).unwrap();
    let (part, tail) = text.split_once("more: ").unwrap();
    assert!(part.len() <= usize::try_from(SEE_PART).unwrap());
    assert!(part.ends_with('\n'));
    assert_eq!(part, &long[..part.len()]);
    assert!(tail.starts_with(&format!("help+settings@{}\n", part.len())));
    let (body, error) = crate::see::page(
        b"help settings",
        u32::try_from(part.len()).unwrap(),
        None,
        long.as_bytes(),
        None,
        b"help",
        20_000,
    )
    .into_parts();
    assert!(!error);
    assert!(core::str::from_utf8(&body).unwrap().starts_with(&long[part.len()..]));
    let long = format!("{}é{}", "x".repeat(6143), "z".repeat(100));
    let (body, error) = crate::see::page(b"file a/b x", 0, None, long.as_bytes(), None, b"help", 20_000).into_parts();
    assert!(!error);
    assert!(core::str::from_utf8(&body).unwrap().contains("more: file+a/b+x@6143\n"));
    let (body, error) =
        crate::see::page(b"file a/b x", 6144, None, long.as_bytes(), None, b"help", 20_000).into_parts();
    assert!(!error);
    assert!(body.starts_with(b"zz"));
    let (body, error) =
        crate::see::page(b"help", 0, None, b"one\ntwo\nthree\nfour\nfive\nsix\nseven\n", None, b"help NAME", 40)
            .into_parts();
    assert!(!error);
    assert!(body.len() <= 40);
    assert!(core::str::from_utf8(&body).unwrap().contains("more: help@"));
    assert!(body.ends_with(b"see: help NAME\n"));
    let (body, error) = crate::see::page(b"help", 0, None, long.as_bytes(), None, b"help NAME", 1).into_parts();
    assert!(error);
    assert!(body.len() <= 1);
    let short_lines = "x\n".repeat(100);
    let (body, error) =
        crate::see::page(b"help", 0, None, short_lines.as_bytes(), None, b"help NAME", 214).into_parts();
    assert!(!error, "{}", String::from_utf8_lossy(&body));
    assert!(body.len() <= 214);
    assert!(core::str::from_utf8(&body).unwrap().contains("more: help@"));
    for from in [3, 4] {
        let (body, error) = crate::see::page(b"help", from, None, b"abc", None, b"help NAME", 1000).into_parts();
        assert!(error);
        assert_eq!(
            body.as_ref(),
            format!("see help: nothing from byte {from}; see help reads it from its start.").as_bytes()
        );
    }
}

fn settings(answer: jig_domain_core::SettingsAnswer) -> SeeAnswer {
    SeeAnswer::Settings(Box::new(temper_engine_domain::SeeSettings {
        requested: match &answer {
            jig_domain_core::SettingsAnswer::Revision(_) => Some(1),
            jig_domain_core::SettingsAnswer::Inventory(_)
            | jig_domain_core::SettingsAnswer::Setting(_)
            | jig_domain_core::SettingsAnswer::Revisions(_)
            | jig_domain_core::SettingsAnswer::Unknown => None,
        },
        answer,
        repositories: Box::new([]),
        people: Box::new([]),
        forge_people: Box::new([]),
        offer: Box::new([]),
        application: None,
        project_landing_rule: None,
    }))
}

#[test]
fn see_reads_the_status_agent_and_names_following_addresses() {
    use jig_domain_core::{SettingsAnswer, reads::SettingDocument, settings::Value};
    use temper_engine_domain_forge::settings::{self as forge, StatusAgent};
    const PROJECT: u32 = 7;
    const ALLOWANCE: u32 = 20_000; // Fits the setting and its following addresses in one part.
    let answer = settings(SettingsAnswer::Setting(SettingDocument {
        project: None,
        overlay: None,
        setting: Setting::Application { kind: 23, scope: PROJECT, number: 1 },
        revision: 1,
        value: Some(Value::Application(crate::kinds::encode(&forge::Value::StatusAgent(StatusAgent { on: true })))),
        application: None,
        proposed: None,
    }));
    let (text, error) = rendered("settings project-status-agent", 0, answer, ALLOWANCE);
    assert!(!error, "{text}");
    assert!(text.starts_with("project-status-agent 7, revision 1\n"), "{text}");
    assert!(text.contains(r#"{"on":true}"#), "{text}");
    assert!(text.ends_with("see: settings · revisions · help settings-fields\n"), "{text}");
}

#[test]
fn see_settings_template_7_shows_its_cadence() {
    use jig_domain_core::{SettingsAnswer, Template, reads::SettingDocument, settings::Value, tasks};
    use skein_lib::{Duration, Wall};
    let answer = settings(SettingsAnswer::Setting(SettingDocument {
        project: None,
        overlay: None,
        setting: Setting::Template(7),
        revision: 1,
        value: Some(Value::Template(Box::new(Template {
            number: 7,
            name: Some(b"standing-role".as_slice().into()),
            shown: b"standing role".as_slice().into(),
            resources: Box::default(),
            executor: jig_domain_core::people::TemplateExecutor::Chosen,
            contract: tasks::Contract::Report { words: 1024 },
            budget: tasks::TemplateBudget::Given,
            deadline: tasks::TemplateDeadline::None,
            shallower: 1,
            tracked: None,
            flags: tasks::Flags { ended_by: tasks::EndedBy::Standing, listed: true, ..tasks::Flags::PLAIN },
            label: 3,
            grace: None,
            llm: None,
            cadence: Some(tasks::Cadence {
                anchor: Wall::from_nanos(1_796_623_200_000_000_000),
                period: Duration::from_secs(604_800),
            }),
        }))),
        application: None,
        proposed: None,
    }));
    let (text, error) = rendered("settings template 7", 0, answer, 20_000);
    assert!(!error, "{text}");
    assert!(text.contains(r#""cadence":{"anchor_ms":1796623200000,"period_ms":604800000}"#), "{text}");
    assert!(text.contains("\ncadence: every 7d from 2026-12-07T06:00Z\n"), "{text}");
}

#[test]
fn an_unknown_deployment_landing_rule_names_the_project_read_only_when_held() {
    for (project_landing_rule, expected) in [
        (
            Some(1),
            "see settings landing-rule 1: not read: the deployment has no landing rule 1; this project's is settings landing-rule 1 project",
        ),
        (
            None,
            "see settings landing-rule 1: not read: no such setting. This says nothing about the settings: see settings lists them.",
        ),
    ] {
        let mut answer = settings(jig_domain_core::SettingsAnswer::Unknown);
        let SeeAnswer::Settings(value) = &mut answer else { panic!("settings answer") };
        value.project_landing_rule = project_landing_rule;
        assert_eq!(rendered("settings landing-rule 1", 0, answer, 20_000), (expected.into(), true));
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one contract table covers the text and following addresses of each answer kind"
)]
fn errors_and_pages_use_the_address_form() {
    assert_eq!(
        rendered("goals ended", 0, SeeAnswer::NotRead(temper_engine_domain::SeeNotRead::PageGone), 20_000),
        ("see goals ended: not read: that page is gone; see goals ended reads the list from its start.".into(), true)
    );
    for (line, answer, expected, error) in [
        (
            "task 41 activity",
            person(temper_engine_domain::SeeRead::Activity {
                number: 41,
                activity: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Busy),
            }),
            "activity: not read\nsee: task N turn A.T · task N · task N tree\n".to_string(),
            false,
        ),
        (
            "task 41 turn 1.2",
            person(temper_engine_domain::SeeRead::Turn {
                number: 41,
                attempt: 1,
                turn: 2,
                read: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Busy),
            }),
            "turn 1.2 of task 41: not read\nsee: task N activity · task N\n".to_string(),
            false,
        ),
        (
            "changes",
            person(temper_engine_domain::SeeRead::Changes { changes: None, landings: None }),
            "changes of project 7, Shop: not read\nsee: change N · settings landing · ways\n".to_string(),
            false,
        ),
        ("bogus", SeeAnswer::Unknown, format!("see: no address bogus; addresses: {ADDRESSES}"), true),
        (
            "way \"You approve\"",
            SeeAnswer::Unknown,
            format!("see: no address way \"You approve\"; addresses: {ADDRESSES}"),
            true,
        ),
        (
            "help search x",
            SeeAnswer::Search { words: b"".as_slice().into() },
            "see help search x: nothing to search for".to_string(),
            true,
        ),
    ] {
        assert_eq!(rendered(line, 0, answer, 20_000), (expected, error));
    }

    assert_eq!(rendered("settings charter 99",0,settings(jig_domain_core::SettingsAnswer::Unknown),20_000),
        ("see settings charter 99: not read: no such setting. This says nothing about the settings: see settings lists them.".into(),true));
    for (answer, expected) in [
        (temper_engine_domain::CallAnswer::Unavailable, "This engine tool is unavailable."),
        (
            temper_engine_domain::CallAnswer::ToolDenied {
                answer: jig_domain_authority::Answer::Refuse,
                findings: Box::new([jig_domain_authority::Finding::Tool]),
            },
            "Authority refused: tool family settings",
        ),
    ] {
        assert_eq!(
            rendered("settings", 0, SeeAnswer::Call { tool: b"settings", answer: Box::new(answer) }, 20_000),
            (format!("see settings: {expected}"), true)
        );
    }
    let (text, error) = rendered(
        "file a/b x",
        0,
        SeeAnswer::Call { tool: b"read_file", answer: Box::new(temper_engine_domain::CallAnswer::Controlled) },
        20_000,
    );
    assert_eq!((text, error), ("Done\nsee: file OWNER/NAME PATH [BRANCH] · settings gates OWNER/NAME\n".into(), false));
    assert_eq!(
        rendered("proposal t1/1", 0, SeeAnswer::Proposal(Box::new(temper_engine_domain::SeeProposal::Unknown)), 20_000),
        ("see proposal t1/1: not read: no such proposal of settings. This says nothing about the settings: see settings lists those waiting.".into(), true)
    );
    for (answer, next) in [
        (
            jig_domain_core::SettingsAnswer::Inventory(jig_domain_core::documents::Settings {
                newest: 1,
                settings: List::with_capacity(0),
                held: List::with_capacity(0),
                pending: List::with_capacity(0),
            }),
            "settings charter N · settings template N · settings policy N · settings model N · settings worker N · settings provider N · settings forge-charter N · settings rules · settings landing-rule N · settings landing-rule N project · settings landing · settings gates OWNER/NAME · settings limits · settings temper-limits · revisions · help settings",
        ),
        (
            jig_domain_core::SettingsAnswer::Revisions(jig_domain_core::reads::RevisionsPage {
                rows: List::with_capacity(0),
                next: None,
                forgotten: false,
            }),
            "revision N · settings · help revision",
        ),
        (
            jig_domain_core::SettingsAnswer::Revision(jig_domain_core::reads::RevisionAnswer::Unknown),
            "revisions · proposal tN/K · proposal pN/K · settings",
        ),
    ] {
        let (text, error) = rendered("settings", 0, settings(answer), 20_000);
        assert!(!error, "{text}");
        assert!(text.ends_with(&format!("see: {next}\n")), "{text}");
    }
    for (setting, next) in [
        (Setting::Charter(1), "settings · revisions · help settings-fields"),
        (Setting::Template(1), "settings · revisions · help settings-fields"),
        (Setting::Policy(1), "settings · revisions · help settings-fields"),
        (Setting::Model(1), "settings · revisions · help settings-fields"),
        (Setting::Rules, "settings · revisions · help settings-fields"),
        (Setting::Application { kind: 1, scope: 0, number: 1 }, "settings landing · settings · help landing-rule"),
        (Setting::Application { kind: 2, scope: 7, number: 1 }, "settings landing · settings · help landing-rule"),
        (Setting::Application { kind: 3, scope: 0, number: 1 }, "settings · revisions · help settings-fields"),
        (Setting::Application { kind: 11, scope: 0, number: 4 }, "settings template N · ways · help settings-fields"),
    ] {
        let answer = jig_domain_core::SettingsAnswer::Setting(jig_domain_core::reads::SettingDocument {
            project: None,
            overlay: None,
            setting,
            revision: 1,
            value: None,
            application: None,
            proposed: None,
        });
        let (text, error) = rendered("settings", 0, settings(answer), 20_000);
        assert!(!error, "{text}");
        assert!(text.ends_with(&format!("see: {next}\n")), "{text}");
    }
    for (line, name, next) in
        [("help", "index", "help NAME · help search WORDS"), ("help settings", "settings", "help · help search WORDS")]
    {
        let page = temper_docs::find(name.as_bytes()).unwrap();
        let mut from = 0;
        let mut whole = String::new();
        loop {
            let (text, error) = rendered(line, from, SeeAnswer::Page { name: name.as_bytes().into() }, 1000);
            assert!(!error, "{text}");
            assert!(text.ends_with(&format!("see: {next}\n")));
            let end = text.find("\nmore: ").or_else(|| text.find("\nsee: ")).unwrap() + 1;
            whole.push_str(&text[..end]);
            if let Some(token) = text.lines().find_map(|line| line.strip_prefix("more: ")) {
                from = token.rsplit_once('@').unwrap().1.parse().unwrap();
            } else {
                break;
            }
        }
        assert_eq!(
            whole,
            format!(
                "{}: {}\n{}{}",
                page.name,
                page.title,
                page.text,
                if page.text.ends_with('\n') { "" } else { "\n" }
            )
        );
    }
    let index = temper_docs::find(b"index").unwrap();
    assert_eq!(
        rendered("help", 0, SeeAnswer::Page { name: b"index".as_slice().into() }, 20_000),
        (format!("index: {}\n{}see: help NAME · help search WORDS\n", index.title, index.text), false)
    );
    let (text, error) =
        rendered("help no-such-page", 0, SeeAnswer::Page { name: b"no-such-page".as_slice().into() }, 20_000);
    assert!(!error);
    assert!(text.starts_with("no page no-such-page; the sections holding its words:\n"));
    let (text, error) =
        rendered("help search landing rule", 0, SeeAnswer::Search { words: b"landing rule".as_slice().into() }, 20_000);
    assert!(!error);
    assert!(text.contains("landing-rule: "), "{text}");
    assert!(text.ends_with("see: help NAME\n"));
    let (text, error) =
        rendered("help search xyzzy", 0, SeeAnswer::Search { words: b"xyzzy-no-sections".as_slice().into() }, 20_000);
    assert_eq!((text, error), ("nothing matches\nsee: help NAME\n".into(), false));
    let (text, error) =
        rendered("help search temper", 0, SeeAnswer::Search { words: b"temper".as_slice().into() }, 20_000);
    assert!(!error);
    assert!(text.contains("more sections match; narrow the words\n"));
    for words in ["one two three four five six seven eight nine".to_string(), "x".repeat(33)] {
        let expected = if words.contains(' ') { "at most 8 words" } else { "a word is at most 32 bytes" };
        assert_eq!(
            rendered("help search", 0, SeeAnswer::Search { words: words.into_bytes().into() }, 20_000),
            (format!("see help search: {expected}"), true)
        );
    }
}

const LANDING_ADDRESS: &str = "settings landing";
const LANDING_NEXT: &str =
    "see: settings gates OWNER/NAME · settings landing-rule N · settings landing-rule N project · help landing\n";
const GATES_NEXT: &str = "see: settings landing · file OWNER/NAME PATH\n";

fn file_commit() -> skein_forge::api::Commit {
    let mut commit = [0; 32];
    commit[..7].copy_from_slice(&[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd]);
    commit
}

#[test]
fn landing_and_gates_read_the_configured_values() {
    use temper_engine_domain::{SeeChecks, SeeGates, SeeLanding, SeeRepository};
    use temper_engine_domain_forge::{AfterLanding, Follows, RepositoryGates, Tier};
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_tiers::{Format, Settings, Suspects};
    let none = SeeRepository {
        name: b"org/empty".as_slice().into(),
        checks: RepositoryGates {
            repository: skein_forge::api::Repository { forge: 1, repository: 1 },
            gates: Box::new([]),
            tiers: Box::new([]),
        },
    };
    for (by, after, repositories, text) in [
        (Way::Turn, None, Box::<[SeeRepository]>::default(),
         "landing: by turn\nrepositories:\n  none\n".to_string()),
        (Way::Queue,
         Some(AfterLanding { wait: temper_engine_domain_forge_change::Wait::Cleared, verdict: Settings { retries: 1, suspects: Suspects::TellAll }, bound: skein_lib::Duration::from_millis(5_400_000) }),
         Box::new([SeeRepository { name: none.name.clone(), checks: none.checks.clone() }]),
         "landing: by queue\nafter landing: 1 tier retry, a verification's bound of 1h30m, suspects tell all\nrepositories:\n  org/empty: no gates or tiers\n".to_string()),
    ] {
        let answer = SeeAnswer::Landing(Box::new(SeeLanding { by, after, repositories, file_commit: None }));
        assert_eq!(rendered(LANDING_ADDRESS, 0, answer, SEE_PART), (format!("{text}{LANDING_NEXT}"), false));
    }
    let checks = RepositoryGates {
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        gates: Box::new([temper_engine_domain_forge_landing::Gate {
            name: b"tests".as_slice().into(),
            workflow: b"tests.yml".as_slice().into(),
            ignored: Box::new([b"docs".as_slice().into(), b"notes".as_slice().into()]),
            blocking: false,
            base: true,
            report: None,
        }]),
        tiers: [Follows::Landing, Follows::Branch(b"stable".as_slice().into()), Follows::Goals]
            .map(|follows| Tier {
                name: b"smoke".as_slice().into(),
                workflow: b"smoke.yml".as_slice().into(),
                artifact: b"result".as_slice().into(),
                format: Format::Junit,
                ignored: Box::new([b"docs".as_slice().into()]),
                follows,
                span: None,
                description: b"the slow suites".as_slice().into(),
            })
            .into(),
    };
    for (repository, source, text) in [
        (none, SeeChecks::None, "gates of org/empty:\n  none\ntiers of org/empty:\n  none\n"),
        (
            SeeRepository { name: b"org/repo".as_slice().into(), checks },
            SeeChecks::File(file_commit()),
            "gates of org/repo:\n  tests: workflow tests.yml, not blocking, base, ignoring docs, notes\ntiers of org/repo:\n  smoke: workflow smoke.yml, artifact result, follows the landing branch, checks the slow suites, ignoring docs\n  smoke: workflow smoke.yml, artifact result, follows stable, checks the slow suites, ignoring docs\n  smoke: workflow smoke.yml, artifact result, follows goals' branches, checks the slow suites, ignoring docs\nfrom .temper/ci.toml at 0123456789ab\n",
        ),
    ] {
        assert_eq!(
            rendered(GATES_ADDRESS, 0, SeeAnswer::Gates(Box::new(SeeGates { repository, source })), SEE_PART),
            (format!("{text}{GATES_NEXT}"), false)
        );
    }
}

#[test]
fn landing_names_the_file_in_force_after_the_listing() {
    use temper_engine_domain::SeeLanding;
    use temper_engine_domain_forge_change::Way;
    let answer = SeeAnswer::Landing(Box::new(SeeLanding {
        by: Way::Turn,
        after: None,
        repositories: Box::default(),
        file_commit: Some(file_commit()),
    }));
    assert_eq!(
        rendered(LANDING_ADDRESS, 0, answer, SEE_PART),
        (
            format!(
                "landing: by turn\nrepositories:\n  none\nfrom .temper/landing.toml at 0123456789ab\n{LANDING_NEXT}"
            ),
            false
        )
    );
}

#[test]
fn project_landing_rule_names_the_file_in_its_heading() {
    use temper_engine_domain_forge::settings::{Held, stock_project_rule};

    let answer = SeeAnswer::LandingRule {
        rule: Box::new(Held { scope: 7, number: 2, rule: stock_project_rule() }),
        commit: file_commit(),
    };
    let (text, error) = rendered("settings landing-rule 2 project", 0, answer, SEE_PART);
    assert!(!error, "{text}");
    let (heading, _) = text.split_once('\n').expect("rule heading");
    assert_eq!(heading, "landing-rule 2 --project 7, from .temper/landing.toml at 0123456789ab");
    assert_eq!(text.lines().last(), Some("see: settings landing · settings · help landing-rule"));
}

#[test]
fn see_project_areas_shows_the_source_or_proposes_the_written_file() {
    use temper_engine_domain::{SeeAreaSource, SeeAreas};
    use temper_engine_domain_forge::{
        AreaInForce,
        settings::{Area, AreaOwner},
    };
    const ADDRESS: &str = "settings project-areas";
    let store = AreaInForce {
        name: b"store".as_slice().into(),
        words: "The café store".as_bytes().into(),
        owner: Some(AreaOwner::CharterNamed(b"prover".as_slice().into())),
    };
    let from_file = SeeAreas {
        areas: Box::new([
            store.clone(),
            AreaInForce { name: b"ci".as_slice().into(), words: b"Checks".as_slice().into(), owner: None },
        ]),
        source: SeeAreaSource::File {
            commit: [0xab; 32],
            ignored: Box::new([Area {
                name: b"old".as_slice().into(),
                words: b"Previous words".as_slice().into(),
                owner: AreaOwner::Party(2),
            }]),
        },
    };
    let export = SeeAreas {
        areas: Box::new([store]),
        source: SeeAreaSource::Settings("[[areas]]\nname = \"store\"\nwords = \"The café store\"\n".as_bytes().into()),
    };
    assert_eq!(rendered(ADDRESS, 0, SeeAnswer::Areas(Box::new(from_file)), 20_000), (
        "project areas from .temper/areas.toml at abababababab:\n  store: charter prover\n    The café store\n  ci: no owner\n    Checks\narea old is not in .temper/areas.toml: its owner (party 2) owns nothing\n    Previous words\nsee: settings\n".into(), false,
    ));
    assert_eq!(rendered(ADDRESS, 0, SeeAnswer::Areas(Box::new(export)), 20_000), (
        "project areas:\n  store: charter prover\n    The café store\n\n.temper/areas.toml to propose as a change of the home repository:\n```toml\n[[areas]]\nname = \"store\"\nwords = \"The café store\"\n```\nsee: settings\n".into(), false,
    ));
}

const CI_HEADING: &str = "\n.temper/ci.toml to propose:\n```toml\n";
const GATES_ADDRESS: &str = "settings gates org/repo";

fn gates_export(file: &str) -> SeeAnswer {
    use temper_engine_domain::{SeeChecks, SeeGates, SeeRepository};
    use temper_engine_domain_forge::RepositoryGates;
    SeeAnswer::Gates(Box::new(SeeGates {
        repository: SeeRepository {
            name: b"org/repo".as_slice().into(),
            checks: RepositoryGates {
                repository: skein_forge::api::Repository { forge: 1, repository: 2 },
                gates: Box::default(),
                tiers: Box::default(),
            },
        },
        source: SeeChecks::Settings(file.as_bytes().into()),
    }))
}

#[test]
fn gates_render_the_kind_five_export_after_the_listing() {
    const FILE: &str = "[[gates]]\nname = \"unit\"\nworkflow = \"unit.yml\"\nblocking = true\nreport = { artifact = \"report\", format = \"junit\" }\ngate_retries = 3\n\n\
                        [[gates]]\nname = \"base\"\nworkflow = \"base.yml\"\nblocking = false\nbase = true\ngate_retries = 3\n\n\
                        [[tiers]]\nname = \"nightly\"\nworkflow = \"nightly.yml\"\nartifact = \"tests\"\nformat = \"lines\"\nbranch = \"goal\"\n";
    assert_eq!(
        rendered(GATES_ADDRESS, 0, gates_export(FILE), SEE_PART),
        (
            format!("gates of org/repo:\n  none\ntiers of org/repo:\n  none\n{CI_HEADING}{FILE}```\n\n{GATES_NEXT}"),
            false
        )
    );
}

#[test]
fn a_long_gates_export_has_a_continuation() {
    // A named branch can be as long as 1 MiB in kind 5. Even a single such
    // tier can exceed the part bound; an answer must not appear complete.
    let branch = "b".repeat(1_048_576);
    let file = format!(
        "[[tiers]]\nname = \"nightly\"\nworkflow = \"nightly.yml\"\nartifact = \"tests\"\nformat = \"lines\"\nbranch = \"{branch}\"\n"
    );
    let (text, error) = rendered(GATES_ADDRESS, 0, gates_export(&file), SEE_PART);
    assert!(!error);
    let before_branch = file.find("branch =").unwrap();
    let (first, more) = text.split_once("more: ").unwrap();
    assert!(first.ends_with(&format!("{CI_HEADING}{}", &file[..before_branch])));
    let offset = more.lines().next().unwrap().rsplit_once('@').unwrap().1.parse::<usize>().unwrap();
    assert_eq!(offset, first.len());
    let (next, error) = rendered(GATES_ADDRESS, u32::try_from(offset).unwrap(), gates_export(&file), SEE_PART);
    assert!(!error);
    assert!(next.starts_with("branch = \""));
    assert!(next.contains("\nmore: settings+gates+org/repo@"));
}

fn branch_path() -> temper_engine_domain::ways::Path {
    use temper_engine_domain::ways::{Actor, Card, Opens, Path, Step, Stop};
    let stops = [
        (Actor::Person, Step::Ask, "ask"),
        (Actor::Agent, Step::Produce, "make"),
        (Actor::Agent, Step::Repair, "repair"),
        (Actor::Code, Step::Merge, "merge"),
        (Actor::Bar, Step::Branch, "main"),
    ]
    .map(|(actor, step, words)| Stop {
        needed: step == Step::Repair,
        over: if step == Step::Repair {
            b"tests, review".as_slice().into()
        } else if step == Step::Merge {
            b"into goal".as_slice().into()
        } else {
            Box::default()
        },
        actor,
        step,
        words: words.as_bytes().into(),
        opens: Opens::Nothing,
        card: Card { line: None, who: Box::new([]), name: Box::new([]), facts: Box::new([]) },
    });
    Path { gathered: None, repository: None, branch: b"main".as_slice().into(), stops: Box::new(stops) }
}

const PATH_LINES: &str = concat!(
    "- ask (a person)\n",
    "- make (an agent)\n",
    "- repair (an agent, when needed; tests, review)\n",
    "- merge (code; into goal)\n",
    "- main (a branch)\n",
);
const EMPTY_WAYS_SECTIONS: &str = "Ways offered\n- none\n\nExits of a chat\n- none\n\nFrom the gallery\n";
const WAYS_FOLLOWING: &str = "see: settings rules · settings landing · settings charter-words N · help settings\n";

fn ways_document() -> WaysDocument {
    const PROJECT: u32 = 1;
    WaysDocument {
        rules: PathRules::empty(),
        project: PROJECT,
        own: branch_path(),
        may_change: true,
        files: Box::default(),
        offered: Box::default(),
        gallery: Box::default(),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: None,
        stock: None,
    }
}

fn rendered_ways(document: WaysDocument) -> (String, bool) {
    // These small fixtures fit in one part with room for its footer.
    const ALLOWANCE: u32 = 20_000;
    rendered("ways", 0, SeeAnswer::Ways(Box::new(document)), ALLOWANCE)
}

#[test]
fn ways_text_names_the_projects_path_and_the_readers_permission() {
    for (may_change, permission) in [
        (true, "You may change this project's settings."),
        (false, "You may not change this project's settings; an owner may."),
    ] {
        let document = WaysDocument { may_change, ..ways_document() };
        let expected =
            format!("The way a change goes\n{PATH_LINES}\n{EMPTY_WAYS_SECTIONS}\n{permission}\n{WAYS_FOLLOWING}");
        assert_eq!(rendered_ways(document), (expected, false));
    }
}

#[test]
fn the_address_table_keeps_the_instructions_forms_and_short_lines() {
    use crate::see::addresses::{GROUPS, forms};
    let mut out = skein_lib::Writer::new(ADDRESSES.len());
    forms(&mut out).expect("forms fit ADDRESSES");
    let text = out.finish();
    assert_eq!(text.as_ref(), ADDRESSES.as_bytes());
    let instructions = temper_engine_service_stock::stock::ASK_INSTRUCTIONS;
    let line = instructions.split_once("see reads by address, in your project:\n").unwrap().1.lines().next().unwrap();
    assert_eq!(ADDRESSES, line);
    let mut seen = alloc::collections::BTreeSet::new();
    for group in GROUPS {
        assert!(!group.rows.is_empty(), "{}: no addresses", group.form);
        for row in group.rows {
            assert!(seen.insert(row.form), "{}: repeated address", row.form);
            assert!(!row.line.is_empty() && row.line.len() <= 160, "{}: line bound", row.form);
            assert!(!row.next.is_empty(), "{}: no next addresses", row.form);
            assert!(!row.form.contains("[project]"), "{}: project is a literal word", row.form);
            assert!(!row.next.contains("[project]"), "{}: project is a literal word", row.next);
        }
    }
    assert!(!ADDRESSES.contains("[project]"));
    assert!(seen.contains("settings landing-rule N"));
    assert!(seen.contains("settings landing-rule N project"));
}

#[test]
fn ways_text_prints_path_rules_and_empty_cells_as_none() {
    use temper_engine_domain::ways::PathRule;
    const RULES: &str = concat!(
        "Rules by path\nprotocol/**: review an agent; sign-off you; lands once you sign off\n",
        "everything else: review none; sign-off none; lands on its own\nA sign-off is for one head.\n",
    );
    let document = WaysDocument {
        rules: PathRules {
            rows: Box::new([
                PathRule {
                    paths: b"protocol/**".as_slice().into(),
                    review: b"an agent".as_slice().into(),
                    sign_off: b"you".as_slice().into(),
                    lands: b"once you sign off".as_slice().into(),
                },
                PathRule {
                    paths: b"everything else".as_slice().into(),
                    review: Box::new([]),
                    sign_off: Box::new([]),
                    lands: b"on its own".as_slice().into(),
                },
            ]),
            note: b"A sign-off is for one head.".as_slice().into(),
        },
        ..ways_document()
    };
    let expected = format!(
        "The way a change goes\n{PATH_LINES}\n{EMPTY_WAYS_SECTIONS}\n{RULES}\nYou may change this project's settings.\n{WAYS_FOLLOWING}"
    );
    assert_eq!(rendered_ways(document), (expected, false));
}

fn way_row(name: &[u8], exit: Option<CopyExitKind>) -> WayRow {
    WayRow {
        name: name.into(),
        headline: Box::default(),
        line: None,
        exit,
        takes: Box::default(),
        path: None,
        faults: Box::default(),
    }
}

fn assert_ways_section(document: WaysDocument, heading: &str, expected: &str) {
    let (text, error) = rendered_ways(document);
    assert!(!error, "{text}");
    let section = text.split("\n\n").find_map(|part| part.strip_prefix(heading));
    assert_eq!(section, Some(expected), "{text}");
}

#[test]
fn ways_text_prints_offered_rows_in_offer_order() {
    let document = WaysDocument {
        offered: Box::new([
            WayRow {
                headline: b"Build and land a change".as_slice().into(),
                line: Some(b"Wait for review and checks.".as_slice().into()),
                path: Some(branch_path()),
                ..way_row(b"change", None)
            },
            WayRow {
                faults: Box::new([b".temper/ways/broken.toml:7: no start recipe".as_slice().into()]),
                ..way_row(b"broken", None)
            },
        ]),
        ..ways_document()
    };
    let expected = format!(
        "`change`: Build and land a change\nWait for review and checks.\n{PATH_LINES}\
         `broken`\n- lands nothing; it has no path\n- fault: .temper/ways/broken.toml:7: no start recipe"
    );
    assert_ways_section(document, "Ways offered\n", &expected);
}

#[test]
fn ways_text_prints_only_chat_exits_in_offer_order() {
    for (offered, expected) in [
        (
            Box::<[WayRow]>::from([
                way_row(b"land", Some(CopyExitKind::Landing)),
                way_row(b"change", None),
                way_row(b"delegate", Some(CopyExitKind::Delegate)),
            ]),
            "- `land`, a landing exit\n- `delegate`, a delegate exit",
        ),
        (Box::from([way_row(b"change", None)]), "- none"),
    ] {
        let document = WaysDocument { offered, ..ways_document() };
        assert_ways_section(document, "Exits of a chat\n", expected);
    }
}

#[test]
fn ways_text_prints_gallery_kinds_and_held_requirements() {
    let gallery = [
        ("second-opinion", GalleryKind::Way, "Ask for another review.", None),
        ("docs-fast-lane", GalleryKind::Defaults, "Skip CI for documentation.", None),
        ("floor-example", GalleryKind::Floor, "Require two approvals.", None),
        ("standing-triage", GalleryKind::Grant, "Let a triager start work.", Some("a triager")),
    ]
    .map(|(name, kind, line, needs)| GalleryRow {
        name: name.as_bytes().into(),
        kind,
        line: line.as_bytes().into(),
        needs: needs.map(|need: &str| need.as_bytes().into()),
        files: Box::default(),
        path: None,
    });
    let document = WaysDocument { gallery: Box::new(gallery), ..ways_document() };
    assert_ways_section(
        document,
        "From the gallery\n",
        concat!(
            "- `second-opinion`, a way: Ask for another review.\n",
            "- `docs-fast-lane`, a default of ways.toml: Skip CI for documentation.\n",
            "- `floor-example`, the floor's settings: Require two approvals.\n",
            "- `standing-triage`, a standing role's grant: Let a triager start work. It needs a triager.",
        ),
    );
}
