//! Stock settings are checked by jig and document members name their store replacement.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary step tests generate documents and compare embedded instruction bytes"
)]
use super::fixtures;
use crate::stock::ASK_INSTRUCTIONS;
use jig_domain_core::test_access;
use jig_protocol_config as config;

// Stock policy 1 has three funded roles and an observer.
const FUNDED_ROLES: usize = 3;

/// The complete startup document emitted by init for fixed machine facts.
pub(super) fn generated() -> Box<[u8]> {
    temper_config_shell::init_document(false)
}
pub(super) fn engine(document: &[u8]) -> config::Engine {
    let mut base = config::stock();
    temper_service_core::derived::engine(&mut base, temper_service_core::derived::STOCK).unwrap();
    fixtures::parse_engine_over(&fixtures::value(document, b"engine"), &base)
}
fn single_engine() -> config::Engine {
    let mut engine = engine(&generated());
    let mut sol = engine.llm.models.iter().find(|entry| entry.model.name.as_ref() == b"gpt-6.1-sol").unwrap().clone();
    // This fixture represents a deployment keeping only Sol 6.1.
    sol.withdrawn = false;
    sol.picker = true;
    let defaults = crate::stock::checked_with(Box::new([sol]), engine.limits.core.tasks.result_bytes).unwrap();
    config::pass(&mut engine, defaults).unwrap();
    engine
}
fn without_projects() -> Box<[u8]> {
    generated()
}

#[test]
fn stock_charters_do_not_instruct_agents_to_subscribe_or_wait_for_a_time() {
    let root = &skein_scratch::paths::package();
    for directory in ["charters", "src/stock"] {
        for entry in std::fs::read_dir(root.join(directory)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(std::ffi::OsStr::to_str) != Some("md") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let words = text.split_whitespace().collect::<Box<[_]>>().join(" ").to_ascii_lowercase();
            for retired in ["subscri", "timer", "time at most", "until a time", "until `at`"] {
                assert!(!words.contains(retired), "{} still names {retired}", path.display());
            }
        }
    }
}

#[test]
fn stock_counts_match_defaults() {
    let llm = config::Llm { endpoints: Box::new([]), models: Box::new([]), providers: Box::new([]) };
    let defaults = crate::stock::defaults(&llm, 128);
    assert_eq!(
        crate::stock::counts(),
        (
            u64::try_from(defaults.charters.len()).expect("stock charter count"),
            u64::try_from(defaults.rules.ceiling.delegation.kinds.len()).expect("stock executor count"),
        ),
    );
}

#[test]
fn stock_items_stay_within_the_stock_numbers() {
    let engine = engine(&generated());
    let defaults = crate::stock::Given::Stock.defaults(&engine.llm, engine.limits.core.tasks.result_bytes).unwrap();
    for template in &defaults.templates {
        assert!(template.number <= jig_domain_people::STOCK_NUMBERS, "template {}", template.number);
    }
    for charter in &defaults.charters {
        assert!(charter.number <= jig_domain_people::STOCK_NUMBERS, "charter {}", charter.number);
    }
    for (number, _) in &defaults.policies {
        assert!(*number <= jig_domain_people::STOCK_NUMBERS, "policy {number}");
    }
    assert!(defaults.rules.ceiling.delegation.kinds.contains(&jig_domain_authority::Executor::Charter(17)));
    for model in &defaults.models {
        assert!(model.number <= jig_domain_people::STOCK_NUMBERS, "model {}", model.number);
    }
}

#[test]
fn stock_brings_copy_chat_written_change_and_flake_trial_executors() {
    use jig_domain_authority::Executor;
    use temper_engine_domain_forge::{
        FINISH_KIND, FLAKE_TRIALS_CODE, HEAD_KIND, LAND_KIND, TRIAL_KIND, WARM_CODE, WARM_KIND, WRITE_KIND,
    };

    let mut engine = engine(&generated());
    let defaults = crate::stock::Given::Stock.defaults(&engine.llm, engine.limits.core.tasks.result_bytes).unwrap();
    let expected = [
        Executor::Charter(17),
        Executor::Job(FINISH_KIND),
        Executor::Job(LAND_KIND),
        Executor::Job(HEAD_KIND),
        Executor::Job(WRITE_KIND),
        Executor::Procedure(8), // Standalone Save.
        Executor::Job(8),       // Publish its files.
        Executor::Procedure(FLAKE_TRIALS_CODE),
        Executor::Job(TRIAL_KIND),
        Executor::Procedure(WARM_CODE),
        Executor::Job(WARM_KIND),
    ];
    assert_eq!(defaults.brought.as_ref(), &expected);
    for executor in &expected {
        assert!(crate::stock::DELEGATED_EXECUTORS.contains(executor));
    }
    config::pass(&mut engine, defaults).unwrap();
    assert_eq!(config::core(&engine, [3; 16], 11).defaults.brought.as_ref(), &expected);
}

#[test]
fn stock_chat_has_five_seconds_to_close() {
    let engine = engine(&generated());
    let defaults = crate::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes);
    let chat = defaults.templates.iter().find(|template| template.number == 1).expect("stock chat template");
    assert_eq!(chat.grace, Some(skein_lib::Duration::from_secs(5)));
}

#[test]
fn stock_chat_follows_the_implementers_capabilities_and_keeps_its_own_models_and_run() {
    use jig_domain_core::settings::{CharterCapabilities, Current, Edit, Item, Overlay, Setting, Value};
    use jig_domain_tasks::{Tools, WakePolicy};
    let engine = engine(&generated());
    let defaults = crate::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes);
    let mut current = Current::new(defaults, &engine.limits.core, &[]);
    current.charter_capabilities = Some(CharterCapabilities { target: 17, source: 2 });
    let chat = current.made_charter(17, false, &[]).unwrap();
    assert_eq!(chat.name.as_deref(), Some(b"chat".as_slice()));
    assert_eq!(chat.policy.tools, Tools(534));
    assert_eq!(current.made_charter(2, false, &[]).unwrap().policy.tools, Tools(514));
    assert!(chat.policy.shell, "the stock chat inherits shell from the implementer");
    assert_eq!(chat.policy.waiting, skein_lib::Duration::ZERO);
    assert_eq!(chat.policy.turns, 0);
    assert_eq!(chat.policy.time, skein_lib::Duration::ZERO);
    assert!(chat.policy.resume);
    assert_eq!(chat.wake, WakePolicy::DEFAULT);
    let mut overlay = Overlay::empty();
    overlay.shell = Some(false);
    overlay.alternatives = Some(Box::new([]));
    overlay.model = Some(chat.policy.alternatives[0].clone());
    overlay.tools = Some(Tools(512));
    let edits = [Item { setting: Setting::Charter(2), edit: Edit::Set(Value::Overlay(Box::new(overlay))) }];
    let implementer = current.made_charter(2, false, &edits).unwrap();
    let overlaid_chat = current.made_charter(17, false, &edits).unwrap();
    assert!(!overlaid_chat.policy.shell, "the implementer's overlay disables shell for its chat");
    assert_eq!(overlaid_chat.policy.model, chat.policy.model, "the chat keeps its own models");
    assert_eq!(overlaid_chat.policy.alternatives, chat.policy.alternatives);
    assert_ne!(overlaid_chat.policy.model, implementer.policy.model);
    assert_eq!(overlaid_chat.hosts, implementer.hosts);
    assert_eq!(implementer.policy.tools, Tools(512));
    assert_eq!(overlaid_chat.policy.tools, Tools(534));
    assert_eq!(overlaid_chat.policy.waiting, chat.policy.waiting);
    assert_eq!(overlaid_chat.policy.turns, chat.policy.turns);
    assert_eq!(overlaid_chat.policy.time, chat.policy.time);
    assert_eq!(overlaid_chat.policy.resume, chat.policy.resume);
    assert_eq!(overlaid_chat.policy.instructions, chat.policy.instructions);
    assert_eq!(overlaid_chat.wake, chat.wake);
    let [item] = edits;
    let Edit::Set(value) = item.edit else { panic!("setting an overlay") };
    current
        .changes
        .insert(item.setting, jig_domain_core::settings::Changed { value: Some(value), revision: 2 })
        .unwrap();
    assert_eq!(current.made_charter(17, false, &[]), Some(overlaid_chat));
    let mut overlay = Overlay::empty();
    overlay.tools = Some(Tools(514));
    let edits = [Item { setting: Setting::Charter(17), edit: Edit::Set(Value::Overlay(Box::new(overlay))) }];
    assert_eq!(current.made_charter(17, false, &edits).unwrap().policy.tools, Tools(514));
}

#[test]
fn stock_project_authority_keeps_its_tools_and_delegation() {
    use jig_domain_authority::Executor;
    use temper_engine_domain_forge::{
        FINISH_KIND, FLAKE_TRIALS_CODE, HEAD_KIND, LAND_KIND, PREPARE_KIND, TRIAL_KIND, WARM_CODE, WARM_KIND,
        WRITE_KIND,
    };
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let template = defaults.templates.iter().find(|template| template.number == 1).expect("stock chat template");
    assert_eq!(template.executor, jig_domain_people::TemplateExecutor::Charter(17));
    assert!(template.resources.is_empty());
    let charter = defaults.charters.iter().find(|charter| charter.number == 17).expect("stock chat");
    assert_eq!(charter.policy.tools, jig_domain_tasks::Tools(534));
    let executors = [
        Executor::Charter(2),
        Executor::Charter(4),
        Executor::Charter(5),
        Executor::Charter(9),
        Executor::Charter(11),
        Executor::Charter(13),
        Executor::Charter(14),
        Executor::Charter(15),
        Executor::Charter(16),
        Executor::Charter(17),
        Executor::Procedure(2),
        Executor::Procedure(3),
        Executor::Procedure(4),
        Executor::Procedure(6),
        Executor::Job(PREPARE_KIND),
        Executor::Job(3),
        Executor::Job(4),
        Executor::Job(FINISH_KIND),
        Executor::Job(LAND_KIND),
        Executor::Job(HEAD_KIND),
        Executor::Job(WRITE_KIND),
        Executor::Procedure(8),
        Executor::Job(8),
        Executor::Procedure(FLAKE_TRIALS_CODE),
        Executor::Job(TRIAL_KIND),
        Executor::Procedure(WARM_CODE),
        Executor::Job(WARM_KIND),
        Executor::Role(0),
        Executor::Role(1),
        Executor::Role(2),
    ];
    assert_eq!(crate::stock::DELEGATED_EXECUTORS, executors);
    let policy = &defaults.policies.get(&1).expect("stock policy 1").policy;
    let families = jig_domain_core::ToolFamilies::JIG;
    for authority in [&defaults.rules.ceiling, &policy.ceiling]
        .into_iter()
        .chain(policy.roles[..FUNDED_ROLES].iter().map(|role| &role.authority))
    {
        assert_eq!(
            authority.tools,
            jig_domain_authority::Tools(
                families.delegate.0
                    | families.message.0
                    | families.control.0
                    | families.note.0
                    | families.recall.0
                    | families.read.0
                    | families.settings
                    | families.ask.0
            ),
            "a stock chat's authority holds notes and recall"
        );
        assert_eq!(authority.delegation.tasks, 384);
        assert_eq!(authority.delegation.depth, 32);
    }
    assert_eq!(defaults.rules.ceiling.delegation.kinds.as_ref(), executors);
    assert_eq!(policy.ceiling.delegation.kinds.as_ref(), executors);
    let shared_executors = &executors[..executors.len() - FUNDED_ROLES];
    for (role, number) in policy.roles[..FUNDED_ROLES].iter().zip(0..) {
        assert_eq!(role.number, number);
        let (own_role, shared) = role.authority.delegation.kinds.split_last().expect("funded role can delegate");
        assert_eq!(shared, shared_executors);
        assert_eq!(*own_role, Executor::Role(number));
    }
    assert_eq!(policy.roles.len(), 4);
    let observer = &policy.roles[FUNDED_ROLES];
    assert_eq!(observer.number, 3);
    assert!(observer.authority.delegation.kinds.is_empty());
    assert_eq!(observer.authority.delegation.tasks, 0);
    assert_eq!(observer.authority.delegation.depth, 0);
}

#[test]
fn the_stock_holds_a_goals_note_scope_and_an_observer_none() {
    use jig_domain_authority::{Scopes, Tools};
    let engine = single_engine();
    let stock = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let policy = &stock.policies.get(&1).expect("stock policy 1").policy;
    for authority in [&stock.rules.ceiling, &policy.ceiling]
        .into_iter()
        .chain(policy.roles.iter().filter(|role| role.authority.budget.spend != 0).map(|role| &role.authority))
    {
        assert_eq!(authority.notes, Scopes::GOAL);
        assert_eq!(authority.tools, Tools(3975));
        assert!(authority.note_resources.is_empty());
    }
    let observer = &policy.roles.iter().find(|role| role.number == 3).expect("observer").authority;
    assert_eq!(observer.notes, Scopes(0));
    assert!(observer.note_resources.is_empty());
}

// Reference settings widen stock authority.
#[test]
fn configure_reference_authority_allows_coordinator_tools() {
    use jig_domain_authority::{Answer, Call, NoteScope, Scopes};
    // The reference removes charter 13; the role also omits the other funded roles.
    let reference_ceiling_executors = crate::stock::DELEGATED_EXECUTORS.len() - 1;
    let reference_role_executors = reference_ceiling_executors - (FUNDED_ROLES - 1);
    let engine = engine(&generated());
    let stock = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let policy = stock.policies.get(&1).unwrap().policy.clone();
    let before = reference_domain(stock.rules.clone(), policy.clone(), engine.limits.core.authority);
    assert_eq!(reference_call(&before, &policy.roles[0].authority, 8, Call::Tool), Answer::Refuse);
    assert_eq!(reference_call(&before, &policy.roles[0].authority, 32, Call::Tool), Answer::Refuse);
    for family in [128, 256] {
        assert_eq!(reference_call(&before, &policy.roles[0].authority, family, Call::Tool), Answer::Allow);
    }
    let required = reference_requirements();
    assert_eq!(required.tools, 408);
    assert_eq!(required.notes, 3);
    let mut rules = stock.rules.clone();
    let mut configured = policy.clone();
    widen_reference(&mut rules.ceiling, &required);
    widen_reference(&mut configured.ceiling, &required);
    for role in &mut configured.roles {
        role.authority.delegation.kinds = role
            .authority
            .delegation
            .kinds
            .iter()
            .copied()
            .filter(|kind| *kind != jig_domain_authority::Executor::Charter(13))
            .collect();
    }
    widen_reference(&mut configured.roles[0].authority, &required);
    assert_eq!(rules.ceiling.delegation.kinds.len(), reference_ceiling_executors);
    assert_eq!(configured.ceiling.delegation.kinds.len(), reference_ceiling_executors);
    assert_eq!(configured.roles[0].authority.delegation.kinds.len(), reference_role_executors);
    for (old, new) in [
        (&stock.rules.ceiling, &rules.ceiling),
        (&policy.ceiling, &configured.ceiling),
        (&policy.roles[0].authority, &configured.roles[0].authority),
    ] {
        assert_reference_authority(old, new);
    }
    let after = reference_domain(rules, configured.clone(), engine.limits.core.authority);
    let caller = &configured.roles[0].authority;
    assert_eq!(reference_call(&after, caller, 32, Call::Tool), Answer::Refuse);
    for family in [8, 16, 128, 256] {
        assert_eq!(reference_call(&after, caller, family, Call::Tool), Answer::Allow);
    }
    for scope in [NoteScope::Goal, NoteScope::Project] {
        assert_eq!(reference_call(&after, caller, 128, Call::Note(scope.clone())), Answer::Allow);
        let mut without_scope = caller.clone();
        without_scope.notes = Scopes(0);
        assert_eq!(reference_call(&after, &without_scope, 128, Call::Note(scope)), Answer::Propose);
    }
    // Stock chats already hold recall before the project's policy widens.
    assert_eq!(reference_call(&after, &policy.roles[0].authority, 256, Call::Tool), Answer::Allow);
}

fn assert_reference_authority(old: &jig_domain_authority::Authority, new: &jig_domain_authority::Authority) {
    use jig_domain_authority::{Executor, Scopes, Tools};
    assert_eq!(new.tools, Tools(3999));
    assert_eq!(new.notes, Scopes(3));
    for retired in [6, 7, 8, 12, 13] {
        assert!(!new.delegation.kinds.contains(&Executor::Charter(retired)));
    }
    let mut restored = new.clone();
    restored.tools = old.tools;
    restored.notes = old.notes;
    restored.delegation.kinds = old.delegation.kinds.clone();
    assert_eq!(&restored, old, "budgets, grants and other authority fields survive");
    let expected = old.delegation.kinds.iter().filter(|kind| **kind != Executor::Charter(13));
    assert!(new.delegation.kinds.iter().eq(expected), "reference drops only charter 13, preserving order");
}

fn reference_requirements() -> settings_form::view::Authority {
    use settings_form::view::{SettingEdit, SettingValue};
    let readme = temper_docs::reference::README;
    let json = readme
        .split_once("cat > reference-authority.json <<'JSON'\n")
        .expect("the reference's README documents its authority")
        .1
        .split_once("\nJSON")
        .unwrap()
        .0;
    let mask = |member: &[u8]| {
        let bytes = fixtures::value(json.as_bytes(), member);
        let doc = config::document(&bytes, &config::DocumentLimits { bytes: 1024, tokens: 64, depth: 4 }).unwrap();
        (1..doc.len().checked_sub(1).unwrap())
            .fold(0, |mask, at| mask | config::read::integer(&doc, at, u64::MAX).unwrap())
    };
    let kinds = fixtures::value(json.as_bytes(), b"kinds");
    let file = format!(
        r#"{{"items":[{{"setting":{{"kind":"rules"}},"set":{{
        "ceiling":{{"models":"all","tools":{},"grants":[],
        "delegation":{{"kinds":{},"tasks":0,"depth":0}},"spend":0,"deadline":null,
        "notes":{},"note_resources":[]}},"period_spend":0,"minimum_run_spend":0,
        "maximum_run_spend":0,"implies":[],"requirements":[]}}}}]}}"#,
        mask(b"tools"),
        core::str::from_utf8(&kinds).unwrap(),
        mask(b"notes")
    );
    let items = settings_form::file::decode(file.as_bytes(), &temper_client_tools::limits::form())
        .expect("documented tools, note scopes and executors decode as settings values");
    let SettingEdit::Set(set) = &items.get(0).unwrap().edit else { panic!("set rules") };
    let SettingValue::Rules(rules) = &set.value else { panic!("rules value") };
    rules.ceiling.clone()
}

fn widen_reference(authority: &mut jig_domain_authority::Authority, required: &settings_form::view::Authority) {
    use jig_domain_authority::Executor;
    authority.tools.0 |= required.tools;
    authority.notes.0 |= required.notes;
    let mut kinds = authority.delegation.kinds.to_vec();
    kinds.retain(|kind| *kind != Executor::Charter(13));
    for executor in &required.delegation.kinds {
        let executor = match executor {
            settings_form::view::AuthorityExecutor::Charter(n) => Executor::Charter(*n),
            settings_form::view::AuthorityExecutor::Procedure(n) => Executor::Procedure(*n),
            settings_form::view::AuthorityExecutor::Role(n) => Executor::Role(*n),
            settings_form::view::AuthorityExecutor::Job(n) => Executor::Job(*n),
        };
        if !kinds.contains(&executor) {
            kinds.push(executor);
        }
    }
    authority.delegation.kinds = kinds.into_boxed_slice();
}

fn reference_domain(
    rules: jig_domain_authority::Rules,
    policy: jig_domain_authority::Policy,
    limits: jig_domain_authority::Limits,
) -> jig_domain_authority::Domain {
    use jig_domain_authority::{Domain, Event, PolicyFact, step};
    let mut domain = Domain::new(rules, limits).unwrap();
    let mut facts = skein_lib::Queue::uncapped();
    step(&mut domain, Event::Policy { project: 1, policy }, &mut facts);
    assert_eq!(facts.pop(), Some(PolicyFact::Added { project: 1 }));
    domain
}

fn reference_call(
    domain: &jig_domain_authority::Domain,
    authority: &jig_domain_authority::Authority,
    family: u64,
    call: jig_domain_authority::Call,
) -> jig_domain_authority::Answer {
    let ask = jig_domain_authority::CallAsk {
        project: 1,
        authority: authority.clone(),
        family: jig_domain_authority::Tools(family),
        call,
    };
    jig_domain_authority::check_call(domain, &ask, &mut skein_lib::Queue::uncapped())
}

#[path = "stock_set.rs"]
mod set;

#[test]
fn the_coordinator_prioritizes_relayed_questions() {
    let set = crate::stock::charter_set();
    assert!(set.goal.unwrap().contains("read your report note and the task tree first"));
    assert!(set.coordinator.unwrap().contains("answer before you go on with anything else"));
    assert!(set.coordinator.unwrap().contains("in the answer form naming its question"));
}

#[test]
fn the_coordinator_uses_existing_prerequisites_instead_of_promising_word_later() {
    let engine = engine(&generated());
    let coordinator = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let part = coordinator.parts.iter().find(|part| part.on.contains(jig_domain_tasks::Reasons::QUESTION)).unwrap();
    let words = core::str::from_utf8(&part.instructions).unwrap();
    assert!(words.contains("the change carrying it, a sibling's too, or a new one"));
    assert!(words.contains("never promising word later"));
}

#[test]
fn the_designer_allows_early_starts_but_orders_landings() {
    let words = crate::stock::charter_set().designer.unwrap();
    assert!(!words.contains("it starts the moment they have all landed"));
    assert!(!words.contains("c3 starts once both land"));
    assert!(
        words.contains("With `after`, a change may start from checked, unlanded dependencies but lands after them")
    );
    assert!(words.contains("c3 may start from their checked work, but lands after both"));
    assert!(words.contains(
        "If it needs landed results rather than checked work, specify what to check first and ask if it fails."
    ));
}

#[test]
fn the_implementer_leaves_failures_in_work_it_started_from() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains("`[Started from change N at <commit>, not landed]`\n  names a dependency's work and head"));
    assert!(words.contains("Failures there belong to it: don't fix or\n  record them as reds"));
    assert!(words.contains("If your checks pass, list them under `## Left`; if refused"));
    assert!(words.contains("`save`, then ask, naming the change and commit"));
}

#[test]
fn the_goal_answers_only_settled_choices() {
    let engine = engine(&generated());
    let coordinator = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let part = coordinator.parts.iter().find(|part| part.on.contains(jig_domain_tasks::Reasons::QUESTION)).unwrap();
    assert!(part.on.contains(jig_domain_tasks::Reasons::FIRST));
    let words = core::str::from_utf8(&part.instructions).unwrap();
    assert!(words.contains(
        "Never answer what you have not settled; an unresolved choice of your person's parks only what it names."
    ));
}

#[test]
fn the_coordinator_waits_for_started_from_dependencies_before_answering() {
    let engine = engine(&generated());
    let coordinator = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let part = coordinator.parts.iter().find(|part| part.on.contains(jig_domain_tasks::Reasons::QUESTION)).unwrap();
    let words = core::str::from_utf8(&part.instructions).unwrap();
    assert!(words.contains("`after` permits starting from checked, unlanded work,\n  named by `[Started from …]`"));
    assert!(words.contains("Failures there belong to that dependency, not a red\n  to record"));
    assert!(words.contains("If delivery passes, answer: leave it under `## Left`"));
    assert!(words.contains(
        "If refused,\n  defer the question until the dependency's end (`message`'s `defer`, `until`\n  that task); answer only once it lands"
    ));
    assert!(words.contains("The engine relays your\n  answer at once to the producer that started from it"));
    assert!(words.contains("its next run first merges\n  g\'s landing tip, then delivers"));
}

#[test]
fn the_coordinators_charter_makes_no_landing_or_close_out() {
    let set = crate::stock::charter_set();
    assert!(set.common.unwrap().contains("No agent merges or lands."));
    let goal = set.goal.unwrap();
    assert!(goal.contains("is left to the landing's CI. Only the closer lands g and ends the goal."));
    assert!(set.design.unwrap().starts_with("# How this project keeps design\n"));
    assert!(goal.contains("the core sends you g's landings once its first change is made"));
    assert!(goal.contains("Its result is their answer, and reaches you running or parked."));
    assert!(set.designer.unwrap().contains("Your changes' questions and failures reach you as you work"));
    let coordinator = set.coordinator.unwrap();
    assert!(coordinator.contains("one marked `wake`, or one whose result raises lines"));
    assert!(coordinator.contains("**A failure:** read its report."));
    assert!(coordinator.contains("**Your closer's escalation**"));
    assert!(coordinator.contains("Never write or land g yourself."));
    assert!(coordinator.contains("pass it up to your person with `decide_escalation`"));
}

#[test]
fn the_goals_words_leave_ci_selection_to_its_closer() {
    let set = crate::stock::charter_set();
    let goal = [set.common, set.goal, set.coordinator].map(|text| text.expect("stock goal file")).join("\n");
    for phrase in [
        "**A failure:** read its report.",
        "**Your closer's escalation**",
        "Deliver at any point, even while g lands: the closer lands the new head.",
        "Cut landing work into g before release: the closer waits and lands the new head.",
        "A check the project's guide asks for that no hook runs is left to the landing's CI.",
        "Run nothing: your `deliver` runs the project's `deliver` check where it has one",
        "No agent merges or lands.",
        "Only the closer lands g and ends the goal.",
    ] {
        assert!(goal.contains(phrase), "the goal's words say: {phrase}");
    }
    for removed in ["read_job", "full or docs", "check each acceptance item"] {
        assert!(!goal.contains(removed), "the goal retains no removed duty: {removed}");
    }
}

#[test]
fn the_coders_words_keep_unresolved_evidence_and_unknowns_in_left() {
    let set = crate::stock::charter_set();
    let coder = [set.common, set.implementer].map(|text| text.expect("stock coder file")).join("\n");
    for (what, phrases) in [
        ("acceptance evidence", ["**Done** is your acceptance", "**A new test must bite:**", "## Left"].as_slice()),
        ("requested measurements", &["what you don't know is unknown", "## Left"]),
        (
            "help preservation",
            &[
                "keep the requested change and unrelated base content",
                "a file the base deleted stays deleted unless the requested change needs it",
                "ask your requester why it went before you restore it",
                "Restore losses a review names",
                "never remove content just to pass a check",
            ],
        ),
    ] {
        for phrase in phrases {
            assert!(coder.contains(phrase), "{what}: the coder's words say: {phrase}");
        }
    }
}

#[test]
fn the_coordinators_wake_policy_wakes_on_a_failure_or_the_last_result() {
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 5).expect("stock coordinator");
    assert_eq!(charter.wake.results, jig_domain_tasks::ResultsWake::LastOrFailure);
}

#[test]
fn stock_charters_keep_their_workspace_families() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for charter in &defaults.charters {
        let number = charter.number;
        assert_eq!(charter.policy.inspect, number < 9 || number == 17);
        // Charter 17 takes this grant from charter 2 when settings are resolved.
        assert_eq!(charter.policy.shell, number == 2);
        assert_eq!(charter.policy.modify, number == 2 || number == 5 || number == 17);
        assert_eq!(charter.policy.agents, number == 2 || number == 5 || number == 17);
    }
}

#[test]
fn stock_agent_values_are_preserved_for_each_charter() {
    use skein_lib::Duration;
    let engine = engine(&generated());
    let stock = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    // The full model order for these same charters is pinned in
    // every_stock_charter_names_its_first_choices_and_the_rest.
    for (number, waiting, resume, turns, time, reserve, tools) in [
        (2, 10, true, 800, 28_800, 300, 514),
        (5, 0, false, 800, 28_800, 300, 991),
        (9, 10, true, 4, 300, 60, 2048),
        (10, 10, false, 2, 120, 60, 0),
        (11, 10, true, 64, 3600, 300, 3072),
        (13, 0, true, 800, 28_800, 300, 991),
        (14, 0, true, 800, 28_800, 300, 991),
        (15, 0, true, 800, 28_800, 300, 991),
        (16, 0, true, 800, 28_800, 300, 991),
        (17, 0, true, 0, 0, 300, 534),
    ] {
        let charter = stock.charters.iter().find(|charter| charter.number == number).expect("stock agent");
        assert_eq!(charter.hosts, jig_domain_core::fleet::Kinds::Workers, "charter {number}: hosts");
        assert_eq!(charter.spend, 78_032, "charter {number}: spend");
        let policy = &charter.policy;
        assert_eq!(policy.waiting, Duration::from_secs(waiting), "charter {number}: waiting");
        assert_eq!(policy.resume, resume, "charter {number}: resume");
        assert_eq!(policy.turns, turns, "charter {number}: turns");
        assert_eq!(policy.time, Duration::from_secs(time), "charter {number}: time");
        assert_eq!(policy.reserve_turns, 1, "charter {number}: reserve turns");
        assert_eq!(policy.reserve_time, Duration::from_secs(reserve), "charter {number}: reserve time");
        assert_eq!(policy.tools.0, tools, "charter {number}: host tools");
        assert_eq!(policy.call_timeout, Duration::from_secs(10), "charter {number}: call timeout");
    }
}

#[test]
fn the_full_stock_policy_fits_the_settings_form_and_the_client_preset() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let policy = defaults.policies.get(&1).expect("stock policy 1");
    let count = u32::try_from(policy.policy.ceiling.delegation.kinds.len()).expect("stock executor count");
    let document = jig_domain_core::reads::SettingDocument {
        project: None,
        overlay: None,
        setting: jig_domain_core::settings::Setting::Policy(1),
        revision: 1,
        value: Some(jig_domain_core::settings::Value::Policy(Box::new(policy.clone()))),
        application: None,
        proposed: None,
    };
    temper_engine_smith::settings_text(&jig_domain_core::SettingsAnswer::Setting(document.clone()), None, &[])
        .expect("the full stock policy fits the standard settings form");
    let preset = temper_client_tools::limits::client().client;
    let limits = jig_client_protocol_link::Limits::new(preset.domain, preset.exchanges).expect("client limits");
    let wire = jig_protocol_engine_clients::translate::settings::setting_document(&document, &[], limits.wire())
        .expect("the full stock policy fits the client wire limits");
    let restored = jig_client_protocol_link::translate::settings::restore_setting_document(&wire, &limits)
        .expect("the full stock policy fits the client preset");
    let Some(jig_client::contract::SettingValue::Policy(restored)) = restored.value else { panic!("stock policy") };
    assert_eq!(restored.ceiling.delegation.kinds.len(), count, "the stock delegation fits whole");
}

#[test]
fn the_stock_chat_charter_holds_no_settings_tools_and_ask_temper_holds_them() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let settings = jig_domain_core::ToolFamilies::JIG.settings;
    let tools =
        |number| defaults.charters.iter().find(|charter| charter.number == number).expect("charter").policy.tools;
    assert_eq!(tools(17).0 & settings, 0, "the stock chat is offered no settings tools");
    assert_ne!(tools(11).0 & settings, 0, "Ask temper is offered the settings tools");
    let policy = &defaults.policies.get(&1).expect("stock policy 1").policy;
    assert_ne!(policy.roles[0].authority.tools.0 & settings, 0, "the project's authority holds the family");
}

#[test]
fn ask_temper_is_charter_11_and_template_5() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 11).expect("Ask temper charter");
    assert_eq!(charter.policy.instructions.as_ref(), ASK_INSTRUCTIONS.as_bytes());
    let words = core::str::from_utf8(&charter.policy.instructions).unwrap();
    assert!(words.contains(temper_engine_smith::ADDRESSES));
    assert!(words.contains("What reaches a person is written in `.temper/ways.toml`, by kind and by path set."));
    ask_design_first_rules(words);
    assert!(words.len() <= 10_240, "Ask temper's instructions fit in 10 KB");
    for heading in [
        "## temper, as you explain it",
        "## Finding out",
        "## Answering",
        "## Configuring",
        "## Showing",
        "## Remembering",
        "## Your voice",
    ] {
        assert!(words.contains(heading), "missing {heading}");
    }
    let (_, finding_out) = words.split_once("## Finding out\n\n").expect("Finding out part");
    let (finding_out, _) = finding_out.split_once("## Answering").expect("Answering follows Finding out");
    assert!(
        finding_out.contains(concat!(
            "\nEach answer ends with the addresses one level down. Read the summary first, then what it points to.\n",
            r#"An answer ending more:, or a list saying "or more" or "none on this page", goes on: read on with see more TOKEN before you say a thing is not there, or say you read only part."#,
            "\n",
        )),
        "Finding out must say how to handle a list read only in part"
    );
    let (_, configuring) = words.split_once("## Configuring\n\n").expect("Configuring part");
    let (configuring, _) = configuring.split_once("## Showing").expect("Showing follows Configuring");
    for words in [
        "This project's `.temper/`:",
        "A chat in its own copy lands changes",
        "This deployment: propose its settings for an owner to accept.",
        "`run-confinement` lists projects to fence at assignment; it never changes an assigned attempt.",
        "Your own: your dial and what I remember about you.",
        &format!("This machine's `{}`: its operator edits it, then restarts temper.", temper_config_shell::FILE),
        "Say pressing it opens a new chat with the words unsent",
        r#"How work runs' "Describe a way" or a way's "Change""#,
        concat!(
            "Hand off requests to start, change or end a standing role the same way: ",
            "its file in `.temper/roles/` and its charter in `.temper/charters/`. ",
            "Never start a role or propose its settings.",
        ),
    ] {
        assert!(configuring.contains(words), "Configuring must say {words:?}");
    }
    let (_, block) = configuring.split_once("\n```chat\n").expect("top-level chat fence");
    let (request, _) = block.split_once("\n```\n").expect("closed chat fence");
    assert!(!request.trim().is_empty() && request.len() <= 4_096, "the example fits the hand-off");
    assert!(request.contains(".temper/landing.toml"), "an example request for the chat to land");
    assert!(!words.contains("project-questions") && !words.contains("change-question routes"));
    assert!(configuring.contains("A new template, charter or policy takes the lowest number from 33 that the settings don't hold and a name of its own that no item of its kind has, never a stock item's; a stock item keeps its name. A model you add takes the highest free number."));
    assert!(configuring.contains("With it, write charter-words for each charter, saying in their terms what it does. A way's headline and line belong in its file."));
    assert!(configuring.lines().any(|line| line == r#"Once you understand their way of working, keep "How this project works" with document: a section a topic, open questions last. Draw in it what it describes, as Showing says: a proposal that waits from its own view until it is decided, never the project's path. In your reply, say in one sentence what the document now adds; never repeat its text."#));
    assert!(!configuring.contains("the project's path from its view"));
    let (_, remembering) = words.split_once("## Remembering\n\n").expect("Remembering part");
    let (remembering, _) = remembering.split_once("## Your voice").expect("Your voice follows Remembering");
    assert_eq!(
        remembering,
        r#"remember keeps a few lines about this person across their chats; they see and edit them. Keep only what they ask you to keep ("remember that…"), and say in your reply that you kept it. Never keep what a read answers (settings, their history, proposals and their reasons are records already), a guess about them, or a secret. Others in this project may read this chat, so name a kept line only when the person asks about it. Where a kept line and a read disagree, the read is right. Nothing kept widens what you may do. When the list is full, ask them which line to change or drop.

"#
    );
    let (_, showing) = words.split_once("## Showing\n\n").expect("Showing part");
    let (showing, _) = showing.split_once("## Remembering").expect("Remembering follows Showing");
    assert_eq!(
        showing,
        r#"Draw whatever a picture says faster than words, in a reply and in the document. Draw what exists from a view, a fenced block naming it:
```view
charter N
```
Views: charter N · proposal tN/K, which draws the path before and after; a charter takes @revision N, the newest when left out. Never draw by hand what a view shows.
Draw nothing of the project's .temper/: read see ways to answer in words, and where a picture of a way would help, name How work runs, where each way is drawn, and for a change its "Describe a way" or a way's "Change".
Sketch only what does not exist yet, an idea or a what-if, as a flow: a fenced block, info string mermaid, first line flowchart LR or flowchart TD, then accTitle: its name, then one path joined by -->, each node id[Name<br>caption], who acts in its caption, :::strong after the one that matters:
```mermaid
flowchart LR
accTitle: Two approvals before main
p[Produce<br>an agent] --> c[CI<br>code] --> r[Review<br>an agent] --> a[Two of you<br>approve]:::strong --> m[Merge<br>code]
```
A flow is one path: draw each path as a flow of its own, and set options side by side in a table. A branch, a merge, an edge's label or another shape shows as code, so write none.

"#
    );
    for excluded in ["path OWNER/NAME", "Views: path", "see ways for"] {
        assert!(!showing.contains(excluded), "Showing excludes the project's path: {excluded}");
    }
    for excluded in ["queue", "task N tree", "task N timeline", ":::code", ":::agent", ":::person"] {
        assert!(!showing.contains(excluded), "Showing excludes {excluded} until M3b");
    }
    let mut expected = defaults.templates.iter().find(|template| template.number == 1).unwrap().clone();
    expected.number = 5;
    expected.name = Some(b"ask-temper".as_slice().into());
    expected.shown = b"ask".as_slice().into();
    expected.executor = jig_domain_people::TemplateExecutor::Charter(11);
    assert_eq!(*defaults.templates.iter().find(|template| template.number == 5).unwrap(), expected);
}

#[test]
fn the_standing_role_resumes_in_parts_and_keeps_its_period_budget() {
    use jig_domain_people::{TemplateBudget, TemplateDeadline, TemplateExecutor};
    use jig_domain_tasks::{EndedBy, Flags, Reasons, ResultsWake, Retention};
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 13).expect("standing role charter");
    let text = include_str!("../stock/role.md");
    let mut sections = text.split("## ");
    assert_eq!(sections.next(), Some(""));
    let sections: Box<[_]> = sections.map(|section| section.split_once('\n').expect("heading line")).collect();
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].0, "shared");
    assert_eq!(sections[1].0, "part, on: first");
    assert_eq!(charter.policy.instructions.as_ref(), sections[0].1.trim_matches('\n').as_bytes());
    assert_eq!(charter.parts.len(), 2);
    let work_reasons = Reasons(Reasons::ALL.0 & !(Reasons::FIRST.0 | Reasons::TIMER.0));
    for ((part, reasons), (_, words)) in charter.parts.iter().zip([Reasons::FIRST, work_reasons]).zip(&sections[1..]) {
        assert_eq!(part.on, reasons);
        assert_eq!(part.instructions.as_ref(), words.trim_matches('\n').as_bytes());
    }
    assert!(charter.policy.resume);
    assert_eq!(charter.policy.waiting, skein_lib::Duration::ZERO);
    assert_eq!(charter.policy.tools.0, 991);
    assert!(!charter.policy.inspect && !charter.policy.modify && !charter.policy.shell && !charter.policy.agents);
    assert!(charter.documents.is_empty());
    let coordinator = defaults.charters.iter().find(|charter| charter.number == 5).unwrap();
    assert_eq!(charter.wake, jig_domain_tasks::WakePolicy { results: ResultsWake::Each, ..coordinator.wake });
    assert_eq!((charter.policy.turns, charter.policy.time), (coordinator.policy.turns, coordinator.policy.time));
    assert_eq!((charter.policy.reserve_turns, charter.policy.reserve_time), (1, skein_lib::Duration::from_secs(300)));
    let template = defaults.templates.iter().find(|template| template.number == 7).expect("standing role template");
    assert_eq!(template.shown.as_ref(), b"standing role");
    assert_eq!(template.executor, TemplateExecutor::Charter(13));
    assert_eq!(template.budget, TemplateBudget::Given);
    assert_eq!(template.deadline, TemplateDeadline::None);
    assert_eq!(
        template.cadence,
        Some(jig_domain_tasks::Cadence {
            anchor: skein_lib::Wall::from_nanos(1_796_623_200_000_000_000), // 2026-12-07 06:00 UTC
            period: skein_lib::Duration::from_secs(604_800),                // 7 days
        }),
    );
    assert_eq!(template.tracked, None);
    assert_eq!(template.label, 3);
    assert_eq!(
        template.flags,
        Flags { ended_by: EndedBy::Standing, conversation: false, listed: true, retention: Retention::Kept }
    );
    assert_eq!(template.contract, defaults.templates[0].contract);
    assert!(template.llm.is_none());
    assert!(defaults.rules.ceiling.delegation.kinds.contains(&jig_domain_authority::Executor::Charter(13)));
}

#[test]
fn the_milestone_is_a_tracked_requester_ended_gathering_template() {
    use jig_domain_people::{TemplateBudget, TemplateDeadline, TemplateExecutor};
    use jig_domain_tasks::{Contract, EndedBy, Flags, Retention};
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let template = defaults.templates.iter().find(|template| template.number == 8).expect("milestone template");
    assert_eq!(
        *template,
        jig_domain_core::Template {
            cadence: None,
            name: Some(b"milestone".as_slice().into()),
            number: 8,
            shown: b"milestone".as_slice().into(),
            executor: TemplateExecutor::Chosen,
            contract: Contract::Report { words: engine.limits.core.tasks.result_bytes },
            shallower: 1,
            budget: TemplateBudget::Given,
            deadline: TemplateDeadline::None,
            tracked: Some(1),
            flags: Flags {
                ended_by: EndedBy::Requester,
                conversation: false,
                listed: true,
                retention: Retention::Kept
            },
            label: 4,
            grace: None,
            llm: None,
            resources: Box::new([]),
        }
    );
    for role in &defaults.policies.get(&1).unwrap().policy.roles {
        if role.number <= 2 {
            assert!(role.authority.delegation.kinds.contains(&jig_domain_authority::Executor::Procedure(2)));
        }
    }
    jig_accepts_stock_settings(defaults, &engine);
}

#[test]
fn only_template_two_is_a_stock_goal_choice() {
    use jig_client::contract as c;
    use jig_domain_tasks::EndedBy;
    use temper_client_view_kit as view;
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let root = view::root_in_project(Some(view::PROJECT));
    let mut me = root.pages().me(root.client()).unwrap().clone();
    let project = me.projects.get_mut(0).unwrap();
    project.templates = skein_lib::List::uncapped();
    for template in &defaults.templates {
        let mut client = view::goals::template(template.number, &template.shown, template.tracked.is_some());
        client.name.clone_from(&template.name);
        client.flags.ended_by = match template.flags.ended_by {
            EndedBy::Requester => c::EndedBy::Requester,
            EndedBy::Result => c::EndedBy::Result,
            EndedBy::Standing => c::EndedBy::Standing,
            EndedBy::Closer(closer) => c::EndedBy::Closer(c::Closer { connector: closer.connector, code: closer.code }),
        };
        project.templates.push(client).unwrap();
    }
    for words in [view::words(), view::browser_words()] {
        let ways = temper_client_view_parts::common::goals::ways(&me, view::PROJECT, &words);
        let numbers: Box<[_]> = ways.iter().map(|way| way.number).collect();
        assert_eq!(numbers.as_ref(), [2]);
    }
}

#[test]
fn the_porter_owns_and_controls_its_follows() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let porter = defaults.charters.iter().find(|charter| charter.number == 16).unwrap();
    let shared = core::str::from_utf8(&porter.policy.instructions).unwrap();
    for guidance in [
        "You own the follows that name you",
        "their producers' questions reach you from their follow task",
        "answer them as your own work's",
        "Their changes' holds reach you; decide them",
        "Act with the `follow` tool: merge what touches the same code, hold with why, and skip what needs no port with why",
        "When your follow task is held for spend, raise its budget from yours with `amend` and release it, or ask your person",
        "A port with no follow you make as changes of your own",
    ] {
        assert!(shared.contains(guidance), "porter guidance: {guidance}");
    }
    assert!(!shared.contains("until follows have their own designed work"));
    let role = defaults.charters.iter().find(|charter| charter.number == 13).unwrap();
    let shared = core::str::from_utf8(&role.policy.instructions).unwrap();
    assert!(shared.contains("Act on the follows you own with the `follow` tool"));
    assert!(shared.contains("their producers' questions reach you from their follow task"));
}

#[test]
fn the_standing_roles_choose_by_the_ways_in_their_briefs() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for number in [13, 14, 15, 16] {
        let charter = defaults.charters.iter().find(|charter| charter.number == number).unwrap();
        let shared = core::str::from_utf8(&charter.policy.instructions).unwrap();
        assert!(
            shared.contains("Start work with `start`; choose a way by its words in your brief's *Ways*."),
            "charter {number} must tell the role how to choose a way"
        );
        let later = core::str::from_utf8(&charter.parts[1].instructions).unwrap();
        assert!(
            later.contains("Use `start`; choose by the words in *Ways*."),
            "charter {number} must give the same guidance on later wakes"
        );
    }
}

#[test]
fn stock_goal_charters_let_changes_default_to_the_held_branch() {
    let set = crate::stock::charter_set();
    for (name, words) in [("goal", set.goal), ("designer", set.designer), ("coordinator", set.coordinator)] {
        assert!(!words.unwrap().contains(r#""landing": "goal""#), "{name} names a landing instead of inheriting it");
    }
}

#[test]
fn stock_roles_start_file_changes_instead_of_proposing_settings() {
    const ROLE: &str = "Use `start` to propose a change of your role's file in `.temper/roles/` for its wakes, topics, grant or budget, or of your charter's file in `.temper/charters/` for its rules.";
    const AREA: &str = "Propose your own area's words with `start` in the home's `.temper/areas.toml` if it holds one.";
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for (number, own_area_words) in [(13, true), (14, false), (15, true), (16, true)] {
        let charter = defaults.charters.iter().find(|charter| charter.number == number).unwrap();
        let shared = core::str::from_utf8(&charter.policy.instructions).unwrap();
        assert!(shared.contains(ROLE), "charter {number} starts a change of its file or its charter's file");
        assert_eq!(shared.contains(AREA), own_area_words, "charter {number}");
        for words in core::iter::once(shared)
            .chain(charter.parts.iter().map(|part| core::str::from_utf8(&part.instructions).unwrap()))
        {
            for retired in ["propose_settings", "role start"] {
                assert!(!words.contains(retired), "charter {number} names {retired}");
            }
        }
    }
}

#[test]
fn the_specialized_roles_keep_the_standing_policy_and_load_their_parts() {
    use jig_domain_authority::Executor;
    use temper_engine_domain_forge::settings::Value;
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let standing = defaults.charters.iter().find(|charter| charter.number == 13).unwrap();
    let configured = fixtures::engine();
    let limits = crate::limits::engine(&configured.jig.limits, &configured.limits).unwrap();
    let stock = crate::stock::forge(&limits);
    for (number, name, text, words) in [
        (
            14,
            b"triager".as_slice(),
            include_str!("../stock/triager.md"),
            "Routes what comes in to its area's owner, and triages what fits no area.",
        ),
        (
            15,
            b"prover",
            include_str!("../stock/prover.md"),
            "Owns its area's tests: triages their reds and flakes and makes the repairs.",
        ),
        (16, b"porter", include_str!("../stock/porter.md"), "Keeps its area's port in step with its source."),
    ] {
        let charter = defaults.charters.iter().find(|charter| charter.number == number).expect("stock role");
        let mut sections = text.strip_prefix("## shared\n").unwrap().split("\n## ");
        let shared = sections.next().unwrap().trim_matches('\n');
        assert_eq!(charter.policy.instructions.as_ref(), shared.as_bytes());
        let mut expected = standing.clone();
        expected.number = number;
        expected.name = Some(name.into());
        expected.policy.instructions = shared.as_bytes().into();
        for (part, section) in expected.parts.iter_mut().zip(sections) {
            let (heading, words) = section.split_once('\n').unwrap();
            let on = heading.strip_prefix("part, on: ").unwrap();
            let mut reasons = jig_domain_tasks::Reasons::EMPTY;
            for name in on.split(", ") {
                reasons = reasons.union(jig_domain_tasks::Reasons::named(name.as_bytes()).unwrap());
            }
            assert_eq!(part.on, reasons);
            part.instructions = words.trim_matches('\n').as_bytes().into();
        }
        assert_eq!(charter, &expected, "only name and instructions differ for charter {number}");
        assert!(shared.contains("Never accept your own proposal"));
        assert!(shared.contains("Never change what is outside your area"));
        assert!(shared.contains("Before every park, write your Now"));
        assert!(shared.contains("`finding` tool's `list`"));
        let line = stock.iter().find(|item| (item.kind, item.number) == (9, number)).unwrap();
        assert_eq!(line.value.value, Value::CharterWords(words.as_bytes().into()));
        let policy = &defaults.policies.get(&1).unwrap().policy;
        for authority in [&defaults.rules.ceiling, &policy.ceiling, &policy.roles[0].authority] {
            assert!(authority.delegation.kinds.contains(&Executor::Charter(number)));
        }
    }
}

#[test]
fn the_standing_role_talks_keeps_a_session_line_and_reports_at_its_cadence() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 13).expect("standing role charter");
    let shared = core::str::from_utf8(&charter.policy.instructions).unwrap();
    assert!(shared.contains("Add it to my rules?"));
    assert!(shared.contains("1. Yes, add it"));
    assert!(shared.contains("Tell it something else"));
    assert!(shared.contains(
        "on yes use `start` to start a change of your charter's file with the rule added, its brief naming the talk"
    ));
    assert!(shared.contains("your person reviews and lands it, and name the change"));
    assert!(shared.contains("An instruction for the work at hand goes in your Now"));
    assert!(shared.contains("A decision becomes a record"));
    assert!(shared.contains("Give `headline` in plain words: one line of at most 80 characters"));
    assert!(shared.contains("first line and your status on Team and in a talk"));
    assert!(shared.contains("Give the rest in `body`"));
    assert!(shared.contains("write the note described `report` in your own task scope, whole, replacing last week's"));
    assert!(shared.contains("what you spent, from your brief's period line"));
    let first = core::str::from_utf8(&charter.parts[0].instructions).unwrap();
    assert!(shared.contains("At each turn of your cadence (`cadence`), you wake to write your weekly report"));
    assert!(!shared.contains("your timer wakes you"));
    assert!(!first.contains("weekly report"));
    let work = core::str::from_utf8(&charter.parts[1].instructions).unwrap();
    assert!(!work.contains("weekly report"));
}

#[test]
fn jig_accepts_every_stock_standing_charter_with_a_cadence_part() {
    use jig_domain_tasks::Reasons;
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for number in [13, 14, 15, 16] {
        let charter =
            defaults.charters.iter().find(|charter| charter.number == number).expect("stock standing charter");
        assert!(charter.parts.iter().any(|part| part.on.0 & Reasons::CADENCE.0 != 0), "charter {number}");
    }
    jig_accepts_stock_settings(defaults, &engine);
}

fn jig_accepts_stock_settings(mut defaults: jig_domain_core::settings::Defaults, engine: &config::Engine) {
    defaults.providers = config::llm::provider_values(&engine.llm);
    let current = jig_domain_core::settings::Current::new(defaults, &engine.limits.core, &[]);
    let core = config::core(engine, [1; 16], 7);
    assert_eq!(
        jig_domain_core::settings::check(&current, &core.settings, &core.connectors, &engine.limits.core),
        Ok(())
    );
}

#[test]
fn stock_models_keep_a_five_minute_cache_except_the_scripted_one() {
    let models = crate::stock::models(&with_scripted(engine(&generated()).llm));
    assert_eq!(models.len(), 13);
    for model in models {
        assert_eq!(model.model.cache_life_ms, if model.model.name.as_ref() == b"demo" { 0 } else { 300_000 });
    }
}

fn ask_design_first_rules(words: &str) {
    assert!(words.contains("confirm all required design landed into g before dispatching coding"));
    assert!(words.contains("A push, delivery or designer report is insufficient"));
    assert!(words.contains("Use after only for live prerequisites"));
    assert!(words.contains("cite design's repository path and section in words; omit its ended task from after"));
}

#[test]
fn each_charters_run_bytes_floor_names_that_charter() {
    use jig_domain_core::settings::Setting;
    let engine = engine(&without_projects());
    for charter in &crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes).charters
    {
        let mut defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
        // Isolate each run policy from larger stock runs.
        defaults.charters = Box::new([charter.clone()]);
        let resolved =
            jig_domain_core::settings::charters::resolved(charter, &defaults.models, &engine.limits.core).unwrap();
        let needed = jig_domain_core::charter_owned_bytes(&resolved).unwrap();
        let mut limits = engine.limits;
        limits.core.run_bytes = u32::try_from(needed).unwrap();
        assert_eq!(crate::stock::floors(&defaults, &limits), Ok(()));
        limits.core.run_bytes -= 1;
        assert_eq!(
            crate::stock::floors(&defaults, &limits),
            Err(crate::stock::Floor {
                limit: b"core.run_bytes",
                configured: needed - 1,
                needed,
                setting: Setting::Charter(charter.number),
            })
        );
    }
}
#[test]
fn person_requested_charters_name_their_person_when_speaking_of_them() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for number in [5, 13, 14, 15, 16] {
        let charter = defaults.charters.iter().find(|charter| charter.number == number).expect("person's charter");
        let words = core::str::from_utf8(&charter.policy.instructions).unwrap();
        let paragraph = words
            .split("\n\n")
            .find(|paragraph| paragraph.contains("[Requested by person N, NAME]"))
            .expect("paragraph naming the person");
        for phrase in [
            "name after their number",
            "same person N",
            "ask and address them by number as before",
            "rather than to them",
            "decided",
            "question and why",
            "a report",
            "a finding",
            "a question to someone else",
            "their name:",
            "Sam asked to reopen pull #1292",
            "never \"person N\" or \"the user\"",
            "A line with no name, or a requester that is a task, leaves",
        ] {
            assert!(paragraph.contains(phrase), "charter {number}: {phrase}");
        }
        let fallback = if number == 5 { "\"your requester\"" } else { "\"your person\"" };
        assert!(paragraph.contains(fallback), "charter {number}: {fallback}");
    }
}

#[test]
fn goals_changes_and_roles_open_with_titles_for_a_person() {
    let rule = "with a title line: at most 60 characters naming the work in plain words, with no draft codes or internal names, as Store shape · history in task logs; the rest follows on the lines below.";
    for words in [
        include_str!("../stock/role.md"),
        include_str!("../stock/triager.md"),
        include_str!("../stock/prover.md"),
        include_str!("../stock/porter.md"),
    ] {
        let shared = words.strip_prefix("## shared\n").unwrap().split_once("## part, on:").unwrap().0;
        assert!(shared.contains(&format!("Open the words of each start {rule}")));
        assert!(!words.contains("Store shape S7"));
    }
}

#[test]
fn a_goal_is_told_to_call_decided_before_it_asks() {
    let decision =
        "Write the question in one sentence, the situation as a person reads it, and each option in one line.";
    for (words, prefix) in [
        (include_str!("../stock/role.md"), "Before asking your person"),
        (include_str!("../stock/triager.md"), "Before asking your person about anything but findings, call `decided`"),
        (include_str!("../stock/prover.md"), "Before asking your person"),
        (include_str!("../stock/porter.md"), "Before asking your person"),
    ] {
        let shared = words.strip_prefix("## shared\n").unwrap().split_once("## part, on:").unwrap().0;
        let asking = shared.split("\n\n").find(|paragraph| paragraph.starts_with(prefix)).expect(prefix);
        assert!(asking.contains(decision));
    }
    let goal = crate::stock::charter_set().goal.unwrap();
    let asking = goal
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("**Asking your requester.**"))
        .expect("goal's asking paragraph");
    assert!(asking.contains("Write its question in one sentence, the situation as a person reads it, and each option in one line; commits, figures and task or pull numbers go in its why. On Decided, carry on with it and ask no one; on Ask, ask as the answer says."));
    assert!(!asking.contains(".temper/ways.toml"));
    assert!(asking.contains(
        "Where you ask your requester about a question your work asked you, defer that question with `message` \
         until their answer, or their person task's end."
    ));
    assert!(goal.contains("`decide_escalation`, which passes an escalation up"));
    for words in [
        "Before you ask anything, call `decided`",
        "the question, its options, the one you'd take, why, its kind, the paths",
        "`under` where an item your brief lists under \"What may be decided for your person\" covers it",
        "other for what fits none of the eleven",
        "On Decided, carry on with it and ask no one; on Ask, ask as the answer says.",
        "If you're told a decision was overturned, ask it with `message`",
    ] {
        assert!(goal.contains(words), "{words}");
    }
}

#[test]
fn the_standing_role_defers_a_question_it_asks_its_person_about() {
    let words = include_str!("../stock/role.md");
    let shared = words.strip_prefix("## shared\n").unwrap().split_once("## part, on:").unwrap().0;
    let asking = shared
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("Before asking your person"))
        .expect("role's asking paragraph");
    assert!(asking.contains(
        "Where you ask your person about a question your work asked you, defer that question with `message` \
         until their answer, or their person task's end."
    ));
}

#[test]
fn the_triager_reads_what_it_holds_and_defers_only_for_answers() {
    let words = include_str!("../stock/triager.md");
    let mut paragraphs = words.strip_prefix("## shared\n\n").unwrap().split("\n\n");
    assert!(paragraphs.next().unwrap().starts_with(
        "You are the project's triager. Your brief's What you hold lists the findings you hold, oldest first; read the rest, and the project's areas and their owners' words, with the `finding` tool's `list`."
    ));
    assert_eq!(
        paragraphs.next().unwrap(),
        "Settle each finding you hold with one act, or defer it with the `finding` tool's `defer` until an answer you asked for, `why` in a line. Findings you mean to act on together go together: route them as one, or put them on the backlog. A finding you heard and left is reminded every 30 minutes until you settle or defer it."
    );
    let (_, first) = words.split_once("## part, on: first\n\n").unwrap();
    let (first, _) = first.split_once("\n\n## part, on:").unwrap();
    assert!(first.contains("Read What you hold, and triage or defer each finding in it."));
}

#[test]
fn the_triager_sorts_reds_before_repairing() {
    let words = include_str!("../stock/triager.md");
    let shared = words.strip_prefix("## shared\n").unwrap().split_once("## part, on:").unwrap().0;
    let (_, reds) = shared.split_once("\n\nA red after landing").expect("red guidance");
    let (reds, _) = reds.split_once("\n\nOpen the words").expect("titles after red guidance");
    for rule in [
        "Sort each red or group one act settles: group by culprit where you can, and group those with no culprit",
        "Use the `finding` tool's `show` to read the current blame; the body describes the filing",
        "Keep `owned` or `moved` blame if it is still right; do not call `blame` again just to confirm it",
        "Before a repair, confirm or move `suspected` blame on evidence. Use `blame` for that or to correct wrong blame",
        "`commit` the landing or omit it for none, `why` your reason. Sort again after moving blame",
        "A culprit still live may have its red routed to it",
        concat!(
            "Routine: a bug with a clear repair within what the culprit was asked to do, ",
            "such as a small bug or an assumption that no longer holds. ",
            "Call `repair` directly, with `numbers` the findings and `words` your sort, opening with a title line ",
            "of at most 60 characters that says in plain words what broke and since what, the culprit read from ",
            "the red's blame, as \"Repair 10 tests that broke when handed-work tracking landed\", then an empty line.",
        ),
        "your person reads it under Decided for you",
        "Product decision or bigger issue the red surfaces: `escalate` with `because` `decision`",
        "A repair's product question goes the same way",
        "Flake: a failure of load or of the machine that failed again alone; `drop` it, saying so",
        "On a refusal, do what its words say",
        "Escalate if told `ask before repairing` or if funds are short",
        "A repair starts your default way",
        "Name `way` for another way your grant names",
        "At the live repair cap, wait for a repair to end",
        "If an escalation is still open, wait for its answer",
        "On an overturned repair, `cancel` its task if it is still live",
    ] {
        assert!(reds.contains(rule), "{rule}");
    }
    for old in ["`decided`", "classes item", "`under`", "person task", "`delegate`"] {
        assert!(!reds.contains(old), "red guidance must not call for {old}");
    }
}

#[test]
fn the_triager_is_told_to_group_findings_and_ask_once_a_group() {
    let words = include_str!("../stock/triager.md");
    let shared = words.strip_prefix("## shared\n").unwrap().split_once("## part, on:").unwrap().0;
    let (_, grouping) = shared.split_once("\n\nGroup what you keep: ").expect("grouping guidance");
    let (grouping, _) = grouping.split_once("\n\nA red after landing").expect("red guidance after grouping");
    for rule in [
        "the findings one act would settle, by what they are",
        "For findings other than reds, when a choice starts work, first call `decided` with kind `findings` and no paths",
        "On Decided, carry out your recommended choice; your person reads it under Decided for you",
        "On Ask, `escalate` with `because` `decision`",
        "call the `finding` tool's `escalate` once a group",
        "`numbers` (1 to 16 findings, oldest first)",
        "`question` in one sentence",
        "`context` on what they share and what the choices weigh",
        "`choices` one line each with the recommended first",
        "the group's `noun` and `phrase`. For one finding use a singular noun",
        "Set `repair` to the choice that starts a repair, counting from zero, if there is one",
        "Use `because` `class` after `repair`'s `routine repairs ask` refusal, and `decision` for your own sort",
        concat!(
            "For reds, if the answer takes the repair choice, call `repair` with the escalation's number in ",
            "`answered` and, in `words`, a title line as for a routine repair, then an empty line and the decision.",
        ),
        "Otherwise `backlog`, `drop` or `hand` as the answer's words say",
        "For other findings, carry the answer out one act a finding with the `finding` tool and the work you start; a reply in words is your person's direction",
    ] {
        assert!(grouping.contains(rule), "{rule}");
    }
    for old in ["Findings:", "Group:", "Choice:", "person task", "`delegate`"] {
        assert!(!grouping.contains(old), "grouping guidance must not call for {old}");
    }
}

#[test]
fn the_triager_writes_what_its_person_reads_in_plain_words() {
    let words = include_str!("../stock/triager.md");
    let shared = words.strip_prefix("## shared\n").unwrap().split_once("## part, on:").unwrap().0;
    let (_, asking) = shared
        .split_once("\n\nTo ask about findings, call the `finding` tool's `escalate` once a group")
        .expect("finding questions");
    let (_, rest) = asking.split_once("\n\n").expect("paragraph after finding questions");
    let (plain_words, following) = rest.split_once("\n\n").expect("paragraph before answering reds");
    assert_eq!(
        plain_words,
        concat!(
            "Write what your person reads for someone who knows software but not this code. ",
            "A question is one sentence that says what's wrong and what to decide: ",
            "\"Should we fix repositories getting stuck when a permission check fails?\" ",
            "Context is at most four sentences: what happened, what it means for the project, ",
            "and what you know and don't (\"found by reading the code; not seen happen\"). ",
            "Use the work's own plain terms. Write no file paths, function or type names, seeds, ",
            "run, task or finding numbers, tier names, or shorthand of your own. ",
            "Round figures so they read: 2.52 MB against a 2.3 MB limit. ",
            "The card names the findings and marks the recommended choice, so your words do neither. ",
            "Each choice is a plain act on one line. You carry out the answer yourself: ",
            "never ask your person to start the work or to tell you its number.",
        )
    );
    assert!(following.starts_with("For reds, if the answer takes the repair choice"));
}

#[test]
fn asks_always_is_told_every_answer_is_ask() {
    assert!(
        crate::stock::charter_set()
            .goal
            .unwrap()
            .contains("If your words hold the line `Asks: always`, every answer is Ask.")
    );
}

#[test]
fn every_stock_charter_names_its_first_choices_and_the_rest() {
    let mut unnamed = engine(&generated());
    unnamed.llm.models = unnamed
        .llm
        .models
        .into_iter()
        .filter(|model| {
            model.model.name.as_ref() != b"claude-opus-5-5"
                && model.model.name.as_ref() != b"gpt-6.2-sol"
                && model.model.name.as_ref() != b"gpt-6.2-astra"
        })
        .collect();
    unnamed.llm.models.reverse();
    let ordinary: &[&str] = &[
        "claude-opus-5-5",
        "gpt-6.2-sol",
        "claude-sonnet-5-5",
        "gpt-6.1-terra",
        "claude-fable-5-2",
        "gpt-6.2-astra",
        "gpt-6.3-astra",
        "claude-opus-5-6",
    ];
    let astra_first: &[&str] = &[
        "claude-opus-5-5",
        "gpt-6.2-astra",
        "gpt-6.2-sol",
        "claude-sonnet-5-5",
        "gpt-6.1-terra",
        "claude-fable-5-2",
        "gpt-6.3-astra",
        "claude-opus-5-6",
    ];
    let code_first: &[&str] = &[
        "gpt-6.2-sol",
        "claude-sonnet-5-5",
        "claude-opus-5-5",
        "gpt-6.1-terra",
        "claude-fable-5-2",
        "gpt-6.2-astra",
        "gpt-6.3-astra",
        "claude-opus-5-6",
    ];
    let fallback: &[&str] =
        &["claude-sonnet-5-5", "gpt-6.1-terra", "claude-fable-5-2", "gpt-6.3-astra", "claude-opus-5-6"];
    let single: &[&str] = &["gpt-6.1-sol"];
    for (llm, ordinary, astra_first, code_first) in [
        (single_engine().llm, single, single, single),
        (engine(&generated()).llm, ordinary, astra_first, code_first),
        (engine(&temper_config_shell::init_document(false)).llm, ordinary, astra_first, code_first),
        (unnamed.llm, fallback, fallback, fallback),
    ] {
        let defaults = crate::stock::checked_with(llm.models.clone(), 10_660).expect("representable stock");
        for charter in &defaults.charters {
            let has_astra_first = [5, 11].contains(&charter.number);
            let codes = [2, 4].contains(&charter.number);
            let names = if has_astra_first {
                astra_first
            } else if codes {
                code_first
            } else {
                ordinary
            };
            assert!(charter.rest);
            let first_choices: &[&[u8]] = if has_astra_first {
                &[b"claude-opus-5-5", b"gpt-6.2-astra", b"gpt-6.2-sol"]
            } else if codes {
                &[b"gpt-6.2-sol", b"claude-sonnet-5-5"]
            } else {
                &[b"claude-opus-5-5", b"gpt-6.2-sol"]
            };
            let choices: Box<[_]> =
                core::iter::once(&charter.policy.model).chain(&charter.policy.alternatives).collect();
            if choices.iter().any(|model| first_choices.contains(&model.name.as_ref())) {
                assert!(choices.iter().all(|model| first_choices.contains(&model.name.as_ref())));
            } else {
                assert_eq!(choices.len(), 1);
                let first = defaults.models.iter().filter(|entry| !entry.withdrawn).min_by_key(|entry| entry.number);
                assert_eq!(choices[0], &first.unwrap().model);
            }
            let charter = jig_domain_core::settings::charters::resolved(
                charter,
                &defaults.models,
                &jig_protocol_config::stock().core,
            )
            .unwrap();
            let offered: Box<[_]> = core::iter::once(&charter.policy.model)
                .chain(charter.policy.alternatives.iter())
                .map(|model| core::str::from_utf8(&model.name).unwrap())
                .collect();
            assert_eq!(offered.as_ref(), names, "charter {}", charter.number);
        }
    }
}

#[test]
fn only_the_goal_charter_has_a_later_order_and_no_stock_charter_names_subagents() {
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models, engine.limits.core.tasks.result_bytes);
    for charter in &defaults.charters {
        assert!(charter.policy.subagents.is_none(), "charter {}", charter.number);
        if charter.number == 5 {
            assert!(charter.rest);
            assert!(!charter.policy.resume);
            let later = charter.policy.later.as_ref().unwrap();
            assert!(later.subagents.is_none());
            assert_eq!(later.model.name.as_ref(), b"claude-opus-5-5");
            assert_eq!(later.model.effort.as_deref(), Some(b"high".as_slice()));
            let [astra] = &*later.alternatives else { panic!("Astra is the only named alternative") };
            assert_eq!(astra.name.as_ref(), b"gpt-6.2-astra");
            assert_eq!(astra.effort.as_deref(), Some(b"high".as_slice()));
            assert_eq!(astra.speed.as_deref(), Some(b"standard".as_slice()));
        } else {
            assert!(charter.policy.later.is_none(), "charter {}", charter.number);
        }
    }
}

#[test]
fn the_goal_charter_later_order_uses_available_choices_and_efforts() {
    let engine = engine(&generated());
    for (withdrawn, expected) in
        [(b"claude-opus-5-5".as_slice(), b"gpt-6.2-astra".as_slice()), (b"gpt-6.2-astra", b"claude-opus-5-5")]
    {
        let mut models = engine.llm.models.clone();
        for row in &mut models {
            if row.model.name.as_ref() == withdrawn {
                row.withdrawn = true;
            } else if row.model.name.as_ref() == expected {
                row.model.efforts = Box::new([b"medium".as_slice().into(), b"xhigh".as_slice().into()]);
                row.model.effort = Some(b"medium".as_slice().into());
            }
        }
        let goal = |models| {
            let defaults = crate::stock::with_models(models, engine.limits.core.tasks.result_bytes);
            defaults.charters.into_iter().find(|row| row.number == 5).unwrap().policy.later
        };
        let later = goal(models.clone()).unwrap();
        assert_eq!(later.model.name.as_ref(), expected);
        assert_eq!(later.model.effort.as_deref(), Some(b"medium".as_slice()));
        assert!(later.alternatives.is_empty());

        models.iter_mut().find(|row| row.model.name.as_ref() == expected).unwrap().withdrawn = true;
        assert!(goal(models).is_none());
    }
}

#[test]
fn the_goal_charter_pins_astras_effort_and_speed_not_its_catalogue_defaults() {
    let engine = engine(&generated());
    let mut defaults = crate::stock::with_models(engine.llm.models, engine.limits.core.tasks.result_bytes);
    // Resolve the stock charters over a deployment's later catalogue edit.
    let astra = defaults.models.iter_mut().find(|row| row.model.name.as_ref() == b"gpt-6.2-astra").unwrap();
    astra.model.effort = Some(b"medium".as_slice().into());
    astra.model.speed = Some(b"fast".as_slice().into());
    astra.model.speeds = Box::new([jig_domain_core::Speed {
        name: b"fast".as_slice().into(),
        also: Box::default(),
        input_price: 16_000,
        cached_price: 800,
        cache_write_price: Some(20_000),
        output_price: 80_000,
    }]);
    for (number, effort, speed) in [(5, b"xhigh".as_slice(), None), (11, b"high".as_slice(), Some(b"fast".as_slice()))]
    {
        let charter = defaults.charters.iter().find(|charter| charter.number == number).unwrap();
        let resolved =
            jig_domain_core::settings::charters::resolved(charter, &defaults.models, &engine.limits.core).unwrap();
        let astra = resolved.policy.alternatives.iter().find(|model| model.name.as_ref() == b"gpt-6.2-astra").unwrap();
        assert_eq!(astra.default_effort(), Some(effort));
        assert_eq!(astra.speed.as_deref(), speed);
        assert_eq!(resolved.policy.model.name.as_ref(), b"claude-opus-5-5");
        assert_eq!(resolved.policy.model.default_effort(), Some(effort), "charter {number}'s Opus 5.5");
    }
}

#[test]
fn the_goal_charter_takes_xhigh_only_where_the_model_offers_it() {
    let engine = engine(&generated());
    let mut models = engine.llm.models.clone();
    for row in &mut models {
        if row.model.name.as_ref() == b"claude-opus-5-5" || row.model.name.as_ref() == b"gpt-6.2-astra" {
            row.model.efforts = Box::new([b"low".as_slice().into(), b"high".as_slice().into()]);
        }
    }
    let defaults = crate::stock::with_models(models, engine.limits.core.tasks.result_bytes);
    let goal = defaults.charters.iter().find(|charter| charter.number == 5).unwrap();
    let astra = goal.policy.alternatives.iter().find(|model| model.name.as_ref() == b"gpt-6.2-astra").unwrap();
    // The stored choice, not its resolution: a charter's effort must be one its model takes.
    assert_eq!(goal.policy.model.effort.as_deref(), Some(b"high".as_slice()), "Opus 5.5 keeps its default");
    assert_eq!(astra.effort.as_deref(), Some(b"high".as_slice()));
}

#[test]
fn stock_charters_put_revised_requests_and_answers_first() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let reviewer = defaults.charters.iter().find(|charter| charter.number == 4).expect("review charter");
    let words = core::str::from_utf8(&reviewer.policy.instructions).expect("review instructions");
    assert!(words.starts_with(concat!(
        "Review the change at the named head: read its pull request, the files it changes and its checks, and judge them against what the change was asked to do. ",
        "What it was asked is its current spec and rulings, which end your brief's task: where its title, its original request, its pull request's body or any remarks say otherwise, they are supporting evidence, and the spec and rulings come first. ",
        "Submit your verdict by calling `finish`"
    )));
    let implementer = crate::stock::charter_set().implementer.expect("implementer text");
    assert!(implementer.lines().any(|line| line == "- **Your change's current spec and rulings end your spec:** its number and spec revision, each amendment's reason and each answer given on it. They outrank its original request, the pull request's title and body, and CI's and reviews' remarks, which are supporting evidence."));
    assert_eq!(
        implementer.lines().find(|line| line.starts_with("- **In repairs and resolutions,**")),
        Some(
            "- **In repairs and resolutions,** keep the requested change and unrelated base content, appended lines and blank lines included, and each side's intended deletions and renames: a file the base deleted stays deleted unless the requested change needs it, and you ask your requester why it went before you restore it. Restore losses a review names; never remove content just to pass a check, and keeping an intended deletion removes none; unless its current spec or a ruling says otherwise: your spec ends with them, and they come before its original request and this rule. Your result says, for each file deleted or renamed on either side, whether you kept the deletion or restored the file, and why."
        )
    );
}

#[test]
fn the_reviewers_words_say_to_fail_when_it_cannot_review() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let reviewer = defaults.charters.iter().find(|charter| charter.number == 4).expect("review charter");
    let words = core::str::from_utf8(&reviewer.policy.instructions).expect("review instructions");
    for phrase in [
        "read its pull request, the files it changes and its checks",
        "with form `verdict` and label `1` to approve or `2` to request changes",
        "You only read: never edit, push or run anything.",
        "If you cannot read the change, or cannot judge it for any other reason",
        "call `finish` with form `failure` and give the reason.",
    ] {
        assert!(words.contains(phrase), "missing review instruction: {phrase}");
    }
}

#[test]
fn init_inbox_holds_three_message_credits_within_the_store_codec() {
    // The stock agent's 106,464-byte payload, less the separator.
    const MESSAGE: u32 = 106_462;
    let engine = engine(&generated());
    let limits = &engine.limits.core;
    assert_eq!(limits.tasks.result_bytes, MESSAGE);
    assert_eq!(limits.tasks.message_bytes, MESSAGE);
    assert_eq!(limits.tasks.inbox_bytes, 82 * limits.tasks.message_bytes);
    // News and answer credits, four live
    // delegates' result reservations, and one unread result coexist.
    let required = 2 * limits.tasks.message_bytes + 5 * limits.tasks.result_bytes;
    assert_eq!(required, 745_234);
    assert!(limits.tasks.inbox_bytes >= required);
    assert!(jig_protocol_store::codec::limits(limits).is_some(), "the three-credit inbox fits the pinned store codec");
}

#[test]
fn stock_budgets_follow_the_costliest_completion_and_run_turn_floor() {
    let engine = engine(&generated());
    let init = engine.llm.models.clone();
    let fable = &init[2].model;
    let c = (u64::from(fable.window) * 12_500 + u64::from(fable.output) * 50_000).div_ceil(1_000_000);
    assert_eq!(c, 19_508, "Fable's window at its cache-write rate plus output, rounded once");
    assert_eq!(jig_domain_core::most_costly(fable), Some(c));
    assert_eq!((4 * c, 24 * 4 * c), (78_032, 1_872_768), "K and a chat's 24K at init's models");
    let astra = init.iter().find(|row| row.model.name.as_ref() == b"gpt-6.2-astra").unwrap().clone();
    let astra_c = jig_domain_core::most_costly(&astra.model).unwrap();
    assert_eq!(astra_c, 15_606, "Astra's window at its cache-write rate plus output, rounded once");
    let mut cheap = init[0].clone();
    cheap.model.window = 1501;
    cheap.model.output = 503;
    cheap.model.input_price = 1;
    cheap.model.cached_price = 2;
    cheap.model.cache_write_price = Some(3);
    cheap.model.output_price = 4;
    cheap.model.price_unit = 1000;
    for (row, models, c, k) in [
        ("init", init.clone(), c, 4 * c),
        ("cheap with costliest prices and rounding", Box::new([cheap.clone()]), 7, 256),
        ("cheap before retired Fable", Box::new([cheap, init[2].clone()]), c, 4 * c),
        ("OpenAI only", Box::new([astra]), astra_c, 4 * astra_c),
    ] {
        let stock = crate::stock::checked_with(models, engine.limits.core.tasks.result_bytes).expect("world stock");
        assert_eq!(stock.rules.minimum_run_spend, 2 * c, "{row}");
        assert_eq!(stock.rules.maximum_run_spend, k, "{row}");
        for (number, turns, seconds) in [(11, 64, 3600), (2, 800, 28_800), (5, 800, 28_800), (9, 4, 300), (17, 0, 0)] {
            let charter = stock.charters.iter().find(|charter| charter.number == number).unwrap();
            assert_eq!(charter.policy.turns, turns, "{row}: charter {}", charter.number);
            assert_eq!(charter.policy.time, skein_lib::Duration::from_secs(seconds), "{row}");
            assert_eq!(charter.policy.reserve_turns, 1, "{row}");
            assert_eq!(
                charter.policy.reserve_time,
                skein_lib::Duration::from_secs(if number == 9 || number == 10 { 60 } else { 300 }),
                "{row}"
            );
        }
        for charter in &stock.charters {
            assert_eq!(charter.spend, k, "{row}");
            assert_eq!(
                charter.policy.reserve_time,
                skein_lib::Duration::from_secs(if charter.number == 9 || charter.number == 10 { 60 } else { 300 }),
                "{row}: charter {}",
                charter.number
            );
        }
        let policy = &stock.policies.get(&1).expect("policy 1").policy;
        assert_eq!(policy.roles[0].authority.budget.spend, 24 * k, "{row}");
        for spend in [
            stock.rules.ceiling.budget.spend,
            policy.ceiling.budget.spend,
            policy.roles[0].period_spend,
            policy.roles[1].period_spend,
        ] {
            assert_eq!(spend, 80 * 24 * k, "{row}");
        }
        assert_eq!(policy.roles[2].period_spend, 24 * k, "{row}");
        for spend in [stock.rules.period_spend, policy.period_spend] {
            assert_eq!(spend, 81 * 24 * k, "{row}");
        }
    }
}

#[test]
fn the_stock_funds_eighty_chats_in_one_period() {
    let engine = engine(&generated());
    let init = engine.llm.models.clone();
    let mut cheap = init[0].clone();
    cheap.model.window = 1501;
    cheap.model.output = 503;
    cheap.model.input_price = 1;
    cheap.model.cached_price = 2;
    cheap.model.cache_write_price = Some(3);
    cheap.model.output_price = 4;
    cheap.model.price_unit = 1000;
    for (row, models) in [("init", init), ("cheap with costliest prices and rounding", Box::new([cheap]))] {
        let stock = crate::stock::checked_with(models, engine.limits.core.tasks.result_bytes).expect("world stock");
        let policy = &stock.policies.get(&1).expect("policy 1").policy;
        let chat = policy.roles[0].authority.budget.spend;
        let pool = policy.roles[0].period_spend;
        assert!(80 * chat <= pool, "{row}: eighty open chats fit the pool");
        assert!(81 * chat > pool, "{row}: an eighty-first open chat exceeds the pool");
    }
}

#[test]
fn startup_refuses_stock_budget_overflow_before_constructing_defaults() {
    let mut models = engine(&generated()).llm.models;
    models[0].model.input_price = u64::MAX;
    models[0].model.price_unit = 1;
    assert!(crate::stock::checked_with(models, 10_660).is_none());
    assert!(crate::stock::checked_with(Box::default(), 10_660).is_none());
}

#[test]
fn the_reviewer_keeps_the_coding_run_with_read_only_workspace_families() {
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let mut expected = defaults.charters.iter().find(|charter| charter.number == 2).unwrap().clone();
    expected.number = 4;
    expected.name = Some(b"reviewer".as_slice().into());
    expected.policy.instructions = crate::stock::REVIEW_INSTRUCTIONS.as_bytes().into();
    expected.policy.modify = false;
    expected.policy.shell = false;
    expected.policy.agents = false;
    expected.policy.tools = jig_domain_tasks::Tools(512);
    assert_eq!(*defaults.charters.iter().find(|charter| charter.number == 4).unwrap(), expected);
    for authority in [
        &defaults.rules.ceiling,
        &defaults.policies.get(&1).expect("policy 1").policy.ceiling,
        &defaults.policies.get(&1).expect("policy 1").policy.roles[0].authority,
    ] {
        assert!(authority.delegation.kinds.contains(&jig_domain_authority::Executor::Charter(4)));
    }
}

#[test]
fn stock_and_init_admit_the_landing_procedure_and_its_effects() {
    let document = generated();
    let engine = engine(&document);
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for ceiling in [&defaults.rules.ceiling, &defaults.policies.get(&1).unwrap().policy.ceiling] {
        use jig_domain_authority::Executor;
        for executor in [Executor::Procedure(6), Executor::Job(4)] {
            assert!(ceiling.delegation.kinds.contains(&executor));
        }
        for kind in [16, 17] {
            assert!(ceiling.grants.iter().any(|grant| grant.kind == kind));
        }
    }
    let policy = &defaults.policies.get(&1).expect("stock policy").policy;
    for (authority, expected) in [
        (&policy.roles[0].authority, &[0][..]),
        (&policy.roles[1].authority, &[1][..]),
        (&policy.roles[2].authority, &[2][..]),
        (&policy.roles[3].authority, &[][..]),
    ] {
        let roles: Box<[_]> = authority
            .delegation
            .kinds
            .iter()
            .filter_map(|kind| match kind {
                jig_domain_authority::Executor::Role(role) => Some(*role),
                jig_domain_authority::Executor::Job(_)
                | jig_domain_authority::Executor::Charter(_)
                | jig_domain_authority::Executor::Procedure(_) => None,
            })
            .collect();
        assert_eq!(roles.as_ref(), expected);
        if expected.is_empty() {
            assert!(authority.delegation.kinds.is_empty());
        } else {
            let executors: Box<[_]> = policy
                .ceiling
                .delegation
                .kinds
                .iter()
                .copied()
                .filter(|kind| match kind {
                    jig_domain_authority::Executor::Role(_) => false,
                    jig_domain_authority::Executor::Job(_)
                    | jig_domain_authority::Executor::Charter(_)
                    | jig_domain_authority::Executor::Procedure(_) => true,
                })
                .chain(expected.iter().map(|role| jig_domain_authority::Executor::Role(*role)))
                .collect();
            assert_eq!(authority.delegation.kinds.as_ref(), executors.as_ref());
        }
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "stock startup precedes the zero-budget landing's prepare step")]
fn a_stock_landing_can_start_its_prepare_job() {
    use jig_domain_contract::{Connector, resources};
    use jig_domain_core::{
        Delegate, ProcedureStep, StepEnd,
        engine::{Engine, step},
    };
    use jig_domain_tasks as tasks;
    use skein_lib::{Duration, Env, Queue, Time, Wall};

    const LANDING_CONNECTOR: Connector = Connector(1);
    const TEST_RESOURCE: u16 = 1;
    let mut engine = fixtures::engine().jig;
    let prepare = crate::limits::prepare_bound();
    engine.limits.core.tasks.spec_bytes = prepare.spec;
    engine.limits.core.tasks.result_bytes = prepare.result;
    engine.limits.core.tasks.message_bytes = prepare.result;
    engine.limits.core.tasks.authority_bytes = 512;
    engine.limits.core.tasks.authority_grants = 16;
    let mut config = config::core(&engine, [1; 16], 7);
    config.jobs = Box::new([prepare]);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: engine.limits.core };
    let mut declarations =
        skein_lib::List::with_capacity(u32::try_from(config.connectors.len()).expect("connector count"));
    for &connector in &config.connectors {
        let mut declaration = jig_domain_contract::Declaration::empty(Connector(connector));
        if declaration.connector == LANDING_CONNECTOR {
            declaration.resources =
                Box::new([resources::ResourceKind { kind: TEST_RESOURCE, hold: resources::Rule::Shared }]);
        }
        declarations.push(declaration).expect("connector declaration");
    }
    let mut jig = Engine::new(config, declarations.as_slice(), &env.limits).expect("stock core");
    temper_engine_step_kit::start::start_engine(&mut jig, &env, [], false);
    let mut out = Queue::uncapped();
    step(
        &mut jig,
        &env,
        jig_domain_core::Event::Application(jig_domain_core::engine::application::In::Period {
            project: 1,
            period: 1,
            budget: 1000,
            next: None,
        }),
        &mut out,
    );
    drop(out);
    let seed = {
        use jig_domain_contract::{Ask, Up, procedures};
        let mut reply = Queue::uncapped();
        let request = skein_lib::Token::new(1);
        let ask = procedures::SeedAsk::Procedure { project: 1 };
        let input =
            jig_domain_core::Event::Connector(LANDING_CONNECTOR, Up::Procedures(procedures::Up::Seed { request, ask }));
        step(&mut jig, &env, input, &mut reply);
        let Some(jig_domain_core::Request::Ask(
            LANDING_CONNECTOR,
            Ask::Procedures(procedures::Ask::Seeded { request: answered, seed: Some(seed), .. }),
        )) = reply.pop()
        else {
            panic!("landing seed")
        };
        assert_eq!(answered, request);
        assert!(reply.is_empty());
        *seed
    };
    let task = seed.number();
    let mut out = Queue::uncapped();
    let repair = jig_domain_contract::procedures::Repair {
        seed,
        executor: tasks::Executor::Procedure { connector: LANDING_CONNECTOR.0, code: 3 },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"Land Update README".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: prepare.result },
        holdings: Box::new([]),
    };
    let input = jig_domain_core::Event::Connector(
        LANDING_CONNECTOR,
        jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Repair(Box::new(repair))),
    );
    step(&mut jig, &env, input, &mut out);
    drop(out);
    // The landing has reached prepare with no task budget and no delegate.
    let mut authority = test_access::core(&jig).tasks.delegation(task).expect("landing authority").authority;
    assert_eq!(authority.budget.spend, 0);
    authority.tools.0 = 0;
    authority.delegation.kinds = Box::new([]);
    authority.delegation.tasks = 0;
    authority.delegation.depth = 0;
    let delegate = Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind: prepare.kind.0 },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec {
                bytes: Box::new([]),
                deadline: Duration::from_secs(3_600),
                worker: None,
            })),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: prepare.result },
        authority,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_people::Budget::Named,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm: None,
    };
    let (_, _, number) = test_access::core(&jig).tasks.procedure_due(task).expect("prepare step due");
    let mut out = Queue::uncapped();
    step(
        &mut jig,
        &env,
        jig_domain_core::Event::Connector(
            LANDING_CONNECTOR,
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Step {
                task,
                step: number,
                code: 3,
                decision: ProcedureStep {
                    card: None,
                    ops: Box::new([jig_domain_contract::ops::Op::Create {
                        batch: jig_domain_contract::ops::Batch::Tasks(Box::new([delegate])),
                    }]),
                    ..ProcedureStep::new(StepEnd::Wait)
                },
            }),
        ),
        &mut out,
    );
    let mut request = None;
    while let Some(output) = out.pop() {
        if let jig_domain_core::Request::Ask(LANDING_CONNECTOR, ask) = output {
            if let jig_domain_contract::Ask::Procedures(jig_domain_contract::procedures::Ask::StepRefused {
                why, ..
            }) = ask
            {
                panic!("prepare delegation refused: {why:?}");
            } else if let jig_domain_contract::Ask::Resources(resources::Ask::ProcedureHoldings {
                request: token,
                ..
            }) = ask
            {
                request = Some(token);
            }
        }
    }
    let request = request.expect("prepare batch asks for holdings");
    let mut out = Queue::uncapped();
    step(
        &mut jig,
        &env,
        jig_domain_core::Event::Connector(
            LANDING_CONNECTOR,
            jig_domain_contract::Up::Resources(resources::Up::ProcedureHoldings {
                request,
                holdings: Some(Box::new([Box::new([])])),
                refused: None,
            }),
        ),
        &mut out,
    );
    drop(out);
    let core = test_access::core(&jig);
    let child = *core.tasks.task(task).expect("landing").delegates.first().expect("prepare delegate");
    assert_eq!(core.tasks.task(child).expect("prepare task").executor(), tasks::Executor::Job { kind: prepare.kind.0 });
}

#[test]
fn the_coders_words_name_which_task_is_its_change() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains("then call `message` to your requester"));
    assert!(words.contains("`[Requested by task N]` line names and never `[This task: N]`"));
    assert!(words.contains("in the question form"));
}

#[test]
fn the_coders_words_put_its_report_in_finish() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains("Written whole in one `finish`"));
    assert!(words.contains("The body holds what your spec's `## Report` asks, whole"));
    assert!(words.contains("list what you cut under `## Left`, and finish."));
}

#[test]
fn the_coders_words_finish_with_a_checked_change() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(!words.contains("then `deliver`"), "done work must not call `deliver` before `finish`");
    assert!(!words.contains("the branch and commit `deliver` named"));
    assert!(words.contains("**When the changes are done,** run the project's formatters, then `finish`."));
    assert!(words.contains("A `finish` with a change runs the delivery checks and pushes if they pass."));
    assert!(words.contains("A `finish` its checks refuse says what failed: fix it and `finish` again."));
    assert!(words.contains("**Done** is your acceptance, its tests passing, finished with a checked change."));
    assert!(words.contains(
        "`save` the work you have (it pushes to your branch unchecked: only a checked tree can be finished and merged), then call `message` to your requester"
    ));
    assert!(words.contains("`deliver` is a checked push while the run goes on, rarely needed"));
}

#[test]
fn the_coders_words_explain_what_a_delivery_keeps() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains(
        "**Your checkout is detached:** the host commits your files on its own head and names what `finish`, `deliver` and `save` push."
    ));
    assert!(words.contains("name no commit from an earlier run: it may not be on the branch."));
}

#[test]
fn the_coders_words_say_what_a_resume_holds() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains("temper merged your branch's tip into your work before this run"));
    assert!(words.contains("Settle a merge's conflicts before you ask"));
    assert!(words.contains("keeps none of its edits."));
}

#[test]
fn the_coders_words_wait_after_asking() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains("Then call `wait`, not `finish`: the answer reaches this run."));
}

#[test]
fn the_coders_words_build_additions_in_the_code_there_is() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(words.contains("Where the spec's words differ from the code, build what it asks with the code's names."));
}

#[test]
fn the_coders_words_preserve_both_sides_in_repairs_and_resolutions() {
    let words = crate::stock::charter_set().implementer.unwrap();
    assert!(
        words.contains("keep the requested change and unrelated base content, appended lines and blank lines included")
    );
    assert!(words.contains("each side's intended deletions and renames"));
    assert!(words.contains("a file the base deleted stays deleted unless the requested change needs it"));
    assert!(words.contains("ask your requester why it went before you restore it"));
    assert!(words.contains("Restore losses a review names; never remove content just to pass a check"));
    assert!(words.contains("keeping an intended deletion removes none"));
    assert!(words.contains(
        "for each file deleted or renamed on either side, whether you kept the deletion or restored the file, and why"
    ));
    assert!(words.contains("Until then it has no pull request:"));
}

#[test]
#[expect(clippy::too_many_lines, reason = "each setting kind is checked against its admission bounds")]
fn kinds_are_declared_with_their_bounds() {
    const CONNECTOR: u16 = 5;
    // Two list lengths, one 129-byte findings item with Repair, nineteen
    // 132-byte set items (128 plus the empty ReachSet name's length),
    // and six 553-byte path sets.
    const CLASSES_BYTES: u32 = 8 + 129 + 19 * 132 + 6 * 553;
    use jig_domain_core::settings::{Kind, KindScope};
    use temper_engine_domain_forge::{self as forge, settings};
    let engine = fixtures::engine();
    let mut limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    // Distinct counts exercise every bound, including the smaller name bound.
    limits.authority.segments = 3;
    limits.authority.segment_bytes = 13;
    limits.forge.name_bytes = 9;
    limits.forge.change_policy.gates = 2;
    limits.forge.roles = 3;
    limits.forge.landing_rules = 7;
    limits.templates = 9;
    let rule = settings::Value::Rule(settings::LandingRule {
        sets: Box::new([1, 2, 3, 4, 5, 6]),
        pattern: forge::GatePattern {
            segments: Box::new([
                b"forge".as_slice().into(),
                b"123456789".as_slice().into(),
                b"abcdefghi".as_slice().into(),
            ]),
            last: forge::GateLast::Open(b"123456789".as_slice().into()),
        },
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([
            settings::RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Exact },
            settings::RuleGate { number: 2, blocking: false, freshness: forge::JudgeFreshness::Clean },
        ]),
        approvals: Box::new([
            settings::RuleApproval { role: 0, people: 1, freshness: forge::JudgeFreshness::Exact },
            settings::RuleApproval { role: 1, people: 2, freshness: forge::JudgeFreshness::Clean },
            settings::RuleApproval { role: 2, people: 3, freshness: forge::JudgeFreshness::Exact },
        ]),
    });
    let rule_bytes = temper_engine_smith::kinds::size(&rule);
    assert_eq!(
        crate::stock::kinds(&limits, CONNECTOR).as_ref(),
        &[
            Kind {
                number: 1,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: rule_bytes,
                per_scope: 7,
                charters: 0
            },
            Kind {
                number: 2,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: rule_bytes,
                per_scope: 7,
                charters: 0
            },
            Kind {
                number: 3,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: temper_engine_smith::kinds::size(&settings::Value::Charter(2)),
                per_scope: 2,
                charters: 1
            },
            Kind {
                number: 4,
                scope: KindScope::Project,
                connector: CONNECTOR,
                // Fixed members, optional repairs (two u8s and a u64), and optional flake reruns.
                value_bytes: 36 + (1 + 1 + 1 + 8) + (1 + 1 + 4),
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 5,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 1_114_240,
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 6,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 1,
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 7,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 7,
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 8,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: CLASSES_BYTES,
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 9,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: 124,
                per_scope: limits.tasks.charters,
                charters: 0
            },
            Kind {
                number: 10,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 608,
                per_scope: 1,
                charters: 0,
            },
            Kind {
                number: 11,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: 2,
                per_scope: 9,
                charters: 0
            },
            Kind {
                number: 12,
                scope: KindScope::Project,
                connector: CONNECTOR,
                // Repositories, branch lengths and paths, owner, start, optional way and check.
                value_bytes: 6
                    + 4
                    + 9
                    + 4
                    + limits.forge.follow_paths * (4 + 256)
                    + 6
                    + 4
                    + 9
                    + 9
                    + 1
                    + 1
                    + 4
                    + 32
                    + 4
                    + 256
                    + 4
                    + 256
                    + 1,
                per_scope: limits.forge.follows,
                charters: 1
            },
            Kind {
                number: 13,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 4,
                per_scope: limits.forge.dependencies,
                charters: 0
            },
            Kind {
                number: 14,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 4 + 16 * (4 + 32 + 4 + 480 + 1 + 4 + 32),
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 15,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 1 + 4 + 32,
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 20,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: temper_engine_smith::kinds::size(&settings::Value::Welcome(settings::Welcome {
                    shown: true
                })),
                per_scope: 1,
                charters: 0,
            },
            Kind {
                number: 21,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: 8 + 128 * (4 + 64 + 8) + 64 * (4 + 64 + 29) + 29,
                per_scope: 1,
                charters: 0,
            },
            Kind {
                number: 22,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: 51_204,
                per_scope: 1,
                charters: 0,
            },
            Kind {
                number: 23,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: 1, // The encoded boolean.
                per_scope: 1,
                charters: 0,
            },
            Kind {
                number: 24,
                scope: KindScope::Deployment,
                connector: CONNECTOR,
                value_bytes: 4 + 256 * 4,
                per_scope: 1,
                charters: 0,
            },
        ]
    );
    limits.authority.segment_bytes = 6;
    assert_eq!(crate::stock::kinds(&limits, CONNECTOR)[0].value_bytes, rule_bytes - 3 * (9 - 6));
}

#[test]
fn the_binary_gives_the_forges_stock_at_every_start() {
    // The project rules are not settings.
    const ITEMS: usize = 16;
    use temper_engine_domain_forge::{self as forge, settings};
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let stock = crate::stock::forge(&limits);
    assert_eq!(stock.len(), ITEMS);
    assert!(stock.iter().all(|row| row.kind != 23));
    assert_eq!(stock.iter().find(|row| row.kind == 22).unwrap().value.value, settings::Value::Limits(Box::new([])));
    assert_eq!(
        stock.iter().find(|row| row.kind == 24).unwrap().value,
        settings::SizedValue { value: settings::Value::RunConfinement([].into()), size: 4 }
    );
    assert!(stock.iter().all(|item| settings::retired_refusal(item.kind).is_none()));
    assert_eq!(
        settings::Held::stock_project(7),
        [
            settings::Held {
                scope: 7,
                number: 1,
                rule: settings::LandingRule {
                    sets: Box::new([]),
                    pattern: forge::GatePattern {
                        segments: Box::new([b"branch".as_slice().into()]),
                        last: forge::GateLast::Exact(b"main".as_slice().into()),
                    },
                    enforce: true,
                    ci: true,
                    up_to_date: true,
                    pull_request: true,
                    gates: Box::default(),
                    approvals: Box::default(),
                },
            },
            settings::Held {
                scope: 7,
                number: 2,
                rule: settings::LandingRule {
                    sets: Box::new([]),
                    pattern: forge::GatePattern {
                        segments: Box::new([b"branch".as_slice().into()]),
                        last: forge::GateLast::Open(b"temper".as_slice().into()),
                    },
                    enforce: true,
                    ci: false,
                    up_to_date: false,
                    pull_request: false,
                    gates: Box::default(),
                    approvals: Box::default(),
                },
            },
        ]
    );
    for (item, kind, number, value) in
        [(&stock[0], 3, 1, settings::Value::Charter(2)), (&stock[1], 3, 2, settings::Value::Charter(4))]
    {
        assert_eq!((item.kind, item.scope, item.number), (kind, 0, number));
        assert_eq!(item.value.value, value);
    }
    for (item, (number, line)) in stock[2..].iter().zip([
        (2, b"makes each change, repairs it and resolves its conflicts".as_slice()),
        (4, b"reviews each change at its head, and holds it until it approves".as_slice()),
        (5, b"designs a goal's draft, cuts it into changes, and answers what they ask".as_slice()),
        (9, b"writes the few lines at the top of Home, from what landed and what waits".as_slice()),
        (10, b"answers one word, so that a new model is known to run".as_slice()),
        (11, b"explains how work runs here, and proposes changes to it".as_slice()),
    ]) {
        assert_eq!((item.kind, item.scope, item.number), (9, 0, number));
        assert_eq!(item.value.value, settings::Value::CharterWords(line.into()), "charter {number}");
    }
    assert!(!stock.iter().any(|item| item.kind == 9 && [1, 12].contains(&item.number)));
    assert!(!stock.iter().any(|item| item.kind == 11));
    for item in &stock {
        assert_eq!(item.value.size, temper_engine_smith::kinds::size(&item.value.value));
        assert_eq!(
            usize::try_from(item.value.size).unwrap(),
            temper_engine_smith::kinds::encode(&item.value.value).len()
        );
    }
}

#[test]
fn every_stock_charter_has_exactly_one_fitting_line() {
    use temper_engine_domain_forge::settings::{LINE_BYTES, Value, words_fit};
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let defaults = crate::stock::defaults(&engine.jig.llm, engine.jig.limits.core.tasks.result_bytes);
    let stock = crate::stock::forge(&limits);
    for charter in &defaults.charters {
        let lines: Box<[_]> = stock.iter().filter(|item| item.kind == 9 && item.number == charter.number).collect();
        assert_eq!(lines.len(), 1, "charter {} has exactly one stock line", charter.number);
        assert_eq!(lines[0].scope, 0, "charter {} has deployment words", charter.number);
        let Value::CharterWords(line) = &lines[0].value.value else { panic!("charter {} has words", charter.number) };
        if charter.number == 17 {
            assert_eq!(
                line.as_ref(),
                b"works with you on the code in a copy of its own, and offers what you make through the project's exits"
            );
        }
        assert!(words_fit(line, LINE_BYTES), "charter {} has a fitting line", charter.number);
    }
}

#[test]
fn every_stock_role_keeps_its_whole_line_in_who() {
    use temper_engine_domain_forge::settings::Value;
    use temper_engine_domain_ways::{WHO, role_who};
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let stock = crate::stock::forge(&limits);
    for (number, when) in [
        (17, b"For each chat".as_slice()),
        (11, b"When you ask"),
        (5, b"For each goal"),
        (2, b"For each change"),
        (4, b"For each change"),
        (9, b"When you look at Home after landings or findings"),
    ] {
        let item = stock.iter().find(|item| item.kind == 9 && item.number == number).expect("role's stock words");
        let Value::CharterWords(line) = &item.value.value else { panic!("role's words") };
        let who = role_who(when, line);
        assert_eq!(who.as_ref(), [when, b": ", line].concat(), "charter {number}");
        assert!(who.len() <= WHO, "charter {number}");
    }
}

#[test]
fn the_stock_pool_funds_eighty_chats_at_once() {
    let engine = engine(&generated());
    let stock = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let c = jig_domain_core::most_costly(&engine.llm.models[2].model).unwrap();
    let k = 4 * c;
    assert_eq!(stock.rules.minimum_run_spend, 2 * c);
    assert_eq!(stock.rules.maximum_run_spend, k);
    let policy = &stock.policies.get(&1).expect("policy 1").policy;
    assert_eq!(stock.templates[0].budget, jig_domain_people::TemplateBudget::AsAllowed { cap: None });
    let chat_spend = policy.roles[0].authority.budget.spend;
    assert_eq!(chat_spend, 24 * k);
    let pool = policy.roles[0].period_spend;
    assert!(pool >= 80 * chat_spend);
    assert!(pool < 81 * chat_spend);
}

#[test]
fn the_stock_reports_follow_the_deployment_result_bound_and_keep_its_floor() {
    let mut engine = engine(&generated());
    let stock = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let coordinator = stock.charters.iter().find(|charter| charter.number == 5).unwrap();
    let mut expected = stock.charters.iter().find(|charter| charter.number == 2).unwrap().clone();
    expected.number = 5;
    expected.name = Some(b"goal".as_slice().into());
    expected.policy.instructions = coordinator.policy.instructions.clone();
    // The charter's distinct model order and efforts are checked by the model-order and effort tests.
    expected.policy.model = coordinator.policy.model.clone();
    expected.policy.alternatives = coordinator.policy.alternatives.clone();
    expected.policy.later = coordinator.policy.later.clone();
    expected.parts = coordinator.parts.clone();
    expected.policy.shell = false;
    expected.policy.resume = false;
    expected.policy.waiting = skein_lib::Duration::ZERO;
    expected.policy.tools = jig_domain_tasks::Tools(991);
    expected.wake = jig_domain_tasks::WakePolicy {
        words: jig_domain_tasks::WakeRule::Immediate,
        notices: jig_domain_tasks::WakeRule::Immediate,
        news: jig_domain_tasks::WakeRule::Paced { span: skein_lib::Duration::from_secs(1800) },
        results: jig_domain_tasks::ResultsWake::LastOrFailure,
        questions: true,
        answers: true,
        timers: true,
    };
    assert_eq!(coordinator, &expected);
    for result_bytes in [32, 10_660, 262_144] {
        engine.limits.core.tasks.result_bytes = result_bytes;
        let stock = crate::stock::with_models(engine.llm.models.clone(), result_bytes);
        for template in &stock.templates {
            assert_eq!(template.contract, jig_domain_tasks::Contract::Report { words: result_bytes });
        }
        assert_eq!(crate::stock::floors(&stock, &engine.limits), Ok(()));
        engine.limits.core.tasks.result_bytes -= 1;
        assert_eq!(
            crate::stock::floors(&stock, &engine.limits),
            Err(crate::stock::Floor {
                limit: b"tasks.result_bytes",
                configured: u64::from(result_bytes - 1),
                needed: u64::from(result_bytes),
                setting: jig_domain_core::settings::Setting::Template(1),
            })
        );
    }
}

#[test]
fn stock_words_hold_no_placeholder_a_run_cannot_fill() {
    for words in [
        ASK_INSTRUCTIONS,
        include_str!("../../charters/chat.md"),
        include_str!("../../charters/common.md"),
        include_str!("../../charters/goal.md"),
        include_str!("../../charters/design.md"),
        include_str!("../../charters/designer.md"),
        include_str!("../../charters/coordinator.md"),
        include_str!("../../charters/implementer.md"),
        crate::stock::REVIEW_INSTRUCTIONS,
        include_str!("../stock/status.txt"),
        include_str!("../stock/trial.txt"),
    ] {
        assert!(!words.contains("PROJECT"));
        assert!(!words.contains("DATE"));
    }
}

#[test]
fn the_status_charters_words_are_the_requests() {
    let words = include_str!("../stock/status.txt");
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let status = defaults.charters.iter().find(|charter| charter.number == 9).expect("status charter");
    assert_eq!(status.policy.instructions.as_ref(), words.as_bytes());
}

#[test]
fn the_rules_delegate_to_the_status_charter() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let policy = &defaults.policies.get(&1).expect("policy 1").policy;
    for authority in [&defaults.rules.ceiling, &policy.ceiling]
        .into_iter()
        .chain(policy.roles.iter().filter(|role| role.authority.budget.spend != 0).map(|role| &role.authority))
    {
        assert!(authority.delegation.kinds.contains(&jig_domain_authority::Executor::Charter(9)));
    }
}

#[test]
fn the_trial_charters_words_ask_for_one_word() {
    let words = include_str!("../stock/trial.txt");
    assert_eq!(words, "Say one word and nothing else. Use no tools.");
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let trial = defaults.charters.iter().find(|charter| charter.number == 10).expect("trial charter");
    assert_eq!(trial.policy.instructions.as_ref(), words.as_bytes());
}

#[test]
fn no_policy_delegates_to_the_trial_charter() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let authorities =
        core::iter::once(&defaults.rules.ceiling).chain(defaults.policies.iter().flat_map(|(_, value)| {
            core::iter::once(&value.policy.ceiling).chain(value.policy.roles.iter().map(|role| &role.authority))
        }));
    for authority in authorities {
        assert!(!authority.delegation.kinds.contains(&jig_domain_authority::Executor::Charter(10)));
    }
}

#[test]
fn stock_numbers_each_model_for_good_and_withdraws_retired_models() {
    let mut llm = with_scripted(engine(&generated()).llm);
    // A typed caller's leftover table cannot replace the binary's catalogue.
    llm.models = Box::new([fixtures::small_model()]);
    let models = crate::stock::models(&llm);
    assert_eq!(models.len(), 13);
    for (entry, (number, provider, name, cached, cache_write)) in models.iter().zip([
        (1, 2, "claude-opus-5-5", 200, Some(5_000)),
        (2, 2, "claude-sonnet-5-5", 200, Some(2_500)),
        (3, 2, "claude-fable-5-1", 250, Some(12_500)),
        (4, 1, "gpt-6.1-sol", 2_000, None),
        (5, 1, "gpt-6-astra", 10_000, None),
        (6, 1, "gpt-6.1-terra", 1_000, None),
        (7, 1, "gpt-6-luna", 100, None),
        (8, 3, "demo", 1, None),
        (9, 1, "gpt-6.2-sol", 100, Some(2_500)),
        (10, 2, "claude-fable-5-2", 200, Some(10_000)),
        (11, 1, "gpt-6.2-astra", 400, Some(10_000)),
        (12, 1, "gpt-6.3-astra", 400, Some(10_000)),
        (13, 2, "claude-opus-5-6", 200, Some(5_000)),
    ]) {
        assert_eq!(
            (entry.number, entry.model.provider, entry.model.name.as_ref()),
            (number, provider, name.as_bytes())
        );
        assert_eq!(entry.source, jig_domain_core::settings::ModelSource::Stock);
        let retired = [3, 4, 5, 7].contains(&number);
        assert_eq!(entry.picker, !retired, "{name}");
        assert_eq!(entry.withdrawn, retired, "{name}");
        assert!(!entry.estimated);
        assert_eq!(entry.model.window, 1_048_576);
        assert_eq!(entry.model.output, if number == 8 { 8192 } else { 128_000 }, "{name}");
        assert_eq!(entry.model.cached_price, cached, "{name}");
        assert_eq!(entry.model.cache_write_price, cache_write, "{name}");
        assert!(entry.description.is_none());
    }
    assert_eq!(models[7].model.name.as_ref(), b"demo");
    for row in &models[9..] {
        let model = &row.model;
        let (input, output) = if row.number == 13 { (4_000, 20_000) } else { (8_000, 40_000) };
        assert_eq!((model.price_unit, model.input_price, model.output_price), (1_000_000, input, output));
        assert_eq!(model.default_effort(), Some(b"high".as_slice()));
        assert!(model.speed.is_none());
    }
}

#[test]
fn the_stock_declares_faster_speeds_without_choosing_them() {
    use jig_domain_core::settings::{catalogue, charters};
    type SpeedRow<'a> = (&'a [u8], &'a [&'a [u8]], u64, u64, u64, u64);

    let engine = engine(&generated());
    let llm = with_scripted(engine.llm);
    let defaults = crate::stock::checked(&llm, engine.limits.core.tasks.result_bytes).unwrap();
    let sol = defaults.models.iter().find(|entry| entry.number == 9).expect("GPT-6.2 Sol at stock number 9");
    assert_eq!(sol.shown.as_deref(), Some(b"GPT-6.2 Sol".as_slice()));
    assert_eq!(sol.model.effort.as_deref(), Some(b"high".as_slice()));
    assert!(sol.model.efforts.iter().map(Box::as_ref).eq([b"low".as_slice(), b"medium", b"high", b"xhigh", b"max"]));
    assert_eq!((sol.model.price_unit, sol.model.input_price, sol.model.output_price), (1_000_000, 2_000, 10_000));

    for entry in &defaults.models {
        let model = &entry.model;
        assert!(catalogue::speeds_fit(model));
        assert!(catalogue::fits(entry, entry.number));
        assert_eq!(model.speed, None);
        let speeds: &[SpeedRow<'_>] = match model.name.as_ref() {
            b"claude-opus-5-5" | b"claude-opus-5-6" => &[(b"fast", &[], 8_000, 400, 10_000, 40_000)],
            b"gpt-6.2-sol" => &[
                (b"fast", &[b"priority"], 4_000, 200, 5_000, 20_000),
                (b"ultrafast", &[], 12_000, 600, 15_000, 60_000),
            ],
            _ => &[],
        };
        assert_eq!(model.speeds.len(), speeds.len(), "model {}", entry.number);
        for (speed, &(name, aliases, input, cached, cache_write, output)) in model.speeds.iter().zip(speeds) {
            assert_eq!(speed.name.as_ref(), name);
            assert!(speed.also.iter().map(Box::as_ref).eq(aliases.iter().copied()));
            assert_eq!(
                (speed.input_price, speed.cached_price, speed.cache_write_price, speed.output_price),
                (input, cached, Some(cache_write), output)
            );
        }
    }
    for charter in &defaults.charters {
        let resolved = charters::resolved(charter, &defaults.models, &engine.limits.core).unwrap();
        assert!(
            core::iter::once(&resolved.policy.model)
                .chain(&resolved.policy.alternatives)
                .all(|model| model.speed.is_none())
        );
    }
    assert!(defaults.templates.iter().all(|template| template.llm.is_none()));
}

#[test]
fn all_deployments_have_eight_active_models_and_the_playground_default_is_scripted() {
    let bare = engine(&temper_config_shell::init_document(false));
    let models = crate::stock::models(&bare.llm);
    let active: Box<[_]> = models.iter().filter(|entry| !entry.withdrawn).map(|entry| entry.number).collect();
    assert_eq!(active.as_ref(), [1, 2, 6, 9, 10, 11, 12, 13]);
    let mut llm = with_scripted(engine(&generated()).llm);
    llm.providers = llm.providers.into_vec().into_iter().filter(|provider| provider.number == 3).collect();
    let models = crate::stock::models(&llm);
    assert_eq!(models.len(), 13);
    assert_eq!((models[7].number, models[7].model.provider, models[7].model.name.as_ref()), (8, 3, b"demo".as_slice()));
    let defaults = crate::stock::checked(&llm, 10_660).unwrap();
    for charter in &defaults.charters {
        assert_eq!(charter.policy.model.name.as_ref(), b"demo");
        assert!(charter.rest);
        if charter.number == 5 {
            let later = charter.policy.later.as_ref().unwrap();
            assert_eq!(later.model.name.as_ref(), b"demo");
            let [opus, astra] = &*later.alternatives else { panic!("demo precedes both later choices") };
            assert_eq!(opus.name.as_ref(), b"claude-opus-5-5");
            assert_eq!(astra.name.as_ref(), b"gpt-6.2-astra");
        }
    }
}

#[test]
fn the_stock_has_no_foreman() {
    use temper_engine_domain_forge::settings::Value;
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let defaults = crate::stock::defaults(&engine.jig.llm, engine.jig.limits.core.tasks.result_bytes);
    assert!(!defaults.charters.iter().any(|charter| charter.number == 6));
    assert!(!defaults.rules.ceiling.delegation.kinds.contains(&jig_domain_authority::Executor::Charter(6)));
    let stock = crate::stock::forge(&limits);
    assert_eq!(
        stock.iter().filter(|item| item.kind == 3).map(|item| item.number).collect::<Box<[_]>>().as_ref(),
        [1, 2]
    );
    assert!(!stock.iter().any(|item| item.kind == 9 && item.number == 6));
    let goal = stock.iter().find(|item| item.kind == 9 && item.number == 5).expect("goal's words");
    assert_eq!(
        goal.value.value,
        Value::CharterWords(
            b"designs a goal's draft, cuts it into changes, and answers what they ask".as_slice().into()
        )
    );
    assert!(!ASK_INSTRUCTIONS.contains("answer change questions"));
}

#[test]
fn the_small_engine_figures_hold_the_stock_delegation_ceiling() {
    let small = temper_limits_fixtures::engine_figures::over(&jig_protocol_config_fixtures::small());
    let (_, executors) = crate::stock::counts();
    assert!(u64::from(small.core.authority.executors) >= executors, "authority must hold {executors} executors");
    assert!(u64::from(small.core.tasks.executor_kinds) >= executors, "tasks must hold {executors} executors");
}

#[test]
fn the_shipped_client_and_settings_forms_hold_stock_plus_one_charter() {
    let (_, executors) = crate::stock::counts();
    let needed = executors + 1;
    let client = temper_client_tools::limits::client().client.domain;
    let ctl = temper_client_tools::limits::form();
    let neutral = settings_form::Limits::standard();
    for (name, bound) in [
        ("client authority", client.authority),
        ("ctl settings delegation", ctl.settings.delegation_kinds),
        ("ctl settings authority", ctl.authority),
        ("neutral settings delegation", neutral.settings.delegation_kinds),
        ("neutral settings authority", neutral.authority),
    ] {
        assert!(u64::from(bound) >= needed, "{name} holds {bound}, needs {needed}");
    }
}

#[test]
fn the_stock_ceiling_needs_both_executor_limits() {
    use jig_domain_core::settings::Setting;
    // Ten charters, six procedures, eight jobs and three roles.
    let (_, stock_executors) = crate::stock::counts();
    let too_few_executors = stock_executors - 1;
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for name in [b"authority.executors".as_slice(), b"tasks.executor_kinds".as_slice()] {
        let mut limits = engine.limits;
        config::overrides::apply(&mut limits, name, stock_executors).unwrap();
        assert_eq!(crate::stock::floors(&defaults, &limits), Ok(()));
        config::overrides::apply(&mut limits, name, too_few_executors).unwrap();
        assert_eq!(
            crate::stock::floors(&defaults, &limits),
            Err(crate::stock::Floor {
                limit: name,
                configured: too_few_executors,
                needed: stock_executors,
                setting: Setting::Rules
            })
        );
    }
}

#[test]
fn agents_default_is_declared() {
    let stock = crate::stock::agents();
    assert_eq!(stock.fallback.output, 128_000);
    assert_eq!(stock.endpoints.len(), 4);
    for name in [b"openai".as_slice(), b"anthropic", b"anthropic-api", b"demo"] {
        let endpoint = stock.endpoints.iter().find(|entry| entry.endpoint.as_ref() == name).unwrap();
        assert_eq!(endpoint.limits.output, 128_000, "{name:?}");
    }
    let payload = stock.profile.iter().find(|item| item.name.as_ref() == b"declared.tool_payload").unwrap();
    assert_eq!(payload.value, 106_464);
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let kinds = crate::stock::kinds(&limits, 1);
    let kind = kinds.iter().find(|kind| kind.number == 21).unwrap();
    assert_eq!(
        (kind.scope, kind.connector, kind.per_scope, kind.charters),
        (jig_domain_core::settings::KindScope::Deployment, 1, 1, 0)
    );
    assert_eq!(kind.value_bytes, 8 + 128 * (4 + 64 + 8) + 64 * (4 + 64 + 29) + 29);
    assert!(crate::stock::forge(&limits).iter().any(|row| (row.kind, row.scope, row.number) == (21, 0, 1)
        && row.value.value == temper_engine_domain_forge::settings::Value::AgentFigures(stock.clone())));
}

fn with_scripted(mut llm: config::Llm) -> config::Llm {
    let scripted = crate::stock::scripted(([127, 0, 0, 1], 8370).into());
    let mut providers = llm.providers.into_vec();
    providers.push(scripted.provider);
    let mut endpoints = llm.endpoints.into_vec();
    endpoints.extend(scripted.endpoints);
    llm.providers = providers.into_boxed_slice();
    llm.endpoints = endpoints.into_boxed_slice();
    llm
}

#[test]
fn stock_setting_names_and_template_display_words_are_distinct() {
    let defaults = crate::stock::checked_with(Box::new([fixtures::small_model()]), 10_660).unwrap();
    let charters = [
        (2, b"implementer".as_slice()),
        (4, b"reviewer"),
        (5, b"goal"),
        (9, b"status"),
        (10, b"trial"),
        (11, b"ask-temper"),
        (13, b"standing-role"),
        (14, b"triager"),
        (15, b"prover"),
        (16, b"porter"),
        (17, b"chat"),
    ];
    assert_eq!(defaults.charters.len(), charters.len());
    for (number, name) in charters {
        let charter = defaults.charters.iter().find(|v| v.number == number).unwrap();
        assert_eq!(charter.name.as_deref(), Some(name), "charter {number}");
    }
    let templates = [
        (1, b"chat".as_slice(), b"chat".as_slice()),
        (2, b"goal", b"goal"),
        (5, b"ask-temper", b"ask"),
        (7, b"standing-role", b"standing role"),
        (8, b"milestone", b"milestone"),
    ];
    assert_eq!(defaults.templates.len(), templates.len());
    for (number, name, shown) in templates {
        let template = defaults.templates.iter().find(|v| v.number == number).unwrap();
        assert_eq!(template.name.as_deref(), Some(name), "template {number}");
        assert_eq!(template.shown.as_ref(), shown, "template {number}");
    }
    assert_eq!(defaults.policies.len(), 1);
    assert_eq!(defaults.policies.get(&1).unwrap().name.as_deref(), Some(b"stock".as_slice()));
}
