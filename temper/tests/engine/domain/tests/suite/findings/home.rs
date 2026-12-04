//! File-held owners are judged where kind 14 is saved (domain/areas.md, 2).
use super::*;
use skein_forge::api;
use temper_engine_domain_world::{fixtures, forge_stand::ForgeStand};

pub(crate) const PATH: &[u8] = b".temper/areas.toml";
pub(crate) const TESTS: &[u8] = b"[[areas]]\nname = 'tests'\nwords = 'The test suite'\n";
pub(crate) const CORE: &[u8] = b"[[areas]]\nname = 'core'\nwords = 'The core'\n";
const REPO: api::Repository = api::Repository { forge: 1, repository: 2 };

pub(crate) fn adopt(driver: &mut Driver, body: &[u8]) {
    driver.forge =
        Some(ForgeStand::with_checks_and_files(&[(b"org", b"repo", REPO.repository)], &[], &[(2, PATH, body)]));
    driver.connect_forges();
    driver.settle();
    let answer = application(driver, Application::Forge(forge::Ask::Adopt(fixtures::adoption(REPO.forge))));
    assert!(matches!(answer, ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(_))), "{answer:?}");
    assert!(driver.root.project_temper_revision(1).is_some_and(|row| row.number > 0 && row.refused.is_none()));
}

pub(crate) fn change_file(driver: &mut Driver, body: &[u8]) {
    let commit = driver.forge.as_mut().expect("adopted stand").advance_file(REPO.repository, b"main", PATH, body);
    driver.send(engine::Event::Forge(Box::new(forge::Event::Hint {
        hint: api::Hint { repository: REPO, change: api::Change::Branch(b"main".as_slice().into()), key: None },
    })));
    driver.settle();
    // A home with a method can take several reads, including a rate-limited read.
    for _ in 0..200 {
        if driver.root.project_temper_revision(1).is_some_and(|row| row.commit == Some(commit)) {
            return;
        }
        let at = driver.env.now.saturating_add(driver.env.limits.forge.client.hinted);
        driver.fire_at(skein_lib::Duration::from_nanos(at.as_nanos()));
        driver.settle();
    }
    assert_eq!(driver.root.project_temper_revision(1).expect("adopted home revision").commit, Some(commit));
}

fn test_driver() -> (Driver, engine::Assignment) {
    let mut limits = limits();
    limits.people.words = 512;
    limits.tasks.message_bytes = 512;
    limits.journal.result_bytes = 512;
    driver_with_limits(&limits)
}

fn entry(name: &[u8], words: &[u8], owner: s::AreaOwner) -> s::Area {
    s::Area { name: name.into(), words: words.into(), owner }
}
fn setting(rows: Vec<s::Area>) -> jig_domain_core::settings::Item {
    kinds::item(14, 1, 1, &s::Value::ProjectAreas(s::ProjectAreas { areas: rows.into_boxed_slice() }))
}
fn outcome(driver: &mut Driver, event: engine::Event) -> people::Outcome {
    let at = driver.delivered.len();
    driver.send(event);
    driver.settle();
    driver.delivered[at..]
        .iter()
        .find_map(|delivery| {
            if let Delivery::WebReply { reply: people::Reply::Outcome(outcome), .. } = delivery {
                Some(outcome.clone())
            } else {
                None
            }
        })
        .expect("settings answer")
}
fn apply(driver: &mut Driver, key: u8, item: jig_domain_core::settings::Item) -> people::Outcome {
    outcome(driver, kinds::change(driver.session(), driver.root.settings_revision(), key, Box::new([item])))
}
fn refusal(driver: &Driver, outcome: &people::Outcome, name: &str) {
    let project =
        jig_domain_core::test_access::core(driver.root.test_engine()).project_name(1).expect("fixture project");
    let commit = forge::commit_text(
        &driver.root.project_temper_revision(1).expect("adopted home revision").commit.expect("good revision commit"),
    );
    let commit = std::str::from_utf8(&commit[..12]).expect("commit hex prefix");
    let words = format!(
        "area `{name}`: {project}'s areas are in org/repo's .temper/areas.toml at {commit}: change them by a landing; an entry here sets the owner of an area the file holds, with its words"
    );
    assert!(
        matches!(outcome,
        people::Outcome::Refused(people::Refused {
            why: people::Why::Refusal(people::Refusal::Judged { setting: people::Setting::Application { kind: 14, scope: 1, number: 1 }, why, .. }), ..
        }) if why.as_ref() == words.as_bytes()),
        "expected {words}, got {outcome:?}"
    );
}

#[test]
fn a_file_held_kind_14_accepts_only_real_owner_edits_or_unchanged_entries() {
    let (mut driver, run) = test_driver();
    let stale = entry(b"stale", b"Stale words", s::AreaOwner::Role(0));
    let owned = entry(b"tests", b"The test suite", s::AreaOwner::Task(run.task));
    assert!(matches!(apply(&mut driver, 70, setting(vec![stale.clone()])), people::Outcome::SettingsChanged { .. }));
    adopt(&mut driver, TESTS);
    application(&mut driver, Application::FileFinding(file(Some(b"tests"))));
    assert_eq!(crate::findings::finding_read(&driver.root, 1, 1).unwrap().row.holder, forge::Holder::Role(0));
    assert!(matches!(
        apply(&mut driver, 71, setting(vec![stale.clone(), owned.clone()])),
        people::Outcome::SettingsChanged { .. }
    ));
    assert_eq!(crate::findings::finding_read(&driver.root, 1, 1).unwrap().row.holder, forge::Holder::Task(run.task));

    let foreign = entry(b"ci", b"CI", s::AreaOwner::Role(0));
    let bad_words = entry(b"tests", b"Wrong words", s::AreaOwner::Task(run.task));
    let stale_edit = entry(b"stale", b"Stale words", s::AreaOwner::Task(run.task));
    for (key, entries, first) in [
        (72, vec![stale.clone(), foreign.clone(), bad_words.clone()], "ci"),
        (73, vec![bad_words, foreign], "tests"),
        (74, vec![owned.clone(), stale_edit], "stale"),
    ] {
        let refused = apply(&mut driver, key, setting(entries));
        refusal(&driver, &refused, first);
    }
    let changed = entry(b"tests", b"The test suite", s::AreaOwner::Party(1));
    assert!(matches!(apply(&mut driver, 75, setting(vec![changed])), people::Outcome::SettingsChanged { .. }));
    assert_eq!(crate::findings::finding_read(&driver.root, 1, 1).unwrap().row.holder, forge::Holder::Party(1));
    for (key, edit) in [(76, jig_domain_core::settings::Edit::Reset), (78, jig_domain_core::settings::Edit::Removed)] {
        let kept = apply(
            &mut driver,
            key,
            jig_domain_core::settings::Item {
                setting: jig_domain_core::settings::Setting::Application { kind: 14, scope: 1, number: 1 },
                edit,
            },
        );
        assert!(!matches!(kept, people::Outcome::Refused(_)), "{kept:?}");
        assert_eq!(crate::findings::finding_read(&driver.root, 1, 1).unwrap().row.holder, forge::Holder::Role(0));
        if key == 76 {
            assert!(matches!(
                apply(&mut driver, 77, setting(vec![owned.clone()])),
                people::Outcome::SettingsChanged { .. }
            ));
        }
    }
}

#[test]
fn accepting_a_pending_kind_14_proposal_rejudges_the_current_home_file() {
    let (mut driver, run) = test_driver();
    let owned = entry(b"tests", b"The test suite", s::AreaOwner::Task(run.task));
    let session = driver.session();
    let against = driver.root.settings_revision();
    let people::Outcome::Proposed { proposal, .. } =
        outcome(&mut driver, kinds::proposal(session, against, 82, Box::new([setting(vec![owned])])))
    else {
        panic!("proposal kept before the file is read")
    };
    adopt(&mut driver, CORE);
    let acceptance = engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(83)),
                sign_in: session,
                key: [83; 16],
            },
            people::ApplicationScope::Project(people::DEPLOYMENT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Party(1),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: Some(people::Running::Stays),
            },
        )),
        carrying: None,
        models: Box::default(),
        kinds: Box::default(),
    });
    let refused = outcome(&mut driver, acceptance);
    refusal(&driver, &refused, "tests");
    assert_eq!(driver.root.settings_revision(), against);
}
