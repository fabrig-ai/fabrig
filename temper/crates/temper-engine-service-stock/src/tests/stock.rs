//! Stock settings are checked by jig and document members name their store replacement.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary step tests generate documents and compare embedded instruction bytes"
)]
use super::fixtures;
use crate::stock::{ASK_INSTRUCTIONS, CHAT_INSTRUCTIONS};
use jig_domain_core::test_access;
use jig_protocol_config as config;
use temper_client_protocol_wire::v1::Record;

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
    let sol = engine.llm.models.iter().find(|entry| entry.model.name.as_ref() == b"gpt-6.1-sol").unwrap().clone();
    let defaults = crate::stock::checked_with(Box::new([sol]), engine.limits.core.tasks.result_bytes).unwrap();
    config::pass(&mut engine, defaults).unwrap();
    engine
}
fn without_projects() -> Box<[u8]> {
    generated()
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
fn stock_brings_only_the_copy_chat_and_written_change_executors() {
    use jig_domain_authority::Executor;
    use temper_engine_domain_forge::{FINISH_KIND, HEAD_KIND, WRITE_KIND};

    let mut engine = engine(&generated());
    let defaults = crate::stock::Given::Stock.defaults(&engine.llm, engine.limits.core.tasks.result_bytes).unwrap();
    let expected =
        [Executor::Charter(17), Executor::Job(FINISH_KIND), Executor::Job(HEAD_KIND), Executor::Job(WRITE_KIND)];
    assert_eq!(defaults.brought.as_ref(), &expected);
    for executor in &expected {
        assert!(crate::stock::DELEGATED_EXECUTORS.contains(executor));
    }
    config::pass(&mut engine, defaults).unwrap();
    assert_eq!(config::core(&engine, [3; 16], 11).defaults.brought.as_ref(), &expected);
}

#[test]
fn stock_chat_follows_the_implementers_capabilities_and_keeps_its_own_run() {
    use jig_domain_core::settings::{CharterCapabilities, Current, Edit, Item, Overlay, Setting, Value};
    use jig_domain_tasks::{Tools, WakePolicy};
    let engine = engine(&generated());
    let defaults = crate::stock::defaults(&engine.llm, engine.limits.core.tasks.result_bytes);
    let mut current = Current::new(defaults, &engine.limits.core, &[]);
    current.charter_capabilities = Some(CharterCapabilities { target: 17, source: 2 });
    let chat = current.made_charter(17, false, &[]).unwrap();
    assert_eq!(chat.name.as_deref(), Some(b"chat".as_slice()));
    assert_eq!(chat.policy.tools, Tools(514));
    assert!(!chat.policy.shell);
    assert_eq!(chat.policy.waiting, skein_lib::Duration::from_millis(0));
    assert!(chat.policy.resume);
    assert_eq!(chat.wake, WakePolicy::DEFAULT);
    let mut overlay = Overlay::empty();
    overlay.shell = Some(true);
    overlay.alternatives = Some(Box::new([]));
    overlay.model = Some(chat.policy.alternatives[0].clone());
    overlay.tools = Some(Tools(512));
    let edits = [Item { setting: Setting::Charter(2), edit: Edit::Set(Value::Overlay(Box::new(overlay))) }];
    let implementer = current.made_charter(2, false, &edits).unwrap();
    let overlaid_chat = current.made_charter(17, false, &edits).unwrap();
    assert!(overlaid_chat.policy.shell, "the implementer's overlay grants shell to its chat");
    assert_eq!(overlaid_chat.policy.model, implementer.policy.model);
    assert_eq!(overlaid_chat.policy.alternatives, implementer.policy.alternatives);
    assert_eq!(overlaid_chat.hosts, implementer.hosts);
    assert_eq!(overlaid_chat.policy.tools, implementer.policy.tools);
    assert_eq!(overlaid_chat.policy.waiting, chat.policy.waiting);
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
}

#[test]
fn a_stored_charter_one_edit_keeps_its_settings_when_chat_is_renamed() {
    use jig_domain_core::settings::{Changed, Current, Setting, Value, names};
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let mut current = Current::new(defaults, &engine.limits.core, &[]);
    let mut edit = current.made_charter(1, false, &[]).unwrap();
    edit.name = Some(b"chat".as_slice().into());
    edit.policy.instructions = b"The deployment's edited conversation instructions.".as_slice().into();
    current
        .changes
        .insert(Setting::Charter(1), Changed { value: Some(Value::Charter(Box::new(edit.clone()))), revision: 2 })
        .unwrap();

    assert!(names::restore(&mut current).is_empty(), "a default's edit keeps its setting number");
    edit.name = Some(b"delegating-chat".as_slice().into());
    assert_eq!(current.made_charter(1, false, &[]), Some(edit));
    assert_eq!(current.made_charter(17, false, &[]).unwrap().name.as_deref(), Some(b"chat".as_slice()));
}

#[test]
fn stock_chats_can_delegate_message_and_read_the_forge() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let template = defaults.templates.iter().find(|template| template.number == 1).expect("stock chat template");
    assert_eq!(template.executor, jig_domain_people::TemplateExecutor::Charter(1));
    assert!(template.resources.is_empty());
    let charter = defaults.charters.iter().find(|charter| charter.number == 1).expect("stock delegating chat");
    assert_eq!(charter.policy.tools, jig_domain_tasks::Tools(1023));
    let policy = &defaults.policies.get(&1).expect("stock policy 1").policy;
    let families = jig_domain_core::ToolFamilies::JIG;
    for authority in [&defaults.rules.ceiling, &policy.ceiling, &policy.roles[0].authority] {
        assert_eq!(
            authority.tools,
            jig_domain_authority::Tools(
                families.delegate.0
                    | families.message.0
                    | families.control.0
                    | families.subscribe.0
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
        assert_eq!(authority.tools, Tools(4007));
        assert!(authority.note_resources.is_empty());
    }
    let observer = &policy.roles.iter().find(|role| role.number == 3).expect("observer").authority;
    assert_eq!(observer.notes, Scopes(0));
    assert!(observer.note_resources.is_empty());
}

// temper/docs/design/protocol/configuration/reference.md: reference settings widen stock authority.
#[test]
fn configure_reference_authority_allows_coordinator_tools() {
    use jig_domain_authority::{Answer, Call, NoteScope, Scopes};
    // The reference removes two charters from stock; the role also omits the other two roles.
    const REFERENCE_CEILING_EXECUTORS: usize = 23;
    const REFERENCE_ROLE_EXECUTORS: usize = 21;
    let engine = engine(&generated());
    let stock = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let policy = stock.policies.get(&1).unwrap().policy.clone();
    let before = reference_domain(stock.rules.clone(), policy.clone(), engine.limits.core.authority);
    assert_eq!(reference_call(&before, &policy.roles[0].authority, 8, Call::Tool), Answer::Refuse);
    for family in [32, 128, 256] {
        assert_eq!(reference_call(&before, &policy.roles[0].authority, family, Call::Tool), Answer::Allow);
    }
    let required = reference_requirements();
    assert_eq!(required.tools, 440);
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
            .filter(|kind| {
                *kind != jig_domain_authority::Executor::Charter(12)
                    && *kind != jig_domain_authority::Executor::Charter(13)
            })
            .collect();
    }
    widen_reference(&mut configured.roles[0].authority, &required);
    assert_eq!(rules.ceiling.delegation.kinds.len(), REFERENCE_CEILING_EXECUTORS);
    assert_eq!(configured.ceiling.delegation.kinds.len(), REFERENCE_CEILING_EXECUTORS);
    assert_eq!(configured.roles[0].authority.delegation.kinds.len(), REFERENCE_ROLE_EXECUTORS);
    for (old, new) in [
        (&stock.rules.ceiling, &rules.ceiling),
        (&policy.ceiling, &configured.ceiling),
        (&policy.roles[0].authority, &configured.roles[0].authority),
    ] {
        assert_reference_authority(old, new);
    }
    let after = reference_domain(rules, configured.clone(), engine.limits.core.authority);
    let caller = &configured.roles[0].authority;
    for family in [8, 16, 32, 128, 256] {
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
    assert_eq!(new.tools, Tools(4031));
    assert_eq!(new.notes, Scopes(3));
    for retired in [6, 7, 8, 12, 13] {
        assert!(!new.delegation.kinds.contains(&Executor::Charter(retired)));
    }
    let mut restored = new.clone();
    restored.tools = old.tools;
    restored.notes = old.notes;
    restored.delegation.kinds = old.delegation.kinds.clone();
    assert_eq!(&restored, old, "budgets, grants and other authority fields survive");
    for executor in [
        Executor::Charter(5),
        Executor::Charter(17),
        Executor::Procedure(6),
        Executor::Job(4),
        Executor::Job(temper_engine_domain_forge::FINISH_KIND),
        Executor::Job(temper_engine_domain_forge::HEAD_KIND),
        Executor::Job(temper_engine_domain_forge::WRITE_KIND),
        Executor::Role(0),
    ] {
        assert!(new.delegation.kinds.contains(&executor));
    }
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
    kinds.retain(|kind| *kind != Executor::Charter(12) && *kind != Executor::Charter(13));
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
    assert!(set.coordinator.unwrap().contains("answer or defer before you go on with anything else"));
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
fn the_goal_defers_questions_it_cannot_answer_yet() {
    let engine = engine(&generated());
    let coordinator = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let part = coordinator.parts.iter().find(|part| part.on.contains(jig_domain_tasks::Reasons::QUESTION)).unwrap();
    assert!(part.on.contains(jig_domain_tasks::Reasons::FIRST));
    let words = core::str::from_utf8(&part.instructions).unwrap();
    assert!(words.contains(
        "defer it, with `message`'s `defer` form\n  to its asker, naming what you wait for (the answer to the question you\n  passed up, a task, or a time) and why. Never leave a question open without\n  answering or deferring it."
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
    assert!(words.contains("If refused,\n  defer the question until the dependency ends; answer only once it lands"));
    assert!(words.contains("The engine relays your answer at once to the producer that started from it"));
    assert!(words.contains("its next run first merges g's landing tip, then delivers"));
}

#[test]
fn the_coordinators_charter_makes_no_landing_or_close_out() {
    let set = crate::stock::charter_set();
    assert!(set.common.unwrap().contains("No agent merges or lands."));
    let goal = set.goal.unwrap();
    assert!(goal.contains("Only the closer lands g and ends the goal."));
    assert!(set.design.unwrap().starts_with("# How this project keeps design\n"));
    assert!(goal.contains("never to main's"));
    assert!(goal.contains("Then `subscribe` to it"));
    assert!(set.designer.unwrap().contains("Your changes' questions and failures reach you as you work"));
    let coordinator = set.coordinator.unwrap();
    assert!(coordinator.contains("**A failure:** read its report."));
    assert!(coordinator.contains("**Your closer's escalation**"));
    assert!(coordinator.contains("Never write or land g yourself."));
    assert!(coordinator.contains("pass it up to your person with `decide_escalation`"));
}

#[test]
fn the_coordinators_wake_policy_wakes_on_a_failure_or_the_last_result() {
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 5).expect("stock coordinator");
    assert_eq!(charter.wake.results, jig_domain_tasks::ResultsWake::LastOrFailure);
}

#[test]
fn stock_chats_inspect_and_delegate_while_coders_modify() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for charter in &defaults.charters {
        let number = charter.number;
        assert_eq!(charter.policy.inspect, number < 9 || number == 17);
        assert!(!charter.policy.shell);
        assert_eq!(charter.policy.modify, number == 2 || number == 5 || number == 17);
        assert_eq!(charter.policy.agents, number == 1 || number == 2 || number == 5 || number == 12 || number == 17);
    }
}

#[test]
fn ask_temper_is_charter_11_and_template_5() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 11).expect("Ask temper charter");
    let mut expected = defaults.charters.iter().find(|charter| charter.number == 1).unwrap().clone();
    expected.number = 11;
    expected.name = Some(b"ask-temper".as_slice().into());
    expected.policy.instructions = ASK_INSTRUCTIONS.as_bytes().into();
    expected.policy.inspect = false;
    expected.policy.modify = false;
    expected.policy.agents = false;
    expected.policy.tools = jig_domain_tasks::Tools(3072);
    assert_eq!(*charter, expected);
    let words = core::str::from_utf8(&charter.policy.instructions).unwrap();
    assert!(words.contains(temper_engine_smith::ADDRESSES));
    assert!(
        words.contains("project-classes: what agents decide for a person and what asks them, by kind and by path set.")
    );
    ask_design_first_rules(words);
    assert!(words.len() <= 10_240, "Ask temper's instructions fit draft/ask-temper.md, 4.1's 10 KB");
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
    let (_, configuring) = words.split_once("## Configuring\n\n").expect("Configuring part");
    let (configuring, _) = configuring.split_once("## Showing").expect("Showing follows Configuring");
    assert!(configuring.lines().any(|line| line == "A project's own ways are files in its repository's .temper/, landed by a change: help way-file has every part of one, help way-gallery the ways temper ships. Propose a way as its files whole, in the document; nothing you do writes them."));
    assert!(configuring.contains("A new template, charter or policy takes the lowest number from 33 that the settings don't hold and a name of its own that no item of its kind has, never a stock item's; a stock item keeps its name. A model you add takes the highest free number."));
    assert!(configuring.contains("With it, write in their terms what the pages show: charter-words for each charter, what it does; project-words for the project's own way, a headline and a short lede."));
    assert!(configuring.contains("Draw in it what it describes, as Showing says: the project's path from its view, never as a list of steps, and a proposal that waits from its own view until it is decided."));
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
        r"Draw whatever a picture says faster than words, in a reply and in the document. Draw what exists from a view, a fenced block naming it:
```view
path OWNER/NAME main @revision N
```
Views: path OWNER/NAME [BRANCH] · way NAME · charter N · proposal tN/K; a path or a charter takes @revision N, the newest when left out. Never draw by hand what a view shows.
A way is drawn, never described: way NAME draws one of temper's stock ways over this project, as see ways lists them. A person who wants a way of their own gets a proposal, which draws its path before and after.
Sketch only what does not exist yet, an idea or a what-if, as a flow: a fenced block, info string mermaid, first line flowchart LR or flowchart TD, then accTitle: its name, then one path joined by -->, each node id[Name<br>caption], who acts in its caption, :::strong after the one that matters:
```mermaid
flowchart LR
accTitle: Two approvals before main
p[Produce<br>an agent] --> c[CI<br>code] --> r[Review<br>an agent] --> a[Two of you<br>approve]:::strong --> m[Merge<br>code]
```
A flow is one path: draw each path as a flow of its own, and set options side by side in a table. A branch, a merge, an edge's label or another shape shows as code, so write none.

"
    );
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
fn the_drafter_is_charter_12_and_template_6() {
    use jig_domain_authority::Executor;
    use jig_domain_core::ToolFamilies;
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 12).expect("drafter charter");
    assert_document_rule(core::str::from_utf8(&charter.policy.instructions).unwrap());
    assert_eq!(charter.policy.tools.0 & ToolFamilies::JIG.delegate.0, 0);
    assert_eq!(charter.policy.tools.0 & ToolFamilies::JIG.settings, 0);
    assert_eq!(charter.policy.tools.0 & ToolFamilies::JIG.ask.0, 0);
    let mut expected = defaults.charters.iter().find(|charter| charter.number == 1).unwrap().clone();
    expected.number = 12;
    expected.name = Some(b"drafter".as_slice().into());
    expected.policy.instructions = include_bytes!("../stock/drafter.txt").as_slice().into();
    expected.policy.inspect = false;
    expected.policy.modify = false;
    expected.policy.shell = false;
    expected.policy.agents = true;
    expected.policy.tools = jig_domain_tasks::Tools(1022);
    assert_eq!(*charter, expected);
    let mut expected = defaults.templates.iter().find(|template| template.number == 1).unwrap().clone();
    expected.number = 6;
    expected.name = Some(b"design-session".as_slice().into());
    expected.shown = b"design session".as_slice().into();
    expected.executor = jig_domain_people::TemplateExecutor::Charter(12);
    assert_eq!(*defaults.templates.iter().find(|template| template.number == 6).unwrap(), expected);
    let policy = &defaults.policies.get(&1).unwrap().policy;
    for authority in [&defaults.rules.ceiling, &policy.ceiling] {
        assert!(authority.delegation.kinds.contains(&Executor::Charter(12)));
    }
    for role in &policy.roles {
        if role.number == 3 {
            assert!(role.authority.delegation.kinds.is_empty());
        } else {
            assert!(role.authority.delegation.kinds.contains(&Executor::Charter(12)));
        }
    }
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
    for ((part, reasons), (_, words)) in
        charter.parts.iter().zip([Reasons::FIRST, Reasons(Reasons::ALL.0 & !Reasons::FIRST.0)]).zip(&sections[1..])
    {
        assert_eq!(part.on, reasons);
        assert_eq!(part.instructions.as_ref(), words.trim_matches('\n').as_bytes());
    }
    assert!(charter.policy.resume);
    assert_eq!(charter.policy.waiting, skein_lib::Duration::ZERO);
    assert_eq!(charter.policy.tools.0, 2047);
    assert!(!charter.policy.inspect && !charter.policy.modify && !charter.policy.shell && !charter.policy.agents);
    assert!(charter.documents.is_empty());
    let coordinator = defaults.charters.iter().find(|charter| charter.number == 5).unwrap();
    assert_eq!(charter.wake, jig_domain_tasks::WakePolicy { results: ResultsWake::Each, ..coordinator.wake });
    assert_eq!((charter.policy.turns, charter.policy.time), (coordinator.policy.turns, coordinator.policy.time));
    assert_eq!((charter.policy.reserve_turns, charter.policy.reserve_time), (1, skein_lib::Duration::from_secs(300)));
    let template = defaults.templates.iter().find(|template| template.number == 7).expect("standing role template");
    assert_eq!(template.shown.as_ref(), b"standing role");
    assert_eq!(template.executor, TemplateExecutor::Chosen);
    assert_eq!(template.budget, TemplateBudget::Given);
    assert_eq!(template.deadline, TemplateDeadline::None);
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
    let mut defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let template = defaults.templates.iter().find(|template| template.number == 8).expect("milestone template");
    assert_eq!(
        *template,
        jig_domain_core::Template {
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
    defaults.providers = config::llm::provider_values(&engine.llm);
    let current = jig_domain_core::settings::Current::new(defaults, &engine.limits.core, &[]);
    let core = config::core(&engine, [1; 16], 7);
    assert_eq!(
        jig_domain_core::settings::check(&current, &core.settings, &core.connectors, &engine.limits.core),
        Ok(())
    );
}

#[test]
fn the_stocks_ways_are_two_and_four_never_eight() {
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
        assert_eq!(numbers.as_ref(), [2, 4]);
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
fn area_owning_stock_roles_propose_words_where_the_areas_are_held() {
    const SETTING: &str = "Propose changes to your own rules, wakes or budget with `propose_settings`. ";
    const AREA: &str = "Propose your own area's words with `start` in the home's `.temper/areas.toml` if it holds one, else with `propose_settings`.";
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for (number, own_area_words) in [(13, true), (14, false), (15, true), (16, true)] {
        let charter = defaults.charters.iter().find(|charter| charter.number == number).unwrap();
        let shared = core::str::from_utf8(&charter.policy.instructions).unwrap();
        let (_, after_settings) = shared.split_once(SETTING).expect("stock explains proposals of settings");
        assert_eq!(after_settings.starts_with(AREA), own_area_words, "charter {number}");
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
fn the_standing_role_talks_keeps_a_session_line_and_sets_its_weekly_report() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let charter = defaults.charters.iter().find(|charter| charter.number == 13).expect("standing role charter");
    let shared = core::str::from_utf8(&charter.policy.instructions).unwrap();
    assert!(shared.contains("Add it to my rules?"));
    assert!(shared.contains("1. Yes, add it"));
    assert!(shared.contains("Tell it something else"));
    assert!(shared.contains("with `propose_settings`, your reason naming the talk"));
    assert!(shared.contains("an owner of the deployment accepts it, and name the proposal"));
    assert!(shared.contains("An instruction for the work at hand goes in your Now"));
    assert!(shared.contains("A decision becomes a record"));
    assert!(shared.contains("Open your Now with one line saying what this session has done so far"));
    assert!(shared.contains("session's line on Team"));
    assert!(shared.contains("write the note described `report` in your own task scope, whole, replacing last week's"));
    assert!(shared.contains("what you spent, from your brief's period line"));
    let first = core::str::from_utf8(&charter.parts[0].instructions).unwrap();
    assert!(first.contains("Set a timer for Mondays at 06:00 UTC, repeating every week, for your weekly report"));
    assert!(first.contains("say in your Now that it is set"));
    let work = core::str::from_utf8(&charter.parts[1].instructions).unwrap();
    assert!(work.contains("If your Now doesn't say that your weekly report's timer is set, set it"));
}

#[test]
fn stock_models_keep_a_five_minute_cache_except_the_scripted_one() {
    let models = crate::stock::models(&with_scripted(engine(&generated()).llm));
    assert_eq!(models.len(), 9);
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
fn the_chats_opening_sends_plain_edits_directly_to_change() {
    let words = CHAT_INSTRUCTIONS;
    let opening = words.split("If your brief says you are an advisor").next().expect("opening");
    assert!(
        opening.contains(
            "Repository changes must go through change; never implement them by writing your chat workspace."
        )
    );
    assert!(opening.contains("then call change with their request and only what you read"));
    assert!(opening.contains("call read_forge what=branch with its repository before you say it isn't there"));
}

#[test]
fn the_chats_words_send_plain_changes_to_change() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.starts_with("Help the person with their work.\n"));
    assert!(words.contains("then call change with their request and only what you read"));
    assert!(words.contains("Call goal only when they want to hear a plan or give a go-ahead before anything changes"));
    assert!(words.contains("never call change for work they want agreed first"));
    assert!(!words.contains("never call change yourself"));
    assert!(words.contains("Only if your brief says the work is to be agreed"));
    assert!(words.contains("Otherwise do the work without asking."));
    assert!(words.contains(
        "If your brief says you are a goal, use this goal paragraph; the chat and document paragraphs are for chats alone."
    ));
    assert!(words.contains(
        "If neither line is in your brief, you are the person's chat, and the following document rule is also yours."
    ));
}

// temper/docs/design/domain/agent/agents.md, 2, Its person by name.
#[test]
fn person_requested_charters_name_their_person_when_speaking_of_them() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for number in [1, 5, 13, 14, 15, 16] {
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
fn the_goals_charter_asks_for_one_report_revised_in_place() {
    let words = CHAT_INSTRUCTIONS;
    let goal = words
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("If your brief says you are a goal"))
        .expect("goal paragraph");
    for phrase in [
        "If your brief says [Requested by person N], your requester is that person, who has no task to message: wherever you would ask them with message, call delegate instead with one task: executor {kind: person, person: N}, N from that line and no one else; spec words your question; contract {kind: report, words: 4096}; authority {tools: 0, grants: [], delegation: {kinds: [], tasks: 0, depth: 0}, budget: {spend: 0}, notes: 0}. Then call wait: its result is their answer.",
        "After planning",
        "report: ` then a one-line headline for the person saying what the work does for the project, what the goal has done and what's left, not which suite or tier failed, naming no task, change or pull request by number, no draft code or branch, and none of the words of how goals run, as \"Most of it is in; the last two parts are being built.\"",
        "Left: ",
        "Risk: ",
        "Decided: ",
        "naming the task and project your brief's task section names",
        "in the first person",
        "Revise it in place, naming the note and its revision from your brief's index",
        "A message that changes the plan becomes an amendment you show your person first.",
    ] {
        assert!(goal.contains(phrase), "{phrase}");
    }
    assert!(!goal.contains("5 of its 7 changes"));
}

fn chat_and_goal_use_asking() {
    let words = CHAT_INSTRUCTIONS;
    for prefix in ["If your brief says you are a goal", "If neither line"] {
        let paragraph = words.split("\n\n").find(|paragraph| paragraph.starts_with(prefix)).expect("role paragraph");
        assert!(paragraph.contains("Use Reports, Asking and Titles."));
    }
}

#[test]
fn goals_changes_and_roles_open_with_titles_for_a_person() {
    chat_and_goal_use_asking();
    let words = CHAT_INSTRUCTIONS;
    let titles = words
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("Titles, for a goal and the person's chat:"))
        .expect("titles paragraph");
    let rule = "with a title line: at most 60 characters naming the work in plain words, with no draft codes or internal names, as Store shape · history in task logs; the rest follows on the lines below.";
    assert!(titles.contains(&format!("Open the words of each goal and change you start {rule}")));
    assert!(!words.contains("Store shape S7"));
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

// temper/docs/design/protocol/configuration/stock.md; domain/agent/tools.md.
#[test]
fn a_goal_is_told_to_call_decided_before_it_asks() {
    chat_and_goal_use_asking();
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
    for (words, prefixes) in [(CHAT_INSTRUCTIONS, &["Asking, for a goal and the person's chat:"][..])] {
        for prefix in prefixes {
            let paragraph =
                words.split("\n\n").find(|paragraph| paragraph.starts_with(prefix)).expect("asking paragraph");
            assert!(paragraph.contains("Before asking the person anything, call decided with the question, its options, the one you'd take, why, its kind, the paths the choice would change, and under where an item of the project's classes with words covers it (see settings project-classes); on Decided carry on and ask no one; on Ask, ask as the answer says."));
            assert!(paragraph.contains(decision));
            assert!(paragraph.contains("Use money for funds and budgets, irreversible for rewriting history, deleting work that hasn't landed or a store's data, rules for a change to the project's classes, a landing rule or a standing role's rules, and other for what fits none of the eleven; these always wait too. Sign-ins, machines and a plan's go-ahead always wait."));
        }
    }
    let goal = crate::stock::charter_set().goal.unwrap();
    let asking = goal
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("**Asking your requester.**"))
        .expect("goal's asking paragraph");
    assert!(asking.contains("(see settings project-classes). Write its question in one sentence, the situation as a person reads it, and each option in one line; commits, figures and task or pull numbers go in its why. On Decided, carry on with it and ask no one; on Ask, ask as the answer says."));
    assert!(goal.contains("`decide_escalation`, which passes an escalation up"));
    for words in [
        "Before you ask anything, call `decided`",
        "the question, its options, the one you'd take, why, its kind, the paths",
        "see settings project-classes",
        "other for what fits none of the eleven",
        "On Decided, carry on with it and ask no one; on Ask, ask as the answer says.",
        "If you're told a decision was overturned, ask it with `message`",
    ] {
        assert!(goal.contains(words), "{words}");
    }

    assert!(
        CHAT_INSTRUCTIONS
            .contains("If they tell you a decision was overturned, ask it with message, as a question, and wait.")
    );
}

// temper/docs/design/domain/finding-holdings.md, 6 and 7.
#[test]
fn the_triager_reads_what_it_holds_and_defers_groups() {
    let words = include_str!("../stock/triager.md");
    let mut paragraphs = words.strip_prefix("## shared\n\n").unwrap().split("\n\n");
    assert!(paragraphs.next().unwrap().starts_with(
        "You are the project's triager. Your brief's What you hold lists the findings you hold, oldest first; read the rest, and the project's areas and their owners' words, with the `finding` tool's `list`."
    ));
    assert_eq!(
        paragraphs.next().unwrap(),
        "Settle each finding you hold with one act, or defer it with the `finding` tool's `defer`: `why` in a line, and `until` an answer you asked for, a task's end or a time at most six hours ahead. Defer what you mean to act on together rather than leave it, as \"grouping with 2/162 and 2/163\". A finding you heard and left is reminded every 30 minutes until you settle or defer it."
    );
    let (_, first) = words.split_once("## part, on: first\n\n").unwrap();
    let (first, _) = first.split_once("\n\n## part, on:").unwrap();
    assert!(first.contains("Read What you hold, and triage or defer each finding in it."));
}

// temper/docs/design/domain/red-repairs.md, 2, 4.4 and 9.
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

// temper/docs/design/domain/areas.md, 6, Its groups; domain/agent/agents.md, 2.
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

// temper/docs/design/domain/areas.md, 6, Its groups.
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
    chat_and_goal_use_asking();
    for (words, prefixes) in [(CHAT_INSTRUCTIONS, &["Asking, for a goal and the person's chat:"][..])] {
        for prefix in prefixes {
            let paragraph =
                words.split("\n\n").find(|paragraph| paragraph.starts_with(prefix)).expect("asking paragraph");
            assert!(
                paragraph.contains("If your words hold the line Asks: always, every answer is Ask."),
                "Asks: always calls decided and records why it asks"
            );
        }
    }
    assert!(
        crate::stock::charter_set()
            .goal
            .unwrap()
            .contains("If your words hold the line `Asks: always`, every answer is Ask.")
    );
}

#[test]
fn the_chats_words_tell_the_person_when_its_change_or_goal_holds() {
    let words = CHAT_INSTRUCTIONS;
    let chat = words.split("\n\n").find(|paragraph| paragraph.starts_with("If neither line")).expect("chat paragraph");
    assert!(chat.contains("When a change or goal you started holds, tell the person at once in words what it waits on and that it waits in their inbox for them to decide: release it to go on, or cancel it; then wait."));
}

#[test]
fn the_chats_words_send_work_agreed_first_to_a_goal() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.contains("If your brief says you are a goal"), "a goal is told apart by its root brief");
    assert!(
        words.contains("Only if your brief says the work is to be agreed: before anything is changed, send your requester your plan with message, as a question asking whether to go ahead, and call wait until it is answered: never call finish before that answer, nor before every agreed change has landed; if the answer declines, report that and change nothing."),
        "the goal calls wait after asking and finishes only after the answer and all landings"
    );
    assert!(
        words.contains("Call goal only when they want to hear a plan or give a go-ahead before anything changes, with their words whole at once and agree set, even where they ask for an advisor first, since the goal asks one itself: the goal tells its plan and asks them; or when they want a survey that changes nothing. Never write a plan yourself, never ask for their go-ahead in your own reply, never set advisor, and never call change for work they want agreed first. Tell them a question will wait in their inbox."),
        "the chat sends work agreed first to goal with the person's words"
    );
    assert!(
        words.contains("Tell them a question will wait in their inbox"),
        "the chat names the waiting inbox question"
    );
    assert!(
        words.contains("Never answer the work's question yourself: your person answers it in their inbox, and the goal hears it there."),
        "the person answers the question in their inbox and the goal hears it there"
    );
    assert!(words.contains("When the person answers your goal's question, the goal has the answer and does the work: never call change or goal for it yourself; tell the person the work goes ahead."));
}

#[test]
fn the_chats_words_mark_an_advisors_read_only_report() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.split("\n\n").any(|paragraph| paragraph == "If your brief says you are an advisor, do only that: read what it asks with the forge's reads, change nothing, ask no one, and report what you found."), "the advisor has its own paragraph");
}

#[test]
fn only_the_goals_paragraph_ends_with_the_questions_line_form() {
    // domain/agent/agents.md, 2: a goal writes its question in the client's line form.
    const SENTENCE: &str = " Write a question to your requester as one line asking it, a blank line, what they need to know, then a line starting Saw: with what you saw, and a line starting Choice: for each option, the one you recommend ending (recommended).";
    let words = CHAT_INSTRUCTIONS;
    for (role, expected) in [
        ("If your brief says you are a goal", true),
        ("If neither line is in your brief", false),
        ("If your brief says you are an advisor", false),
    ] {
        let paragraph = words.split("\n\n").find(|paragraph| paragraph.starts_with(role)).expect("role instructions");
        assert_eq!(paragraph.contains(SENTENCE.trim_start()), expected, "{role}: question line form");
        assert_eq!(paragraph.ends_with(SENTENCE), expected, "{role}: question line form ends the paragraph");
    }
}

#[test]
fn the_goals_words_survey_before_planning_and_sequence_changes() {
    let words = CHAT_INSTRUCTIONS;
    assert!(
        words.contains("The work and its changes are yours, so call goal only with advisor set"),
        "the goal owns its work and changes and delegates only advisors with goal"
    );
    assert!(words.contains("if your words ask for an advisor, or you need the code read before you can plan, call goal with advisor set and words saying what to read and report; wait for its report, and name what it found in your plan."), "the goal surveys before planning");
    assert!(words.contains("Make each change with change, one at a time, waiting for its result: when one builds on another, call change for it only after the first's result says it landed, and say in its words what to reuse."), "the goal waits for landing before dependent changes");
    assert!(
        words.contains(
            "Report once every change has landed, each as its result's Landed line says it: that it landed, its pull request and its merge commit; name no check or test it doesn't."
        ),
        "the goal reports after every change lands"
    );
}

#[test]
fn the_chats_words_say_a_delegate_is_started_until_it_reports() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.contains("After calling change, say only that work started until the delegate reports."));
    assert!(words.contains("For successful NoChange, tell the person nothing changed and why from the delegate's conclusion; claim no landing, implementation or tests."));
}

#[test]
fn the_goal_and_chat_report_only_the_checks_named_in_the_result() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.contains("Report the goal's landed pull requests and merge commits."));
    assert!(!words.contains("When the goal reports, tell them what landed."));
    assert!(!words.contains(
        "Report once every change has landed, each as its result says it, naming no check or test it doesn't."
    ));
    assert!(
        words.contains(
            "Report once every change has landed, each as its result's Landed line says it: that it landed, its pull request and its merge commit; name no check or test it doesn't."
        ),
        "the goal names only the checks in the change's result"
    );
    assert!(
        words.contains("Name only checks or tests the result names."),
        "the chat names only the checks in the result it hears"
    );
    let reporting =
        words.split("\n\n").find(|paragraph| paragraph.starts_with("Reports:")).expect("shared reporting rules");
    for rule in [
        "CI status cannot prove compilation, tests or execution",
        "even if a producer could not compile or run",
        "Starter echo checks run no code",
        "Use result or forge evidence",
        "else say unknown",
    ] {
        assert!(reporting.contains(rule), "missing reporting instruction: {rule}");
    }
    for role in ["If your brief says you are a goal", "If neither line is in your brief"] {
        let paragraph = words.split("\n\n").find(|paragraph| paragraph.starts_with(role)).expect("role instructions");
        assert!(paragraph.contains("Use Reports, Asking and Titles."), "{role} must retain reporting rules");
    }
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
                && model.model.name.as_ref() != b"gpt-6-astra"
        })
        .collect();
    unnamed.llm.models.reverse();
    for (llm, ordinary, asking) in [
        (single_engine().llm, vec!["gpt-6.1-sol"], vec!["gpt-6.1-sol"]),
        (
            engine(&generated()).llm,
            vec![
                "claude-opus-5-5",
                "gpt-6.2-sol",
                "claude-sonnet-5-5",
                "claude-fable-5-1",
                "gpt-6.1-sol",
                "gpt-6-astra",
                "gpt-6.1-terra",
                "gpt-6-luna",
            ],
            vec![
                "claude-opus-5-5",
                "gpt-6-astra",
                "gpt-6.2-sol",
                "claude-sonnet-5-5",
                "claude-fable-5-1",
                "gpt-6.1-sol",
                "gpt-6.1-terra",
                "gpt-6-luna",
            ],
        ),
        (
            engine(&temper_config_shell::init_document(false)).llm,
            vec![
                "claude-opus-5-5",
                "gpt-6.2-sol",
                "claude-sonnet-5-5",
                "claude-fable-5-1",
                "gpt-6.1-sol",
                "gpt-6-astra",
                "gpt-6.1-terra",
                "gpt-6-luna",
            ],
            vec![
                "claude-opus-5-5",
                "gpt-6-astra",
                "gpt-6.2-sol",
                "claude-sonnet-5-5",
                "claude-fable-5-1",
                "gpt-6.1-sol",
                "gpt-6.1-terra",
                "gpt-6-luna",
            ],
        ),
        (
            unnamed.llm,
            vec!["claude-sonnet-5-5", "claude-fable-5-1", "gpt-6.1-sol", "gpt-6.1-terra", "gpt-6-luna"],
            vec!["claude-sonnet-5-5", "claude-fable-5-1", "gpt-6.1-sol", "gpt-6.1-terra", "gpt-6-luna"],
        ),
    ] {
        let defaults = crate::stock::checked_with(llm.models.clone(), 10_660).expect("representable stock");
        for charter in &defaults.charters {
            let names = if charter.number == 11 { &asking } else { &ordinary };
            assert!(charter.rest);
            let first_choices: &[&[u8]] = if charter.number == 11 {
                &[b"claude-opus-5-5", b"gpt-6-astra", b"gpt-6.2-sol"]
            } else {
                &[b"claude-opus-5-5", b"gpt-6.2-sol"]
            };
            let choices: Box<[_]> =
                core::iter::once(&charter.policy.model).chain(&charter.policy.alternatives).collect();
            if choices.iter().any(|model| first_choices.contains(&model.name.as_ref())) {
                assert!(choices.iter().all(|model| first_choices.contains(&model.name.as_ref())));
            } else {
                assert_eq!(choices.len(), 1);
                assert_eq!(choices[0], &defaults.models.iter().min_by_key(|entry| entry.number).unwrap().model);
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
fn stock_charters_put_revised_requests_and_answers_first() {
    let engine = single_engine();
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let reviewer = defaults.charters.iter().find(|charter| charter.number == 4).expect("review charter");
    let words = core::str::from_utf8(&reviewer.policy.instructions).expect("review instructions");
    assert!(words.starts_with(concat!(
        "Review the change at the named head: read its pull request, the files it changes and its checks, and judge them against what the change was asked to do. ",
        "What it was asked is its current spec and rulings, which end your brief's task: where its title, its original request, its pull request's body or any remarks say otherwise, they are supporting evidence, and the spec and rulings come first. ",
        "Then give your verdict"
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
        "approve it, or request changes, saying what to change and why",
        "You only read: never edit, push or run anything.",
        "If you cannot read the change, or cannot judge it for any other reason",
        "finish failed and say why: never request changes for that.",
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
    // protocol/configuration/stock.md: news and answer credits, four live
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
    let astra = init[4].clone();
    let astra_c = jig_domain_core::most_costly(&astra.model).unwrap();
    assert_eq!(astra_c, 16_886, "Astra's window and output at their rates, rounded once");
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
        ("cheap before Fable", Box::new([cheap, init[2].clone()]), c, 4 * c),
        ("OpenAI only", Box::new([astra]), astra_c, 4 * astra_c),
    ] {
        let stock = crate::stock::checked_with(models, engine.limits.core.tasks.result_bytes).expect("world stock");
        assert_eq!(stock.rules.minimum_run_spend, 2 * c, "{row}");
        assert_eq!(stock.rules.maximum_run_spend, k, "{row}");
        for (number, turns, seconds) in [(1, 64, 3600), (2, 800, 28_800), (5, 800, 28_800), (9, 4, 300)] {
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
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind: prepare.kind.0 },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes: Box::new([]), deadline: Duration::from_secs(3_600) })),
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
fn the_chats_words_read_a_changes_code_before_briefing_it() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.contains("For a repository change, first read touched code through forge reads (read_forge what=branch for its head, then read_forge what=file), then call change with their request and only what you read: never describe unread code."));
    assert!(words.contains("If a requested fix's fault is absent, change nothing: tell the person what the code has."));
}

#[test]
fn the_chats_words_report_only_the_landed_results_or_pull_requests_change() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.contains("When a change lands, tell them so with the pull request and merge commit its Landed line names, and what it changed only as its result or its pull request says, never by restating their request as done."));
}

#[test]
fn the_chats_words_route_repository_edits_through_change_and_wait_for_landing() {
    let words = CHAT_INSTRUCTIONS;
    assert!(
        words.contains(
            "Repository changes must go through change; never implement them by writing your chat workspace."
        )
    );
    assert!(words.contains("After calling change, say only that work started until the delegate reports."));
    assert!(words.contains("Name only checks or tests the result names."));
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
    // Two list lengths, twenty 128-byte items (each with an act option tag),
    // one extra byte for the Repair tag in the largest table, and six 553-byte path sets.
    const CLASSES_BYTES: u32 = 8 + 20 * 128 + 1 + 6 * 553;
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
                value_bytes: u32::try_from(
                    temper_client_protocol_wire::v1::ProjectLanding::encoded_bound(
                        &temper_client_protocol_wire::v1::CEILINGS
                    )
                    .expect("landing bound")
                )
                .expect("bounded encoding"),
                per_scope: 1,
                charters: 0
            },
            Kind {
                number: 5,
                scope: KindScope::Project,
                connector: CONNECTOR,
                value_bytes: settings::CARRIER,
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
                // Repositories, branch length prefixes, paths, owner/start/options, producer and check.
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
                    + 8192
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
        ]
    );
    limits.authority.segment_bytes = 6;
    assert_eq!(crate::stock::kinds(&limits, CONNECTOR)[0].value_bytes, rule_bytes - 3 * (9 - 6));
}

#[test]
fn the_binary_gives_the_forges_stock_at_every_start() {
    // protocol/configuration/stock.md: every project's rule 1, both forge charters and each charter's words and template 4's work.
    const ITEMS: usize = 19;
    use temper_engine_domain_forge::{self as forge, settings};
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let stock = crate::stock::forge(&limits);
    assert_eq!(stock.len(), ITEMS);
    assert_eq!(stock.last().unwrap().value.value, settings::Value::Limits(Box::new([])));
    assert_eq!((stock[0].kind, stock[0].scope, stock[0].number), (2, 0, 1));
    assert_eq!(
        stock[0].value.value,
        settings::Value::Rule(settings::LandingRule {
            sets: Box::new([]),
            pattern: forge::GatePattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: forge::GateLast::Open(Box::default()),
            },
            enforce: true,
            ci: true,
            up_to_date: true,
            gates: Box::new([settings::RuleGate {
                number: 1,
                blocking: true,
                freshness: forge::JudgeFreshness::Clean
            }]),
            approvals: Box::default(),
        })
    );
    for (item, kind, number, value) in [
        (&stock[1], 3, 1, settings::Value::Charter(2)),
        (&stock[2], 3, 2, settings::Value::Charter(4)),
        (&stock[3], 11, 4, settings::Value::Goal(settings::TemplateGoal { design: false, close_out: false })),
    ] {
        assert_eq!((item.kind, item.scope, item.number), (kind, 0, number));
        assert_eq!(item.value.value, value);
    }
    for (item, (number, line)) in stock[4..].iter().zip([
        (1, b"talks with you and asks for the changes".as_slice()),
        (2, b"makes each change, repairs it and resolves its conflicts".as_slice()),
        (4, b"reviews each change at its head, and holds it until it approves".as_slice()),
        (5, b"designs a goal's draft, cuts it into changes, and answers what they ask".as_slice()),
        (9, b"writes the few lines at the top of Home, from what landed and what waits".as_slice()),
        (10, b"answers one word, so that a new model is known to run".as_slice()),
        (11, b"explains how work runs here, and proposes changes to it".as_slice()),
        (12, b"writes a draft with you, one question at a time, and starts nothing".as_slice()),
    ]) {
        assert_eq!((item.kind, item.scope, item.number), (9, 0, number));
        assert_eq!(item.value.value, settings::Value::CharterWords(line.into()), "charter {number}");
    }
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
        (1, b"For each chat".as_slice()),
        (11, b"When you ask"),
        (12, b"When you start a draft"),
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
#[expect(clippy::too_many_lines, reason = "stock way rows keep their words and settings together")]
fn the_stock_ways_hold_their_words_and_settings() {
    use temper_engine_domain_forge::{
        self as forge,
        settings::{LandingRule, RuleApproval, RuleGate, Value},
    };
    use temper_engine_domain_ways::Laid;
    use temper_protocol_reaches::{Classes, Way};
    let all = forge::GatePattern {
        segments: Box::new([b"branch".as_slice().into()]),
        last: forge::GateLast::Open(Box::default()),
    };
    let review = LandingRule {
        sets: Box::new([]),
        pattern: all.clone(),
        enforce: true,
        ci: true,
        up_to_date: true,
        gates: Box::new([RuleGate { number: 1, blocking: true, freshness: forge::JudgeFreshness::Clean }]),
        approvals: Box::default(),
    };
    let rows = [
        (
            b"You approve".as_slice(),
            b"You approve every change".as_slice(),
            b"An agent makes each change; nothing reaches main until you approve it.".as_slice(),
            vec![(
                1,
                LandingRule {
                    sets: Box::new([]),
                    pattern: all,
                    enforce: true,
                    ci: true,
                    up_to_date: true,
                    gates: Box::default(),
                    approvals: Box::new([RuleApproval { role: 0, people: 1, freshness: forge::JudgeFreshness::Clean }]),
                },
            )],
            None,
            Some(Classes::stock(Way::YouApprove)),
            false,
        ),
        (
            b"Agents review".as_slice(),
            b"Agents review every change, and code lands it".as_slice(),
            b"An agent makes each change, another reviews it, and code lands it.".as_slice(),
            vec![(1, review)],
            None,
            Some(Classes::stock(Way::AgentsReview)),
            false,
        ),
        (
            b"Draft first".as_slice(),
            b"Draft first, then agents build it on its own branch".as_slice(),
            b"You and an agent write a design draft; agents build it on its own branch, and it lands whole.".as_slice(),
            vec![
                (
                    1,
                    LandingRule {
                        sets: Box::new([]),
                        pattern: forge::GatePattern {
                            segments: Box::new([b"branch".as_slice().into()]),
                            last: forge::GateLast::Exact(b"main".as_slice().into()),
                        },
                        enforce: true,
                        ci: true,
                        up_to_date: true,
                        gates: Box::default(),
                        approvals: Box::default(),
                    },
                ),
                (
                    2,
                    LandingRule {
                        sets: Box::new([]),
                        pattern: forge::GatePattern {
                            segments: Box::new([b"branch".as_slice().into()]),
                            last: forge::GateLast::Open(b"temper".as_slice().into()),
                        },
                        enforce: true,
                        ci: false,
                        up_to_date: false,
                        gates: Box::default(),
                        approvals: Box::default(),
                    },
                ),
            ],
            Some(Laid { drafts: true, goals: true, way: 4 }),
            Some(Classes::stock(Way::DraftFirst)),
            true,
        ),
    ];
    let stock = crate::stock::ways();
    assert_eq!(stock.len(), rows.len());
    for (way, (name, headline, line, rules, ways, classes, delegation)) in stock.iter().zip(rows) {
        assert_eq!(way.name.as_ref(), name);
        assert_eq!(way.headline.as_ref(), headline, "{name:?}");
        assert_eq!(way.line.as_ref(), line, "{name:?}");
        assert_eq!(way.rules.as_ref(), rules.as_slice(), "{name:?}");
        assert_eq!(way.ways, ways, "{name:?}");
        assert_eq!(way.classes, classes, "{name:?}");
        assert_eq!(way.delegation, delegation, "{name:?}");
        if name == b"Draft first" {
            assert_eq!(way.triager, Some(forge::settings::AreaOwner::Charter(14)));
            assert_eq!(
                way.roles.as_ref(),
                &[temper_engine_domain_ways::WayRole {
                    charter: 14,
                    words: b"Routes what comes in to its area's owner, and triages what fits no area."
                        .as_slice()
                        .into(),
                    budget: 25_000,
                }]
            );
            let items = temper_engine_domain_ways::items(way, 7, None);
            let item = items.iter().find(|item| item.kind == 15).unwrap();
            assert_eq!(
                item.edit,
                temper_engine_domain_ways::Edit::Set(Value::ProjectTriager(forge::settings::ProjectTriager {
                    owner: forge::settings::AreaOwner::Charter(14),
                }))
            );
        } else {
            assert_eq!(way.triager, None);
            assert!(way.roles.is_empty());
        }
    }
    let engine = fixtures::engine();
    let limits = crate::limits::engine(&engine.jig.limits, &engine.limits).unwrap();
    let forge_stock = crate::stock::forge(&limits);
    let rule = forge_stock.iter().find(|item| (item.kind, item.number) == (2, 1)).unwrap();
    assert_eq!(Value::Rule(stock[1].rules[0].1.clone()), rule.value.value);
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
    expected.parts = coordinator.parts.clone();
    expected.policy.resume = false;
    expected.policy.waiting = skein_lib::Duration::ZERO;
    expected.policy.tools = jig_domain_tasks::Tools(1023);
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
    let mut expected = stock.templates.iter().find(|template| template.number == 2).unwrap().clone();
    expected.number = 4;
    expected.name = Some(b"draft-goal".as_slice().into());
    expected.shown = b"goal landed whole".as_slice().into();
    expected.executor = jig_domain_people::TemplateExecutor::Charter(5);
    expected.resources = Box::new([jig_domain_people::Symbol { connector: 1, symbol: 1 }]);
    expected.flags.ended_by = jig_domain_tasks::EndedBy::Closer(jig_domain_tasks::Closer { connector: 1, code: 6 });
    assert_eq!(stock.templates.iter().find(|template| template.number == 4).unwrap(), &expected);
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
fn chat_txt_tells_a_chat_to_keep_one_document() {
    let words = CHAT_INSTRUCTIONS;
    assert!(words.contains("the chat and document paragraphs are for chats alone"));
    assert!(words.contains("the following document rule is also yours"));
    let (chat, document) = words.split_once("\n\nWhen the person asks for a draft").expect("document follows chat");
    assert!(chat.contains("If neither line is in your brief"));
    assert!(document.starts_with(" or says \"write this up\", keep one document with note:"));
    assert!(
        document
            .contains("Use join true to continue the line before first without a newline when a line exceeds one call")
    );
    assert_document_rule(document);
}

#[test]
fn stock_words_hold_no_placeholder_a_run_cannot_fill() {
    for words in [
        ASK_INSTRUCTIONS,
        CHAT_INSTRUCTIONS,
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

fn assert_document_rule(words: &str) {
    for phrase in [
        "scope goal, project P and goal T from your brief's [This task: T, in project P]",
        "description its title",
        "Write its first version whole, in Markdown: # TITLE",
        "muted line _Draft, with the user._",
        "one ## section per topic",
        "open questions under ## Open questions",
        "Then change it by lines",
        "revision you read from your brief, recall or your last write's answer",
        "To append, remove is 0 and first the note's lines + 1, or any line past it",
        "Never rewrite it whole past a few KB",
        "build a long document in parts",
        "A refused note says the revision or the line count to use",
        "Say in one sentence what changed",
        "do not repeat the document in your reply",
        "Draw whatever a picture says faster than words, in the document as in a reply",
        "accTitle: A read, end to end",
        "A flow is one path.",
        "set options side by side in a table",
        "so write none",
        "one path joined by -->",
    ] {
        assert!(words.contains(phrase), "missing document instruction: {phrase}");
    }
    assert!(!words.contains("Where a sequence says more drawn"), "obsolete sequence-only drawing rule");
    assert!(!words.contains("Mermaid is not drawn"), "obsolete document instruction: Mermaid is not drawn");
}

#[test]
fn the_status_charter_is_small_and_can_read() {
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let status = defaults.charters.iter().find(|charter| charter.number == 9).expect("status charter");
    let mut expected = defaults.charters[0].clone();
    expected.number = 9;
    expected.name = Some(b"status".as_slice().into());
    expected.policy.instructions = include_bytes!("../stock/status.txt").as_slice().into();
    expected.policy.turns = 4;
    expected.policy.time = skein_lib::Duration::from_secs(300);
    expected.policy.reserve_time = skein_lib::Duration::from_secs(60);
    expected.policy.inspect = false;
    expected.policy.agents = false;
    expected.policy.tools = jig_domain_tasks::Tools(jig_domain_core::ToolFamilies::JIG.ask.0);
    assert_eq!(*status, expected);
    assert_eq!(status.policy.reserve_turns, 1);
    assert_eq!(status.policy.reserve_time, skein_lib::Duration::from_secs(60));
    assert!(!status.policy.inspect);
    assert!(!status.policy.modify);
    assert!(!status.policy.shell);
    assert!(!status.policy.agents);
    assert_eq!(status.policy.tools, jig_domain_tasks::Tools(jig_domain_core::ToolFamilies::JIG.ask.0));
}

#[test]
fn the_status_charters_words_are_the_requests() {
    let attention = include_str!("../../../../docs/design/domain/forge/attention.md");
    let (_, instructions) = attention.split_once("- **Its instructions,**").expect("status instructions in section 3");
    let (_, quote) = instructions.split_once("\n\n  > ").expect("start of the instructions' quote");
    let (quote, _) = quote.split_once("\n\n").expect("end of the instructions' quote");
    let words = include_str!("../stock/status.txt");
    assert_eq!(words.as_bytes(), quote.as_bytes());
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

// temper/docs/design/protocol/configuration/stock.md; temper/docs/design/domain/trial.md, 2.
#[test]
fn the_trial_charter_is_one_working_turn_and_reaches_nothing() {
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    let trial = defaults.charters.iter().find(|charter| charter.number == 10).expect("trial charter");
    let mut expected = defaults.charters[0].clone();
    expected.number = 10;
    expected.name = Some(b"trial".as_slice().into());
    expected.policy.instructions = include_bytes!("../stock/trial.txt").as_slice().into();
    expected.policy.turns = 2;
    expected.policy.time = skein_lib::Duration::from_secs(120);
    expected.policy.reserve_time = skein_lib::Duration::from_secs(60);
    expected.policy.resume = false;
    expected.policy.inspect = false;
    expected.policy.agents = false;
    expected.policy.tools = jig_domain_tasks::Tools(0);
    assert_eq!(*trial, expected);
    assert_eq!(trial.policy.reserve_turns, 1);
    assert_eq!(trial.policy.reserve_time, skein_lib::Duration::from_secs(60));
    assert!(!trial.policy.modify);
    assert!(!trial.policy.shell);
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
fn stock_numbers_each_model_for_good() {
    let mut llm = with_scripted(engine(&generated()).llm);
    // A typed caller's leftover table cannot replace the binary's catalogue.
    llm.models = Box::new([fixtures::small_model()]);
    let models = crate::stock::models(&llm);
    assert_eq!(models.len(), 9);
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
    ]) {
        assert_eq!(
            (entry.number, entry.model.provider, entry.model.name.as_ref()),
            (number, provider, name.as_bytes())
        );
        assert_eq!(entry.source, jig_domain_core::settings::ModelSource::Stock);
        assert!(entry.picker);
        assert!(!entry.withdrawn);
        assert!(!entry.estimated);
        assert_eq!(entry.model.window, 1_048_576);
        assert_eq!(entry.model.output, if number == 8 { 8192 } else { 128_000 }, "{name}");
        assert_eq!(entry.model.cached_price, cached, "{name}");
        assert_eq!(entry.model.cache_write_price, cache_write, "{name}");
        assert!(entry.description.is_none());
    }
    assert_eq!(models[7].model.name.as_ref(), b"demo");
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
            b"claude-opus-5-5" => &[(b"fast", &[], 8_000, 400, 10_000, 40_000)],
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
fn all_deployments_keep_eight_models_and_the_boxs_default_is_scripted() {
    let bare = engine(&temper_config_shell::init_document(false));
    let models = crate::stock::models(&bare.llm);
    assert_eq!(models.iter().map(|entry| entry.number).collect::<Box<[_]>>().as_ref(), [1, 2, 3, 4, 5, 6, 7, 9]);
    let mut llm = with_scripted(engine(&generated()).llm);
    llm.providers = llm.providers.into_vec().into_iter().filter(|provider| provider.number == 3).collect();
    let models = crate::stock::models(&llm);
    assert_eq!(models.len(), 9);
    assert_eq!((models[7].number, models[7].model.provider, models[7].model.name.as_ref()), (8, 3, b"demo".as_slice()));
    let defaults = crate::stock::checked(&llm, 10_660).unwrap();
    for charter in &defaults.charters {
        assert_eq!(charter.policy.model.name.as_ref(), b"demo");
        assert!(charter.rest);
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
    // The stock ceiling includes twelve charters, four procedures, six jobs and three roles.
    const STOCK_EXECUTORS: u64 = 25;
    const TOO_FEW_EXECUTORS: u64 = STOCK_EXECUTORS - 1;
    let engine = engine(&generated());
    let defaults = crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes);
    for name in [b"authority.executors".as_slice(), b"tasks.executor_kinds".as_slice()] {
        let mut limits = engine.limits;
        config::overrides::apply(&mut limits, name, STOCK_EXECUTORS).unwrap();
        assert_eq!(crate::stock::floors(&defaults, &limits), Ok(()));
        config::overrides::apply(&mut limits, name, TOO_FEW_EXECUTORS).unwrap();
        assert_eq!(
            crate::stock::floors(&defaults, &limits),
            Err(crate::stock::Floor {
                limit: name,
                configured: TOO_FEW_EXECUTORS,
                needed: STOCK_EXECUTORS,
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
        (1, b"delegating-chat".as_slice()),
        (2, b"implementer"),
        (4, b"reviewer"),
        (5, b"goal"),
        (9, b"status"),
        (10, b"trial"),
        (11, b"ask-temper"),
        (12, b"drafter"),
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
        (4, b"draft-goal", b"goal landed whole"),
        (5, b"ask-temper", b"ask"),
        (6, b"design-session", b"design session"),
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
