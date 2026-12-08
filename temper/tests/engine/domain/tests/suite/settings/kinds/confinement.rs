//! The deployment's run-confinement setting (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
use super::{apply, ask, decide_restore, kept, project_member, proposal_key, propose_items, rule};
use jig_domain_contract::ops::Op;
use jig_domain_core::settings as s;
use jig_domain_people as people;
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery, ForgeReadAnswer, Record};
use temper_engine_domain_forge::settings::{Edit, SettingSlot, Value};
use temper_engine_domain_world::{direct::Driver, kinds, store::Store};

const KIND: u32 = 24;
const SETTING: s::Setting = s::Setting::Application { kind: KIND, scope: 0, number: 1 };
const A: u32 = 1;
const B: u32 = 2;

fn policy(projects: &[u32]) -> s::Item {
    kinds::item(KIND, 0, 1, &Value::RunConfinement(projects.into()))
}

fn change(driver: &mut Driver, sign_in: u64, against: u32, key: u8, edit: s::Item) {
    driver.send(kinds::change(sign_in, against, key, Box::new([edit])));
    driver.settle();
}

fn refusal(driver: &Driver, key: u8) -> &people::Refusal {
    let token = ReplyTo::new(Token::new(u64::from(key)));
    let reply = driver.delivered.iter().find_map(|delivery| match delivery {
        Delivery::WebReply { to, reply } if *to == token => Some(reply),
        _ => None,
    });
    let Some(people::Reply::Outcome(people::Outcome::Refused(people::Refused {
        why: people::Why::Refusal(why), ..
    }))) = reply
    else {
        panic!("expected a refusal for {key}, got {reply:?}");
    };
    why
}

// The walking fixture retains four keyed requests. Let its ordinary
// retention finish between phases; renew the expired owner's sign-in too.
fn next_request_window(driver: &mut Driver) {
    let prior = driver.session();
    let at = driver.env.now.saturating_add(driver.env.limits.people.request_retention);
    driver.fire_at(Duration::from_nanos(at.as_nanos()));
    driver.settle();
    let now = driver.env.wall;
    // The stand's session reader takes the first retained sign-in reply.
    driver.delivered.retain(|delivery| {
        !matches!(delivery, Delivery::WebReply {
        reply: people::Reply::SignedIn { expires, .. }, ..
    } if *expires <= now)
    });
    driver.sign_in();
    driver.settle();
    assert_ne!(driver.session(), prior, "the owner has a fresh sign-in");
}

fn assert_unchanged(driver: &Driver, key: u8) {
    assert_eq!(
        refusal(driver, key),
        &people::Refusal::NotWellFormed { at: 0, why: people::Malformed::SettingsUnchanged }
    );
}

fn assert_not_live(driver: &Driver, key: u8, number: u32) {
    assert!(matches!(refusal(driver, key), people::Refusal::Judged { setting, why, .. }
        if *setting == SETTING && why.starts_with(format!("run-confinement: project {number} ").as_bytes())));
}

fn read(driver: &mut Driver, key: u8, revision: Option<u32>) -> (Value, Option<u32>, Box<[u32]>) {
    let token = Token::new(u64::from(key));
    let query = match revision {
        Some(revision) => engine::ForgeRead::RevisionSetting { kind: KIND, scope: 0, number: 1, revision },
        None => engine::ForgeRead::Setting { kind: KIND, scope: 0, number: 1 },
    };
    driver.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(token),
        sign_in: driver.session(),
        scope: people::ApplicationScope::Deployment,
        query,
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::ForgeRead {
                reply,
                answer: ForgeReadAnswer::Setting { value: Some(kept), revision, inactive, .. },
            } if *reply == ReplyTo::new(token) => Some((kept.value.clone(), *revision, inactive.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing policy answer: {:?}", driver.delivered))
}

#[test]
fn run_confinement_starts_empty_and_only_a_fresh_owner_edit_changes_it() {
    let mut driver = kinds::driver();
    let owner = driver.session();
    let member = project_member(&mut driver);
    let start = kinds::revision(&driver.store.rows);
    assert_eq!(read(&mut driver, 71, None), (Value::RunConfinement([].into()), None, Box::default()));

    for (key, edit) in [(72, policy(&[])), (73, s::Item { setting: SETTING, edit: s::Edit::Reset })] {
        change(&mut driver, owner, start, key, edit);
        assert_unchanged(&driver, key);
    }
    change(&mut driver, member, start, 74, policy(&[A]));
    assert!(matches!(refusal(&driver, 74), people::Refusal::Role { .. }));
    next_request_window(&mut driver);
    let owner = driver.session();
    change(&mut driver, owner, start, 75, s::Item { setting: SETTING, edit: s::Edit::Removed });
    assert!(matches!(refusal(&driver, 75), people::Refusal::Judged { setting, why, .. }
        if *setting == SETTING && why.starts_with(b"run-confinement cannot be removed")));
    change(&mut driver, owner, start, 76, policy(&[B]));
    assert_not_live(&driver, 76, B);
    assert!(kept(&driver, KIND, 0, 1, SettingSlot::Change).is_none());
    assert_eq!(kinds::revision(&driver.store.rows), start);

    apply(&mut driver, 77, Box::new([policy(&[A])]));
    let set = kinds::revision(&driver.store.rows);
    change(&mut driver, owner, start, 78, s::Item { setting: SETTING, edit: s::Edit::Reset });
    assert_eq!(refusal(&driver, 78), &people::Refusal::Stale { newest: set });
    assert_eq!(read(&mut driver, 79, None), (Value::RunConfinement([A].into()), Some(set), Box::default()));

    next_request_window(&mut driver);
    apply(&mut driver, 80, Box::new([s::Item { setting: SETTING, edit: s::Edit::Reset }]));
    assert!(kept(&driver, KIND, 0, 1, SettingSlot::Change).is_none());
    assert_eq!(read(&mut driver, 81, None).0, Value::RunConfinement([].into()));
    assert_eq!(read(&mut driver, 82, Some(set)), (Value::RunConfinement([A].into()), Some(set), Box::default()));
}

fn make_project(driver: &mut Driver, key: u8, number: u32) {
    ask(
        driver,
        key,
        people::PartyIntent::one(
            people::ApplicationScope::Deployment,
            Op::MakeProject { name: "Fence".into(), policy: 1, maker: None },
        ),
    );
    let reply = ReplyTo::new(Token::new(u64::from(key)));
    assert!(
        driver.delivered.iter().any(|delivery| matches!(delivery,
        Delivery::WebReply { to, reply: people::Reply::Outcome(people::Outcome::ProjectMade { project }) }
        if *to == reply && *project == number)),
        "{:?}",
        driver.delivered
    );
}

#[test]
fn run_confinement_closure_marks_the_number_without_editing_the_policy() {
    let mut limits = kinds::limits();
    limits.people.projects = 3;
    limits.authority.projects = 2;
    limits.forge.judge_projects = 2;
    let mut config = kinds::configuration(&limits);
    let mut configured = config.core.seed_projects[0].policy.clone();
    // The seeded project's permissions refer to its fixture resources, not
    // to the deployment template for a new project.
    configured.permissions = Box::new([]);
    config.core.defaults.policies.insert(1, configured).expect("one policy for creating projects");
    let mut driver = Driver::cold(Store::with_limits(&limits), config, &limits);
    driver.settle();
    driver.sign_in();
    driver.settle();
    make_project(&mut driver, 71, B);
    apply(&mut driver, 72, Box::new([policy(&[B, A])]));
    let set = kinds::revision(&driver.store.rows);
    assert_eq!(read(&mut driver, 73, None), (Value::RunConfinement([A, B].into()), Some(set), Box::default()));
    let (proposal, key) = propose_items(&mut driver, 74, Box::new([policy(&[B])]));
    next_request_window(&mut driver);
    ask(
        &mut driver,
        75,
        people::PartyIntent::one(people::ApplicationScope::Project(B), Op::RemoveProject { grace: None }),
    );
    assert_eq!(read(&mut driver, 76, None), (Value::RunConfinement([A, B].into()), Some(set), Box::from([B])));
    ask(&mut driver, 77, decide_restore(proposal));
    assert_not_live(&driver, 77, B);
    assert!(kept(&driver, KIND, 0, 1, SettingSlot::Proposal(key)).is_some());
    assert_eq!(kinds::revision(&driver.store.rows), set);

    apply(&mut driver, 78, Box::new([policy(&[B, A]), kinds::item(1, 0, 2, &Value::Rule(rule()))]));
    assert!(kept(&driver, 1, 0, 2, SettingSlot::Change).is_some());
    assert!(kept(&driver, KIND, 0, 1, SettingSlot::Replaced(u64::from(set + 1))).is_none());
    assert_no_policy_in_head(&driver);
    assert_eq!(read(&mut driver, 79, None), (Value::RunConfinement([A, B].into()), Some(set), Box::from([B])));
    assert_eq!(read(&mut driver, 80, Some(set)), (Value::RunConfinement([A, B].into()), Some(set), Box::default()));

    let at = driver.env.now.saturating_add(Duration::from_secs(5));
    driver.fire_at(Duration::from_nanos(at.as_nanos()));
    driver.settle();
    make_project(&mut driver, 81, 3);
    assert_eq!(read(&mut driver, 82, None), (Value::RunConfinement([A, B].into()), Some(set), Box::from([B])));
    next_request_window(&mut driver);
    apply(&mut driver, 83, Box::new([policy(&[A])]));
    driver.send(kinds::restore(driver.session(), set, 84));
    driver.settle();
    assert_not_live(&driver, 84, B);
    assert_eq!(read(&mut driver, 85, None).0, Value::RunConfinement([A].into()));
}

fn assert_no_policy_in_head(driver: &Driver) {
    let newest = kinds::revision(&driver.store.rows);
    let head = driver
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                s::Record::Revision { history: false, revision },
            ))) if revision.head.number == newest => Some(revision),
            _ => None,
        })
        .expect("current revision");
    assert_eq!(head.applications.len(), 1);
    assert_eq!(head.applications[0].kind, 1, "only the other setting belongs to the revision");
}

#[test]
fn run_confinement_restore_reviews_an_equal_item_without_editing_it() {
    for mixed in [false, true] {
        let mut driver = kinds::driver();
        let before = rule();
        let mut after = before.clone();
        after.ci = !before.ci;
        for (key, mut items, rule) in
            [(71, vec![policy(&[A])], before), (72, vec![s::Item { setting: SETTING, edit: s::Edit::Reset }], after)]
        {
            if mixed {
                items.push(kinds::item(1, 0, 2, &Value::Rule(rule)));
            }
            apply(&mut driver, key, items.into_boxed_slice());
        }
        apply(&mut driver, 73, Box::new([policy(&[A])]));
        let current = kinds::revision(&driver.store.rows);
        driver.send(kinds::restore(driver.session(), current - 2, 74));
        driver.settle();
        let (proposal, left_out) = kinds::restored(&driver);
        assert!(left_out.is_empty());
        let key = proposal_key(&driver.store.rows, proposal);
        assert!(matches!(kept(&driver, KIND, 0, 1, SettingSlot::Proposal(key)),
            Some(Edit::Set(value)) if value.value == Value::RunConfinement([A].into()) && value.size == 8));
        next_request_window(&mut driver);
        ask(&mut driver, 75, decide_restore(proposal));
        assert_eq!(read(&mut driver, 76, None), (Value::RunConfinement([A].into()), Some(current), Box::default()));
        if mixed {
            assert_eq!(kinds::revision(&driver.store.rows), current + 1);
            assert_no_policy_in_head(&driver);
            assert!(kept(&driver, KIND, 0, 1, SettingSlot::Proposal(key)).is_none());
        } else {
            assert_unchanged(&driver, 75);
            assert_eq!(kinds::revision(&driver.store.rows), current);
            assert!(kept(&driver, KIND, 0, 1, SettingSlot::Proposal(key)).is_some());
        }
    }
}
