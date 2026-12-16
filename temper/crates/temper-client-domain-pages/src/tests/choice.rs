use super::fixtures;
use crate::pages::{
    chats::{ASKING_TEMPLATE, Chats},
    choice::{Act, Context, Draft},
};
use jig_client::{contract as c, shapes::CHAT};
use skein_lib::{List, Queue, Reader};
use temper_client_protocol_wire::v1::{self as w, Record};
const PROJECT: u32 = fixtures::PROJECT;
const SERIAL: u64 = 13;
const OUTPUTS: u32 = 16;
fn choice(model: &[u8]) -> c::LlmChoice {
    c::LlmChoice {
        later: None,
        account: Some(7),
        main: Some(c::ModelEffort { model: fixtures::acts::text(model), effort: None, speed: None }),
        subagents: Some(List::with_capacity(0)),
    }
}
fn me() -> c::Me {
    with_models(fixtures::chats::me())
}
fn with_models(mut me: c::Me) -> c::Me {
    let mut models = List::with_capacity(2);
    for name in [b"first".as_slice(), b"second"] {
        models
            .push(c::MeModel {
                new_until: None,
                number: 1,
                source: c::ModelSource::Stock,
                estimated: false,
                effort: None,
                shown: None,
                accounts: List::with_capacity(0),
                picker: true,
                prices: c::ModelPrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1000 },
                description: None,
                name: fixtures::acts::text(name),
                provider: Some(17),
                window: 1024,
                output: 128,
                efforts: List::with_capacity(0),
                speeds: List::with_capacity(0),
                speed: None,
            })
            .unwrap();
    }
    me.projects.get_mut(0).unwrap().models = models;
    me
}
fn draft() -> Draft {
    template_draft(CHAT)
}
fn template_draft(template: u32) -> Draft {
    let mut draft = Draft::default();
    draft.reset(
        Some(Context::Template {
            project: PROJECT,
            template,
            executor: c::TemplateExecutor::Charter(template),
            model_index: None,
        }),
        None,
    );
    draft
}
fn start_ask(draft: &Draft, me: &c::Me, accounts: Option<&c::Accounts>) -> Box<[c::Ask]> {
    let limits = fixtures::limits();
    let mut chats = Chats::new(1);
    chats.write(Box::from(*b"Hello"), &limits);
    let mut out = Queue::with_capacity(OUTPUTS);
    let mut serial = SERIAL;
    chats.ask_chat(Some(me), PROJECT, None, draft, accounts, &mut serial, &mut out);
    fixtures::acts::sent(&mut out)
}
fn suggest(draft: &Draft, me: &c::Me, words: &[u8]) -> Queue<crate::pages::Request> {
    let limits = fixtures::limits();
    let mut chats = Chats::new(1);
    let mut out = Queue::with_capacity(OUTPUTS);
    let mut serial = SERIAL;
    chats.write(Box::from(*b"Composer words"), &limits);
    chats.suggest(&limits, me, PROJECT, words, draft, None, &mut serial, &mut out);
    out
}
fn copy_start(out: Queue<crate::pages::Request>) -> w::StartChat {
    let requests = out.into_boxed();
    let [
        crate::pages::Request::Client(jig_client::Event::Send {
            request: jig_client::Ask::Family { scope: c::Scope::Project(PROJECT), record },
            ..
        }),
    ] = requests.as_ref()
    else {
        panic!("one copy start scoped to the project: {requests:?}");
    };
    assert_eq!(record.family, temper_client_protocol_wire::FORGE);
    let mut reader = Reader::new(&record.bytes);
    let w::Request::StartChat(start) = w::Requesting::decode(&w::CEILINGS, &mut reader).unwrap().request else {
        panic!("a copy's start is StartChat");
    };
    start
}
const SOL: &[u8] = b"gpt-6.2-sol";
const OPUS: &[u8] = b"claude-opus-5-5";
const HIGH: &[u8] = b"high";

fn high_choice(model: &[u8]) -> c::LlmChoice {
    let mut choice = choice(model);
    choice.account = None;
    choice.main.as_mut().unwrap().effort = Some(fixtures::acts::text(HIGH));
    choice
}

fn me_with_previews() -> c::Me {
    let mut me = with_models(fixtures::chats::asking_me());
    let project = me.projects.get_mut(0).expect("project");
    for (model, name) in project.models.iter_mut().zip([SOL, OPUS]) {
        model.name = fixtures::acts::text(name);
        require_effort(model);
    }
    project.defaults = List::from_boxed(Box::new([
        c::MeDefault { template: ASKING_TEMPLATE, choice: high_choice(OPUS) },
        c::MeDefault { template: CHAT, choice: high_choice(SOL) },
    ]));
    me
}

fn configure(me: &mut c::Me, number: u32, choice: Option<c::LlmChoice>) {
    for template in me.projects.get_mut(0).unwrap().templates.iter_mut() {
        if template.number == number {
            template.llm = choice;
            return;
        }
    }
    panic!("template {number} is offered");
}

fn home_start(me: c::Me, pick: Option<u32>, start: crate::pages::Act) -> Queue<crate::pages::Request> {
    use crate::{Address, pages};
    let mut page = fixtures::chats::Page::new(me, Address::Home { project: PROJECT });
    let limits = fixtures::limits();
    let env = fixtures::env(&limits);
    let mut out = Queue::uncapped();
    page.pages.enable_launchpad(&mut out);
    if let Some(index) = pick {
        let act = pages::Act::Choice(Act::Model { index, account: None });
        pages::step(&mut page.pages, &env, &page.client, pages::Event::Act { act }, &mut out);
    }
    let act = pages::Act::ChatWords { words: Box::from(*b"Hello") };
    pages::step(&mut page.pages, &env, &page.client, pages::Event::Act { act }, &mut out);
    pages::step(&mut page.pages, &env, &page.client, pages::Event::Act { act: start }, &mut out);
    out
}

fn home_ask(me: c::Me, pick: Option<u32>) -> c::NewTask {
    let asks = fixtures::acts::sent(&mut home_start(me, pick, crate::pages::Act::StartChat));
    let [c::Ask::Create { project: PROJECT, tasks }] = asks.as_ref() else { panic!("one Ask temper create") };
    let [task] = tasks.as_slice() else { panic!("one Ask temper task") };
    assert_eq!(task.executor, c::Executor::Agent { charter: ASKING_TEMPLATE });
    task.clone()
}

#[test]
fn a_home_copy_start_pins_the_preview_with_no_pick() {
    let me = preview_accounts(&[PRIMARY_ACCOUNT]);
    let start = copy_start(home_start(me, None, crate::pages::Act::StartCopyChat));
    assert_eq!(start.llm, Some(sol_start(PRIMARY_ACCOUNT)));
}

fn preview_accounts(numbers: &[u32]) -> c::Me {
    let mut me = me_with_previews();
    for model in me.projects.get_mut(0).unwrap().models.iter_mut() {
        model.accounts = List::from_boxed(Box::from(numbers));
    }
    me
}

fn account_sources(first: bool, other: bool) -> c::Accounts {
    let mut accounts = super::accounts::document(None);
    let mut first_row = accounts.accounts.get(0).unwrap().clone();
    first_row.sources = List::from_boxed(Box::new([c::AccountSource {
        name: None,
        number: PRIMARY_ACCOUNT,
        place: 1,
        kind: c::AccountKind::SignIn,
        state: c::AccountState::Granted,
        usable: first,
        expiring: false,
        attention: false,
        spent_until: None,
    }]));
    let mut other_row = first_row.clone();
    other_row.number = OTHER_ACCOUNT;
    other_row.sources.get_mut(0).unwrap().number = OTHER_ACCOUNT;
    other_row.sources.get_mut(0).unwrap().usable = other;
    // Deliberately reverse the document order; only the offer supplies priority.
    accounts.accounts = List::from_boxed(Box::new([other_row, first_row]));
    accounts
}

#[test]
fn default_account_uses_offer_order_and_current_usability() {
    for (numbers, first, other, expected) in [
        (&[PRIMARY_ACCOUNT, OTHER_ACCOUNT][..], false, true, OTHER_ACCOUNT),
        (&[PRIMARY_ACCOUNT, OTHER_ACCOUNT][..], false, false, PRIMARY_ACCOUNT),
        (&[PRIMARY_ACCOUNT, OTHER_ACCOUNT][..], true, true, PRIMARY_ACCOUNT),
        (&[PRIMARY_ACCOUNT][..], false, true, PRIMARY_ACCOUNT),
    ] {
        let me = preview_accounts(numbers);
        let model = me.projects.get(0).unwrap().models.get(0).unwrap();
        assert_eq!(crate::pages::choice::default_account(model, Some(&account_sources(first, other))), Some(expected));
    }
}

fn sol_start(account: u32) -> w::WorkLlm {
    w::WorkLlm { model: Some(SOL.into()), effort: Some(HIGH.into()), speed: None, account: Some(account) }
}

#[test]
fn copy_creation_pins_the_preview_and_selected_account() {
    let accounts = account_sources(false, true);
    let me = preview_accounts(&[PRIMARY_ACCOUNT, OTHER_ACCOUNT]);
    for (pick, expected) in [(None, OTHER_ACCOUNT), (Some(PRIMARY_ACCOUNT), PRIMARY_ACCOUNT)] {
        let mut draft = draft();
        if let Some(account) = pick {
            draft.edit(&me, Some(&accounts), Act::Model { index: 0, account: Some(account) });
        }
        assert_eq!(start_test_copy(&draft, &me, Some(&accounts)).llm, Some(sol_start(expected)));
    }
}

fn model_effort(model: &[u8], effort: Option<&[u8]>) -> c::ModelEffort {
    let effort = match effort {
        Some(effort) => Some(fixtures::acts::text(effort)),
        None => None,
    };
    c::ModelEffort { model: fixtures::acts::text(model), effort, speed: None }
}

fn subagents(model: &[u8]) -> List<c::ModelEffort> {
    List::from_boxed(Box::new([model_effort(model, None)]))
}

fn me_with_charter_fill(template: u32) -> c::Me {
    let mut me = preview_accounts(&[PRIMARY_ACCOUNT, OTHER_ACCOUNT]);
    let project = me.projects.get_mut(0).unwrap();
    let first = project.models.get_mut(0).unwrap();
    first.name = fixtures::acts::text(b"m1");
    first.speeds = List::from_boxed(Box::new([speed(b"fast", 2)]));
    project.defaults = List::from_boxed(Box::new([c::MeDefault {
        template,
        choice: c::LlmChoice {
            account: None,
            main: Some(model_effort(b"m1", Some(HIGH))),
            subagents: Some(subagents(b"m2")),
            later: Some(c::LlmLater {
                main: Some(model_effort(b"m1", Some(b"medium"))),
                subagents: Some(List::with_capacity(0)),
            }),
        },
    }]));
    me
}

fn asking_page(me: &c::Me) -> fixtures::chats::Page {
    fixtures::chats::Page::new(me.clone(), crate::Address::Ask { project: PROJECT })
}

fn ask_choice(page: &fixtures::chats::Page, me: &c::Me) -> Option<c::LlmChoice> {
    let asks = start_ask(page.pages.choice(), me, Some(&account_sources(false, true)));
    let [c::Ask::Create { project: PROJECT, tasks }] = asks.as_ref() else { panic!("one Ask temper create") };
    let [task] = tasks.as_slice() else { panic!("one Ask temper task") };
    task.llm.clone()
}

fn pinned_ask_main() -> c::LlmChoice {
    c::LlmChoice {
        account: Some(OTHER_ACCOUNT),
        main: Some(model_effort(b"m1", Some(HIGH))),
        subagents: None,
        later: None,
    }
}

#[test]
fn ask_creation_leaves_preview_members_to_the_charter() {
    let me = me_with_charter_fill(ASKING_TEMPLATE);
    let page = asking_page(&me);
    assert_eq!(ask_choice(&page, &me), Some(pinned_ask_main()));
}

fn ask_with_configured_subagents(later: Option<c::LlmLater>) -> c::Me {
    let mut me = me_with_charter_fill(ASKING_TEMPLATE);
    let named = c::LlmChoice { account: None, main: None, subagents: Some(subagents(b"m3")), later };
    configure(&mut me, ASKING_TEMPLATE, Some(named));
    me
}

#[test]
fn ask_creation_keeps_members_the_template_names() {
    let later = Some(c::LlmLater { main: Some(model_effort(b"m3", None)), subagents: None });
    let me = ask_with_configured_subagents(later.clone());
    let page = asking_page(&me);
    let expected = c::LlmChoice { subagents: Some(subagents(b"m3")), later, ..pinned_ask_main() };
    assert_eq!(ask_choice(&page, &me), Some(expected));
}

#[test]
fn a_template_without_main_previews_the_resolved_main() {
    let me = ask_with_configured_subagents(None);
    let page = asking_page(&me);
    let shown = page.pages.choice().chosen(&me).expect("resolved preview");
    assert_eq!(shown.main, Some(model_effort(b"m1", Some(HIGH))));
}

#[test]
fn ask_creation_uses_the_persons_named_members() {
    let me = ask_with_configured_subagents(None);
    let mut page = asking_page(&me);
    let chosen = c::LlmChoice {
        account: None,
        subagents: Some(subagents(b"m4")),
        later: Some(c::LlmLater { main: None, subagents: Some(List::with_capacity(0)) }),
        ..pinned_ask_main()
    };
    page.pages.choice.picked = true;
    page.pages.choice.requested = Some(chosen.clone());
    assert_eq!(ask_choice(&page, &me), Some(c::LlmChoice { account: Some(OTHER_ACCOUNT), ..chosen }));
}

#[test]
fn picker_edits_do_not_name_preview_filled_members() {
    let me = ask_with_configured_subagents(None);
    for (act, main) in [
        (Act::Model { index: 1, account: None }, model_effort(OPUS, Some(HIGH))),
        (Act::Effort { index: 0 }, model_effort(b"m1", Some(b"low"))),
        (
            Act::Speed { index: Some(0) },
            c::ModelEffort { speed: Some(fixtures::acts::text(b"fast")), ..model_effort(b"m1", Some(HIGH)) },
        ),
    ] {
        let mut page = asking_page(&me);
        page.pages.choice.edit(&me, Some(&account_sources(false, true)), act);
        let expected = c::LlmChoice { main: Some(main), subagents: Some(subagents(b"m3")), ..pinned_ask_main() };
        assert_eq!(ask_choice(&page, &me), Some(expected));
    }
}

#[test]
fn new_chat_sends_only_the_shown_main_and_account() {
    let mut me = me_with_charter_fill(CHAT);
    let shown = &mut me.projects.get_mut(0).unwrap().defaults.get_mut(0).unwrap().choice;
    shown.main.as_mut().unwrap().speed = Some(fixtures::acts::text(b"fast"));
    let page = fixtures::chats::Page::new(me.clone(), crate::Address::NewChat);
    let start = start_test_copy(page.pages.choice(), &me, Some(&account_sources(false, true)));
    assert_eq!(
        start.llm,
        Some(w::WorkLlm {
            model: Some(b"m1".as_slice().into()),
            effort: Some(HIGH.into()),
            speed: Some(b"fast".as_slice().into()),
            account: Some(OTHER_ACCOUNT),
        })
    );
}

#[test]
fn a_copy_start_without_a_model_sends_no_choice() {
    assert_eq!(start_test_copy(&draft(), &me(), None).llm, None);
}

#[test]
fn home_and_new_chat_preview_chat_while_ask_previews_ask() {
    use crate::Address;
    let me = me_with_previews();
    for (address, template, model) in [
        (Address::Home { project: PROJECT }, CHAT, SOL),
        (Address::Ask { project: PROJECT }, ASKING_TEMPLATE, OPUS),
        (Address::NewChat, CHAT, SOL),
    ] {
        let page = fixtures::chats::Page::new(me.clone(), address);
        let draft = page.pages.choice();
        assert_eq!(
            draft.context,
            Some(Context::Template {
                project: PROJECT,
                template,
                executor: c::TemplateExecutor::Charter(template),
                model_index: None,
            })
        );
        assert_eq!(draft.chosen(&me), Some(&high_choice(model)));
    }
}

#[test]
fn home_ask_without_a_pick_takes_asks_preview() {
    for (intent, expected) in
        [(None, c::LlmChoice { subagents: None, ..high_choice(OPUS) }), (Some(high_choice(OPUS)), high_choice(OPUS))]
    {
        let mut me = me_with_previews();
        configure(&mut me, CHAT, Some(high_choice(SOL)));
        configure(&mut me, ASKING_TEMPLATE, intent);
        assert_eq!(home_ask(me, None).llm, Some(expected));
    }
}

#[test]
fn home_ask_uses_a_pick_even_on_the_default_row() {
    for (index, model) in [(0, SOL), (1, OPUS)] {
        let expected = c::LlmChoice { subagents: None, ..high_choice(model) };
        assert_eq!(home_ask(me_with_previews(), Some(index)).llm, Some(expected));
    }
}

#[test]
fn a_copy_start_uses_homes_explicit_default_row_pick() {
    let me = preview_accounts(&[PRIMARY_ACCOUNT]);
    let start = copy_start(home_start(me, Some(0), crate::pages::Act::StartCopyChat));
    assert_eq!(start.llm, Some(sol_start(PRIMARY_ACCOUNT)));
}

#[test]
fn a_main_model_edit_preserves_the_remaining_choice() {
    let me = with_models(fixtures::chats::asking_me());
    let mut draft = template_draft(ASKING_TEMPLATE);
    let mut original = choice(b"first");
    original.main.as_mut().unwrap().speed = Some(fixtures::acts::text(b"fast"));
    original.subagents = Some(List::with_capacity(1));
    original.subagents.as_mut().unwrap().push(original.main.clone().unwrap()).unwrap();
    draft.reset(draft.context, Some(&original));
    draft.edit(&me, None, Act::Model { index: 1, account: None });
    original.main.as_mut().unwrap().speed = None;
    original.main.as_mut().unwrap().model = fixtures::acts::text(b"second");
    original.account = None;
    let asks = start_ask(&draft, &me, None);
    let [c::Ask::Create { tasks, .. }] = asks.as_ref() else { panic!("create") };
    assert_eq!(tasks.get(0).unwrap().llm, Some(original));
}
fn me_requiring_effort() -> c::Me {
    let mut me = me();
    require_effort(me.projects.get_mut(0).unwrap().models.get_mut(0).unwrap());
    me
}
fn require_effort(model: &mut c::MeModel) {
    model.efforts = List::from_boxed(Box::new([fixtures::acts::text(b"low"), fixtures::acts::text(b"high")]));
    model.effort = Some(fixtures::acts::text(b"high"));
}
fn effort_draft() -> (c::Me, Draft) {
    let me = me_requiring_effort();
    let mut draft = draft();
    draft.edit(&me, None, Act::Model { index: 0, account: None });
    (me, draft)
}
fn amended(mut draft: Draft, task: &c::Task) -> Queue<crate::pages::Request> {
    draft.edit(&me(), None, Act::Model { index: 1, account: None });
    let mut out = Queue::with_capacity(OUTPUTS);
    let mut serial = SERIAL;
    draft.amend(&me(), task, &mut serial, &mut out);
    out
}
#[test]
fn a_missing_required_effort_prevents_start() {
    let (me, mut draft) = effort_draft();
    draft.requested.as_mut().unwrap().main.as_mut().unwrap().effort = None;
    assert!(suggest(&draft, &me, b"Hello").is_empty());
}
#[test]
fn a_model_press_sets_its_effort_and_starts_at_once() {
    let me = me_requiring_effort();
    for original in [None, Some(choice(b"second"))] {
        let mut draft = draft();
        draft.reset(draft.context, original.as_ref());
        draft.edit(&me, None, Act::Model { index: 0, account: None });
        assert!(draft.valid(&me));
        let start = copy_start(suggest(&draft, &me, b"Hello"));
        assert_eq!(start.llm.unwrap().effort.as_deref(), Some(b"high".as_slice()));
    }
}

#[test]
fn a_project_change_discards_the_previous_choice() {
    let mut draft = draft();
    draft.edit(&me(), None, Act::Model { index: 1, account: None });
    draft.reset(
        Some(Context::Template {
            project: PROJECT + 1,
            template: CHAT,
            executor: c::TemplateExecutor::Charter(1),
            model_index: None,
        }),
        None,
    );
    assert_eq!(draft.requested, None);
}
#[test]
fn a_template_change_replaces_its_previous_default() {
    let mut draft = draft();
    draft.edit(&me(), None, Act::Model { index: 1, account: None });
    let original = choice(b"first");
    draft.reset(draft.context, Some(&original));
    assert_eq!(draft.requested, Some(original));
}
#[test]
fn an_amendment_names_the_shown_spec_revision() {
    let mut draft = draft();
    let task = fixtures::chat::task();
    let revision = c::Revision { value: task.spec_revision.value + 1 };
    draft.reset(
        Some(Context::Task { project: PROJECT, task: task.chip.task, template: CHAT, revision, model_index: None }),
        None,
    );
    let mut task = task;
    task.acts = fixtures::acts::offered(c::ActKind::Amend, c::Admission::Allowed);
    let mut out = amended(draft, &task);
    let asks = fixtures::acts::sent(&mut out);
    let [c::Ask::Amend { revision: shown, .. }] = asks.as_ref() else { panic!("amend") };
    assert_eq!(*shown, Some(revision));
}
#[test]
fn a_refused_amendment_sends_nothing() {
    let mut draft = draft();
    let mut task = fixtures::chat::task();
    task.acts = fixtures::acts::offered(c::ActKind::Amend, c::Admission::Refused(c::Refusal::NotOffered));
    draft.reset(
        Some(Context::Task {
            project: PROJECT,
            task: task.chip.task,
            template: CHAT,
            revision: task.spec_revision,
            model_index: None,
        }),
        None,
    );
    assert!(amended(draft, &task).is_empty());
}

#[test]
fn an_absent_amendment_offer_sends_nothing() {
    let mut draft = draft();
    let task = fixtures::chat::task();
    draft.reset(
        Some(Context::Task {
            project: PROJECT,
            task: task.chip.task,
            template: CHAT,
            revision: task.spec_revision,
            model_index: None,
        }),
        None,
    );
    assert!(amended(draft, &task).is_empty());
}

#[test]
fn a_suggested_request_carries_the_drafted_model() {
    let me = me();
    let mut draft = draft();
    draft.edit(&me, None, Act::Model { index: 1, account: None });
    let start = copy_start(suggest(&draft, &me, b"Suggested"));
    assert_eq!(
        start,
        w::StartChat {
            project: PROJECT,
            words: b"Suggested".as_slice().into(),
            budget: Some(w::WorkBudget::AsAllowed(w::WorkBudgetAllowed { cap: None })),
            deadline: None,
            llm: Some(w::WorkLlm {
                model: Some(b"second".as_slice().into()),
                effort: None,
                speed: None,
                account: None
            }),
            after: List::with_capacity(0),
        }
    );
}

#[test]
fn ask_temper_pins_its_preview_to_the_default_account() {
    let me = preview_accounts(&[PRIMARY_ACCOUNT, OTHER_ACCOUNT]);
    let draft = template_draft(ASKING_TEMPLATE);
    let asks = start_ask(&draft, &me, Some(&account_sources(false, true)));
    let [c::Ask::Create { tasks, .. }] = asks.as_ref() else { panic!("create") };
    let expected = c::LlmChoice { account: Some(OTHER_ACCOUNT), subagents: None, ..high_choice(OPUS) };
    assert_eq!(tasks.get(0).unwrap().llm, Some(expected));
}

#[test]
fn the_selected_duplicate_models_effort_reaches_the_request() {
    let mut me = me();
    let mut models = List::with_capacity(2);
    for (provider, effort) in [(17, b"first-effort".as_slice()), (18, b"second-effort".as_slice())] {
        let mut efforts = List::with_capacity(1);
        efforts.push(fixtures::acts::text(effort)).unwrap();
        models
            .push(c::MeModel {
                new_until: None,
                number: 1,
                source: c::ModelSource::Stock,
                estimated: false,
                effort: efforts.get(0).cloned(),
                shown: None,
                accounts: List::with_capacity(0),
                picker: true,
                prices: c::ModelPrices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1000 },
                description: None,
                name: fixtures::acts::text(b"shared"),
                provider: Some(provider),
                window: 1024,
                output: 128,
                efforts,
                speeds: List::with_capacity(0),
                speed: None,
            })
            .unwrap();
    }
    me.projects.get_mut(0).unwrap().models = models;
    let mut draft = draft();
    draft.edit(&me, None, Act::Model { index: 1, account: None });
    draft.edit(&me, None, Act::Effort { index: 0 });
    let start = copy_start(suggest(&draft, &me, b"Hello"));
    assert_eq!(start.llm.unwrap().effort.as_deref(), Some(b"second-effort".as_slice()));
}

#[test]
fn a_templates_unoffered_choice_still_starts() {
    let mut draft = template_draft(ASKING_TEMPLATE);
    let original = choice(b"unoffered");
    let mut me = with_models(fixtures::chats::asking_me());
    configure(&mut me, ASKING_TEMPLATE, Some(original.clone()));
    draft.reset(draft.context, Some(&original));
    let asks = start_ask(&draft, &me, None);
    let [c::Ask::Create { tasks, .. }] = asks.as_ref() else { panic!("create") };
    assert_eq!(tasks.get(0).unwrap().llm, Some(original));
}

#[test]
fn a_tasks_unoffered_choice_stays_valid() {
    let mut draft = draft();
    let task = fixtures::chat::task();
    draft.reset(
        Some(Context::Task {
            project: PROJECT,
            task: task.chip.task,
            template: CHAT,
            revision: task.spec_revision,
            model_index: None,
        }),
        Some(&choice(b"unoffered")),
    );
    assert!(draft.valid(&me()));
}

fn preview(me: &mut c::Me, model: &[u8], effort: Option<&[u8]>) {
    let mut chosen = choice(model);
    chosen.account = None;
    chosen.main.as_mut().unwrap().effort = match effort {
        Some(effort) => Some(fixtures::acts::text(effort)),
        None => None,
    };
    me.projects.get_mut(0).unwrap().defaults =
        List::from_boxed(Box::new([c::MeDefault { template: CHAT, choice: chosen }]));
}
fn task_page() -> (crate::pages::Pages, jig_client::Client, c::Task) {
    task_page_with_me(me())
}
fn task_page_with_me(me: c::Me) -> (crate::pages::Pages, jig_client::Client, c::Task) {
    let mut task = fixtures::chat::task();
    task.llm = Some(choice(b"first"));
    task_page_with_task(me, task)
}
fn task_page_with_task(me: c::Me, mut task: c::Task) -> (crate::pages::Pages, jig_client::Client, c::Task) {
    let mut f = fixtures::chat::opened();
    task.acts = fixtures::acts::offered(c::ActKind::Amend, c::Admission::Allowed);
    fixtures::chat::deliver(&mut f.client, f.watch, task.clone());
    f.client.step_unlinked(
        skein_lib::Time::ZERO,
        skein_lib::Wall::EPOCH,
        jig_client::Event::Watch {
            handle: crate::pages::me_handle(),
            subject: jig_client::Watchable::Jig(c::Subject::Me),
        },
        &mut Queue::uncapped(),
    );
    f.client.step_unlinked(
        skein_lib::Time::ZERO,
        skein_lib::Wall::EPOCH,
        jig_client::Event::Up {
            up: jig_client::Up::Watched { watch: f.me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) },
        },
        &mut Queue::uncapped(),
    );
    let mut pages = crate::pages::Pages::new();
    crate::pages::step(
        &mut pages,
        &fixtures::env(&fixtures::limits()),
        &f.client,
        crate::pages::Event::Went { address: crate::Address::Chat { task: task.chip.task } },
        &mut Queue::uncapped(),
    );
    f.client.step_unlinked(
        skein_lib::Time::ZERO,
        skein_lib::Wall::EPOCH,
        jig_client::Event::Watch {
            handle: pages.chat().unwrap().document,
            subject: jig_client::Watchable::Jig(c::Subject::Task { task: task.chip.task }),
        },
        &mut Queue::uncapped(),
    );
    crate::pages::choice::refresh(&mut pages, &f.client);
    (pages, f.client, task)
}
fn press(
    pages: &mut crate::pages::Pages,
    client: &jig_client::Client,
    index: u32,
    out: &mut Queue<crate::pages::Request>,
) {
    crate::pages::choice::act(pages, client, Act::Model { index, account: None }, out);
}
#[test]
fn one_press_on_a_task_sends_one_amendment() {
    let (mut pages, client, task) = task_page();
    let mut out = Queue::uncapped();
    press(&mut pages, &client, 1, &mut out);
    let asks = fixtures::acts::sent(&mut out);
    let [c::Ask::Amend { task: number, change, .. }] = asks.as_ref() else { panic!("one amendment: {asks:?}") };
    assert_eq!(*number, task.chip.task);
    assert_eq!(change.llm.as_ref().unwrap().main.as_ref().unwrap().model.bytes(), b"second");
}
const PRIMARY_ACCOUNT: u32 = 1;
const OTHER_ACCOUNT: u32 = 3;
const OTHER_PROVIDER_ACCOUNT: u32 = 2;
const OTHER_PROVIDER_ROW: u32 = 1;
const SAME_PROVIDER_ROW: u32 = 2;

fn chat_model_page(
    kept: Option<u32>,
    llm: Option<c::LlmChoice>,
    ran: bool,
) -> (crate::pages::Pages, jig_client::Client) {
    let mut me = me();
    preview(&mut me, b"first", None);
    let models = &mut me.projects.get_mut(0).unwrap().models;
    let mut first = models.get(0).unwrap().clone();
    first.accounts = List::from_boxed(Box::new([PRIMARY_ACCOUNT, OTHER_ACCOUNT]));
    let mut other = first.clone();
    other.provider = Some(18);
    other.name = fixtures::acts::text(b"other-provider");
    other.accounts = List::from_boxed(Box::new([OTHER_PROVIDER_ACCOUNT]));
    let mut second = first.clone();
    second.name = fixtures::acts::text(b"second");
    *models = List::from_boxed(Box::new([first, other, second]));
    let mut task = fixtures::chat::task();
    fixtures::chat::phase(&mut task, c::ChipPhase::Active(c::RunStage::Idle));
    task.kept_account = kept;
    task.llm = llm;
    let (mut pages, client, task) = task_page_with_task(me, task);
    if ran {
        let handle = pages.chat().unwrap().activity;
        let page = c::ActivityPage {
            cut: false,
            rows: List::from_boxed(Box::new([c::DecodedActivityLine {
                source: Box::new(c::ActivityLine {
                    task: task.chip.task,
                    position: task.activity,
                    at: skein_lib::Wall::EPOCH,
                    line: c::Activity::RunBegan {
                        attempt: fixtures::chat::ATTEMPT,
                        why: c::RunWhy::Made,
                        resumed: false,
                        fresh: None,
                    },
                }),
                decoded: None,
            }])),
            before: None,
            after: None,
        };
        crate::pages::step(
            &mut pages,
            &fixtures::env(&fixtures::limits()),
            &client,
            crate::pages::Event::Told {
                told: jig_client::Told::Page {
                    handle,
                    page: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page)))),
                },
            },
            &mut Queue::uncapped(),
        );
    }
    (pages, client)
}

fn chat_choice(account: Option<u32>) -> c::LlmChoice {
    c::LlmChoice { account, ..choice(b"first") }
}

#[test]
fn presses_outside_a_started_chats_rows_do_nothing() {
    for (kept, preferred, ran, index, account) in [
        (Some(PRIMARY_ACCOUNT), Some(OTHER_ACCOUNT), false, OTHER_PROVIDER_ROW, Some(OTHER_PROVIDER_ACCOUNT)),
        (Some(PRIMARY_ACCOUNT), Some(OTHER_ACCOUNT), false, SAME_PROVIDER_ROW, Some(OTHER_ACCOUNT)),
        (Some(PRIMARY_ACCOUNT), Some(OTHER_ACCOUNT), false, SAME_PROVIDER_ROW, None),
        (None, Some(PRIMARY_ACCOUNT), true, OTHER_PROVIDER_ROW, Some(OTHER_PROVIDER_ACCOUNT)),
        (None, Some(PRIMARY_ACCOUNT), true, SAME_PROVIDER_ROW, Some(OTHER_ACCOUNT)),
        (None, None, true, OTHER_PROVIDER_ROW, Some(OTHER_PROVIDER_ACCOUNT)),
    ] {
        let llm = chat_choice(preferred);
        let (mut pages, client) = chat_model_page(kept, Some(llm.clone()), ran);
        let mut out = Queue::uncapped();
        crate::pages::choice::act(&mut pages, &client, Act::Model { index, account }, &mut out);
        assert_eq!((out.is_empty(), pages.choice.requested), (true, Some(llm)), "{index} on {account:?}");
    }
}

#[test]
fn allowed_chat_rows_amend_by_their_original_index() {
    for (kept, llm, ran, index, account, model) in [
        (
            Some(PRIMARY_ACCOUNT),
            Some(chat_choice(Some(OTHER_ACCOUNT))),
            false,
            SAME_PROVIDER_ROW,
            PRIMARY_ACCOUNT,
            b"second".as_slice(),
        ),
        (Some(PRIMARY_ACCOUNT), None, false, SAME_PROVIDER_ROW, PRIMARY_ACCOUNT, b"second"),
        (None, Some(chat_choice(Some(PRIMARY_ACCOUNT))), true, SAME_PROVIDER_ROW, PRIMARY_ACCOUNT, b"second"),
        (None, Some(chat_choice(None)), true, SAME_PROVIDER_ROW, OTHER_ACCOUNT, b"second"),
        (None, None, true, OTHER_PROVIDER_ROW, OTHER_PROVIDER_ACCOUNT, b"other-provider"),
        (
            None,
            Some(chat_choice(Some(PRIMARY_ACCOUNT))),
            false,
            OTHER_PROVIDER_ROW,
            OTHER_PROVIDER_ACCOUNT,
            b"other-provider",
        ),
        (None, Some(chat_choice(Some(PRIMARY_ACCOUNT))), false, SAME_PROVIDER_ROW, OTHER_ACCOUNT, b"second"),
        (None, Some(chat_choice(Some(OTHER_ACCOUNT))), false, 0, PRIMARY_ACCOUNT, b"first"),
    ] {
        let (mut pages, client) = chat_model_page(kept, llm, ran);
        let mut out = Queue::uncapped();
        crate::pages::choice::act(&mut pages, &client, Act::Model { index, account: Some(account) }, &mut out);
        let asks = fixtures::acts::sent(&mut out);
        let [c::Ask::Amend { change, .. }] = asks.as_ref() else { panic!("one amendment: {asks:?}") };
        let llm = change.llm.as_ref().unwrap();
        assert_eq!((llm.main.as_ref().unwrap().model.bytes(), llm.account), (model, Some(account)));
    }
}

#[test]
fn dismissing_the_effort_menu_keeps_the_models_default() {
    use crate::pages::{self, terminal};
    const SECOND_MODEL_ROW: u32 = 1;
    let mut me = me();
    require_effort(me.projects.get_mut(0).unwrap().models.get_mut(SECOND_MODEL_ROW).unwrap());
    let env = fixtures::env(&fixtures::limits());
    for close in [
        pages::Act::Terminal(terminal::Act::Dismiss),
        pages::Act::MessageWords { words: b"next words".as_slice().into() },
    ] {
        let (mut pages, client, task) = task_page_with_me(me.clone());
        for act in [
            terminal::Act::Run { command: terminal::Command::Model },
            terminal::Act::ChooseModel { index: SECOND_MODEL_ROW, account: None },
        ] {
            pages::step(
                &mut pages,
                &env,
                &client,
                pages::Event::Act { act: pages::Act::Terminal(act) },
                &mut Queue::uncapped(),
            );
        }
        let mut out = Queue::uncapped();
        pages::step(&mut pages, &env, &client, pages::Event::Act { act: close }, &mut out);
        let asks = fixtures::acts::sent(&mut out);
        let [c::Ask::Amend { task: number, change, .. }] = asks.as_ref() else { panic!("one amendment: {asks:?}") };
        let main = change.llm.as_ref().unwrap().main.as_ref().unwrap();
        assert_eq!(
            (*number, main.model.bytes(), main.effort.as_ref().unwrap().bytes()),
            (task.chip.task, b"second".as_slice(), HIGH)
        );
        assert_eq!(pages.listing(), None);
    }
}

#[test]
fn a_model_then_an_effort_press_send_one_amendment_each() {
    let mut me = me();
    require_effort(me.projects.get_mut(0).unwrap().models.get_mut(1).unwrap());
    let (mut pages, client, task) = task_page_with_me(me);
    let mut out = Queue::uncapped();
    let env = fixtures::env(&fixtures::limits());
    let task = task.chip.task;
    for (edit, effort) in
        [(Act::Model { index: 1, account: None }, b"high".as_slice()), (Act::Effort { index: 0 }, b"low")]
    {
        crate::pages::step(
            &mut pages,
            &env,
            &client,
            crate::pages::Event::Act { act: crate::pages::Act::Choice(edit) },
            &mut out,
        );
        let Some(crate::pages::Request::Client(jig_client::Event::Send {
            key,
            request: jig_client::Ask::Jig(ask),
            ..
        })) = out.pop()
        else {
            panic!("the press sends an amendment");
        };
        assert!(out.is_empty(), "exactly one amendment per press");
        let c::Ask::Amend { task: number, change, .. } = *ask else { panic!("amendment: {ask:?}") };
        assert_eq!(number, task);
        let amended = change.llm.expect("amended model choice");
        assert_eq!(amended.main.as_ref().unwrap().model.bytes(), b"second");
        assert_eq!(amended.main.as_ref().unwrap().effort.as_ref().expect("amended effort").bytes(), effort);

        let outcome = jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
            c::DocumentOutcome::Amended { task },
        ))));
        crate::pages::step(
            &mut pages,
            &env,
            &client,
            crate::pages::Event::Told { told: jig_client::Told::Answered { key, outcome: outcome.clone() } },
            &mut out,
        );
        assert_eq!(pages.choice.pending, None);
        assert_eq!(pages.choice.outcome, Some(outcome));
        assert_eq!(pages.choice.requested, Some(amended));
        assert!(out.is_empty(), "applying the answer sends nothing");
    }
}
#[test]
fn the_same_press_sends_nothing() {
    let (mut pages, client, _) = task_page();
    // The task already has this model with no preferred account.
    pages.choice.original.as_mut().unwrap().account = None;
    pages.choice.requested = pages.choice.original.clone();
    let mut out = Queue::uncapped();
    press(&mut pages, &client, 0, &mut out);
    assert!(out.is_empty());
}
#[test]
fn the_default_row_goes_back_to_no_choice() {
    let mut me = me();
    preview(&mut me, b"first", None);
    let mut draft = draft();
    draft.edit(&me, None, Act::Model { index: 1, account: None });
    draft.edit(&me, None, Act::Model { index: 0, account: None });
    assert_eq!(draft.requested, None);
    assert_eq!(selected_index(&draft), None);
}
#[test]
fn effort_with_no_request_starts_from_the_default() {
    let mut me = me_requiring_effort();
    preview(&mut me, b"first", Some(b"high"));
    let speed = fixtures::acts::text(b"fast");
    me.projects.get_mut(0).unwrap().defaults.get_mut(0).unwrap().choice.main.as_mut().unwrap().speed =
        Some(speed.clone());
    let mut draft = draft();
    draft.edit(&me, None, Act::Effort { index: 0 });
    let main = draft.requested.unwrap().main.unwrap();
    assert_eq!(main.effort.unwrap().bytes(), b"low");
    assert_eq!(main.speed, Some(speed));
}
fn answer_choice(answer: c::Answer) -> Draft {
    let (mut pages, client, _) = task_page();
    press(&mut pages, &client, 1, &mut Queue::uncapped());
    let key = pages.choice.pending.unwrap();
    pages.choice.told(&jig_client::Told::Answered {
        key,
        outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(answer)),
    });
    pages.choice
}
#[test]
fn a_refusal_returns_the_chats_own_choice() {
    let draft = answer_choice(c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None });
    assert_eq!(draft.requested, draft.original);
    assert_eq!(selected_index(&draft), None);
    assert!(draft.outcome.is_some());
}
#[test]
fn a_proposal_returns_the_chats_own_choice() {
    let draft =
        answer_choice(c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Proposed { proposal: 1, to: 1 })));
    assert_eq!(draft.requested, draft.original);
    assert_eq!(selected_index(&draft), None);
}
#[test]
fn a_second_press_while_changing_does_nothing() {
    let (mut pages, client, _) = task_page();
    press(&mut pages, &client, 1, &mut Queue::uncapped());
    let mut out = Queue::uncapped();
    press(&mut pages, &client, 0, &mut out);
    assert!(out.is_empty());
    assert_eq!(pages.choice.requested.as_ref().unwrap().main.as_ref().unwrap().model.bytes(), b"second");
}
#[test]
fn the_menu_holds_across_a_revision() {
    let (mut pages, _, mut task) = task_page();
    pages.choice.edit(&me(), None, Act::All);
    pages.choice.edit(&me(), None, Act::Find { words: Box::from(b"FIRST".as_slice()) });
    task.spec_revision.value += 1;
    pages.choice.reset(
        Some(Context::Task {
            project: PROJECT,
            task: task.chip.task,
            template: CHAT,
            revision: task.spec_revision,
            model_index: None,
        }),
        task.llm.as_ref(),
    );
    assert!(pages.choice.all);
    assert_eq!(pages.choice.find.as_ref(), b"FIRST");
}

fn selected_index(draft: &Draft) -> Option<u8> {
    match draft.context {
        Some(Context::Template { model_index, .. } | Context::Task { model_index, .. }) => model_index,
        None => None,
    }
}
fn speed(name: &[u8], output_price: u64) -> c::SettingSpeed {
    c::SettingSpeed {
        name: fixtures::acts::text(name),
        also: List::with_capacity(0),
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price,
    }
}
/// "first" declares fast and ultrafast, "second" fast alone, "third" none.
fn me_with_speeds() -> c::Me {
    let mut me = me();
    let project = me.projects.get_mut(0).unwrap();
    let mut first = project.models.get(0).unwrap().clone();
    first.speeds = List::from_boxed(Box::new([speed(b"fast", 2), speed(b"ultrafast", 6)]));
    let mut second = project.models.get(1).unwrap().clone();
    second.speeds = List::from_boxed(Box::new([speed(b"fast", 2)]));
    let mut third = project.models.get(1).unwrap().clone();
    third.name = fixtures::acts::text(b"third");
    project.models = List::from_boxed(Box::new([first, second, third]));
    me
}
#[test]
fn a_speed_press_on_a_task_sends_one_amendment() {
    for (index, named) in [(Some(0), b"fast".as_slice()), (None, b"standard")] {
        let (mut pages, client, task) = task_page_with_me(me_with_speeds());
        let mut out = Queue::uncapped();
        crate::pages::choice::act(&mut pages, &client, Act::Speed { index }, &mut out);
        let asks = fixtures::acts::sent(&mut out);
        let [c::Ask::Amend { task: number, change, .. }] = asks.as_ref() else { panic!("one amendment: {asks:?}") };
        assert_eq!(*number, task.chip.task);
        let mut expected = task.llm.clone().unwrap();
        expected.main.as_mut().unwrap().speed = Some(fixtures::acts::text(named));
        assert_eq!(change.llm, Some(expected), "the model and effort stay, the speed is {named:?}");
    }
}
#[test]
fn a_speed_on_the_launchpad_is_the_drafts_and_its_chats_take_it() {
    let mut me = me_with_speeds();
    preview(&mut me, b"first", None);
    let mut page = fixtures::chats::Page::new(me.clone(), crate::Address::NewChat);
    let mut out = Queue::uncapped();
    crate::pages::choice::act(&mut page.pages, &page.client, Act::Speed { index: Some(1) }, &mut out);
    assert!(out.is_empty(), "the launchpad's choice sends nothing");
    let draft = page.pages.choice();
    let ultrafast = Some(fixtures::acts::text(b"ultrafast"));
    assert!(draft.picked);
    assert_eq!(draft.requested.as_ref().unwrap().main.as_ref().unwrap().speed, ultrafast);

    let suggested = copy_start(suggest(draft, &me, b"Hello"));
    assert_eq!(suggested.llm.unwrap().speed.as_deref(), Some(b"ultrafast".as_slice()));

    let composed = start_test_copy(draft, &me, None);
    assert_eq!(composed.llm.unwrap().speed.as_deref(), Some(b"ultrafast".as_slice()));
}

fn start_test_copy(draft: &Draft, me: &c::Me, accounts: Option<&c::Accounts>) -> w::StartChat {
    let limits = fixtures::limits();
    let mut chats = Chats::new(1);
    chats.write(Box::from(*b"Hello"), &limits);
    let mut out = Queue::with_capacity(OUTPUTS);
    let mut serial = SERIAL;
    chats.start_copy(&limits, me, PROJECT, draft, accounts, &mut serial, &mut out);
    copy_start(out)
}

#[test]
fn a_model_press_keeps_a_speed_only_where_the_model_declares_it() {
    let me = me_with_speeds();
    for (named, index, kept) in [
        (b"ultrafast".as_slice(), 1, None),
        (b"fast", 1, Some(b"fast".as_slice())),
        (b"standard", 1, Some(b"standard".as_slice())),
        (b"standard", 2, None),
    ] {
        let mut original = choice(b"first");
        original.main.as_mut().unwrap().speed = Some(fixtures::acts::text(named));
        let mut draft = draft();
        draft.reset(draft.context, Some(&original));
        draft.edit(&me, None, Act::Model { index, account: None });
        let main = draft.requested.as_ref().unwrap().main.as_ref().unwrap();
        let pressed = me.projects.get(0).unwrap().models.get(index).unwrap();
        assert_eq!(main.model, pressed.name);
        let speed = match &main.speed {
            Some(speed) => Some(speed.bytes()),
            None => None,
        };
        assert_eq!(speed, kept, "{named:?} on {:?}", pressed.name);
        assert!(draft.valid(&me));
    }
}
#[test]
fn find_admits_its_bound_and_refuses_one_more_byte() {
    let me = me();
    for (size, expected) in [(crate::pages::choice::FIND, true), (crate::pages::choice::FIND + 1, false)] {
        let mut draft = draft();
        let words = skein_lib::bytes::zeroed(usize::try_from(size).unwrap());
        draft.edit(&me, None, Act::Find { words: words.clone() });
        assert_eq!(draft.find == words, expected);
    }
}
