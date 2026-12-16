//! The chat at the engine's party and worker boundaries.
use super::*;
use jig_domain_contract::{
    ops::{Act, Actor, MessageKind, Op},
    requests::ApplicationScope,
};
use jig_domain_core::test_access;
use temper_engine_domain_forge_change as change;
use temper_protocol_worker_wire::v1 as wire;

#[path = "copies/attention.rs"]
mod attention;
#[path = "copies/branches.rs"]
mod branches;
#[path = "copies/chats.rs"]
mod chats;
#[path = "copies/delegate.rs"]
pub(crate) mod delegate;
pub(crate) use delegate::hearing::accepted_goal;
#[path = "copies/ending.rs"]
mod ending;
#[path = "copies/exits.rs"]
mod exits;
#[path = "copies/findings.rs"]
mod findings;
#[path = "copies/handed.rs"]
pub(crate) mod handed;
#[path = "copies/holdings.rs"]
mod holdings;
#[path = "copies/land_first.rs"]
mod land_first;
#[path = "copies/landing_repair.rs"]
mod landing_repair;
#[path = "copies/sent_files.rs"]
pub(crate) mod sent_files;

#[path = "copies/milestone.rs"]
mod milestone;

#[path = "copies/multiple.rs"]
mod multiple;
pub(crate) use multiple::seeded_multiple_exits;

#[path = "copies/preparation.rs"]
mod preparation;
#[path = "copies/steering.rs"]
pub(crate) mod steering;
#[path = "copies/watch.rs"]
mod watch;
#[path = "copies/ways.rs"]
mod way_views;

const CHANNEL: Token = Token::new(7);
const REPO_PATH: &[u8] = b"org/repo";

fn stock_bounds() -> jig_domain_link::Bounds {
    let model = stock::box_model();
    let mut bounds = jig_test_profile::fixtures::bounds();
    bounds.turns = 800;
    bounds.time = skein_lib::Duration::from_secs(28_800);
    bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    bounds
}

pub(in crate::forge_routes) fn host_stock(world: &mut World) {
    world.send(protocol::hello_with(CHANNEL, 0, 2, stock_bounds(), Box::new([])));
}

fn copy(world: &World, task: u64) -> &forge_top::CopyRecord {
    let Some(Record::Forge { row }) = world.store.rows.get(&engine::Key::Forge(forge_top::Key::Copy(task))) else {
        panic!("copy {task} not kept")
    };
    let forge_top::Stored::Copy(copy) = row.as_ref() else { panic!("copy row") };
    copy
}

pub(crate) fn offer_for_test(world: &mut World, run: &engine::Assignment, way: &[u8], words: &[u8]) -> u32 {
    let number = copy(world, run.task).next_offer;
    multiple::deliver_exit_with_body(world, run, way, b"The requested work", words);
    number
}

pub(crate) fn first_turn(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    let forge_rows: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Forge { row }
                if matches!(row.as_ref(), forge_top::Stored::Copy(_) | forge_top::Stored::Hold(_)) =>
            {
                Some(row)
            }
            _ => None,
        })
        .collect();
    panic!(
        "chat did not start: {:?}, writes={:?}, copy and holds={forge_rows:?}",
        live_task(world, task).phase,
        world.writes
    )
}

pub(super) fn say(world: &mut World, task: u64, key: u8) -> engine::Assignment {
    let run = assigned_chat(
        world,
        key,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Message { task, words: b"Go on".as_slice().into(), kind: MessageKind::Words },
        ),
    );
    assert_eq!(run.task, task);
    run
}

pub(in crate::forge_routes) fn reply(world: &mut World, run: &engine::Assignment, parts: engine::Parts) {
    park_after_reply(world, run, b"Here is the work", tasks::End::Parked, parts);
}

fn park_after_reply(world: &mut World, run: &engine::Assignment, words: &[u8], end: tasks::End, parts: engine::Parts) {
    send_reply(world, run, words, end, parts);
    for _ in 0..BOUND {
        world.tick();
        if live_task(world, run.task).phase == tasks::Phase::Active(tasks::Active::Idle) {
            return;
        }
    }
    panic!(
        "holder did not park: {:?}",
        test_access::core(world.root.test_engine()).tasks.task(run.task).map(|row| &row.phase)
    );
}

fn send_reply(world: &mut World, run: &engine::Assignment, words: &[u8], end: tasks::End, parts: engine::Parts) {
    let read = run.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, 0, read, words));
    let mut event = world.protocol.answer(CHANNEL, run.task, run.attempt, 0, end, parts);
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = 1;
    answer.read = read.map(Token::new);
    world.send(event);
}

fn saved(world: &mut World, run: &engine::Assignment, branch: &[u8], text: &[u8]) -> u64 {
    let commit = world.run_push_edit(run, branch, b"chat.txt", text, 1);
    keep_saved(world, run, commit);
    commit
}

fn keep_saved(world: &mut World, run: &engine::Assignment, commit: u64) {
    let tag = run.workspace.repositories[0].tag;
    let commit_id = translate::commit(commit);
    let saved = wire::Saved {
        documents: None,
        repositories: skein_lib::List::from_boxed(Box::new([wire::SavedRepository {
            tag,
            from_saved: false,
            landing: wire::Landing::Landed(wire::Commit { commit: commit_id }),
        }])),
        unhanded: skein_lib::List::with_capacity(0),
        unhanded_more: 0,
    };
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed { tag, commit: commit_id, checked: false }])),
        replayed: skein_lib::List::uncapped(),
    };
    reply(world, run, temper_engine_service_vocabulary::translate::parts(Some(left), Some(saved), None));
    for _ in 0..BOUND {
        if copy(world, run.task).copy_head == commit_id {
            break;
        }
        world.tick();
    }
    assert_eq!(copy(world, run.task).copy_head, commit_id);
    assert!(matches!(copy(world, run.task).saved, Some(forge_top::CopySave {
        outcome: forge_top::CopyLanding::Landed { commit }, ..
    }) if commit == commit_id));
}

fn deliver_saved(world: &mut World, run: &engine::Assignment, commit: u64) -> wire::Landing {
    deliver(world, run, commit, wire::FinishHook::Same)
}

fn deliver(world: &mut World, run: &engine::Assignment, commit: u64, finish: wire::FinishHook) -> wire::Landing {
    deliver_as(world, run, commit, offer_facts(finish, Some(b"land"), None))
}

const DELIVERY_TITLE: &[u8] = b"The chat's edit";

fn offer_facts(finish: wire::FinishHook, way: Option<&[u8]>, hook: Option<&[u8]>) -> wire::OfferFacts {
    wire::OfferFacts {
        wake: false,
        goals: wire::DeliveryGoals::NotRead,
        way: way.map(Box::from),
        hook: hook.map(Box::from),
        title: DELIVERY_TITLE.into(),
        body: b"Checked changes".as_slice().into(),
        finish,
    }
}

fn ask_offer(
    world: &mut World,
    run: &engine::Assignment,
    commit: u64,
    facts: wire::OfferFacts,
) -> Option<wire::Answer> {
    let item = &run.workspace.repositories[0];
    let branch = item.copy.as_ref().expect("copy checkout").offer.as_ref();
    let expected = world.fake.branch(REPO_PATH, branch).expect("existing offer ref");
    world.ask_admission(
        (CHANNEL, run.task, run.attempt),
        wire::Admit {
            merge_base: None,
            finish_hook: false,
            documents_parent: None,
            claims: None,
            documents: None,
            tag: item.tag,
            branch: branch.into(),
            expected: Some(translate::commit(expected)),
            commit: translate::commit(commit),
            offer: Some(facts),
            rewind: false,
        },
    )
}

fn deliver_as(world: &mut World, run: &engine::Assignment, commit: u64, facts: wire::OfferFacts) -> wire::Landing {
    let offer = admit_delivery(world, run, commit, facts);
    if offer.standing {
        reply(world, run, engine::Parts::none());
        return wire::Landing::Unchanged;
    }
    push_admitted_offer(world, run, commit, offer.number);
    wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
}

fn admit_delivery(world: &mut World, run: &engine::Assignment, commit: u64, facts: wire::OfferFacts) -> wire::Offered {
    let item = &run.workspace.repositories[0];
    let copy_branch = item.push.as_deref().expect("copy destination");
    if world.fake.branch(REPO_PATH, copy_branch) != Some(commit) {
        world.run_push(run, copy_branch, commit, 1);
    }
    let next = copy(world, run.task).next_offer;
    let Some(wire::Answer::Offered(offer)) = ask_offer(world, run, commit, facts) else {
        panic!("the delivery must name its offer");
    };
    if offer.standing {
        assert_eq!(copy(world, run.task).next_offer, next);
        assert_eq!(
            copy(world, run.task).offer(offer.number).expect("the standing offer").commit,
            translate::commit(commit)
        );
    } else {
        assert_eq!(offer.number, next, "the admission names the next offer");
        assert_eq!(copy(world, run.task).next_offer, next + 1);
        assert!(copy(world, run.task).offer(next).is_none(), "not kept before readback");
    }
    offer
}

fn push_admitted_offer(world: &mut World, run: &engine::Assignment, commit: u64, number: u32) {
    let parts = offer_parts(world, run, commit);
    reply(world, run, parts);
    wait_offer(world, run.task, number, translate::commit(commit));
}

fn offer_parts(world: &mut World, run: &engine::Assignment, commit: u64) -> engine::Parts {
    let item = &run.workspace.repositories[0];
    let branch = item.copy.as_ref().expect("copy checkout").offer.as_ref();
    let expected = world.fake.branch(REPO_PATH, branch).expect("existing offer ref");
    let head = translate::commit(commit);
    assert_eq!(
        world.external_at(
            REPO_PATH,
            1,
            // Like the worker, lease the offer even when the copy has replayed onto another base.
            raw::Op::Git(raw::Git::PushWithLease { branch: branch.into(), commit, expected })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed { tag: item.tag, commit: head, checked: true }])),
        replayed: skein_lib::List::uncapped(),
    };
    temper_engine_service_vocabulary::translate::parts(Some(left), None, None)
}

fn wait_offer(world: &mut World, holder: u64, number: u32, head: [u8; 32]) {
    for _ in 0..BOUND {
        if copy(world, holder).offer(number).is_some() {
            break;
        }
        world.tick();
    }
    assert_eq!(
        copy(world, holder).offer(number).expect("settled offer").commit,
        head,
        "delivery settled under its number"
    );
    assert_eq!(copy(world, holder).offer_head, head);
}

fn refuse_offer(world: &mut World, run: &engine::Assignment, commit: u64, way: Option<&[u8]>, words: &[u8]) {
    refuse_facts(world, run, commit, offer_facts(wire::FinishHook::Same, way, None), words);
}

fn refuse_facts(world: &mut World, run: &engine::Assignment, commit: u64, facts: wire::OfferFacts, words: &[u8]) {
    assert_offer_refused(world, run, commit, facts, words);
    reply(world, run, engine::Parts::none());
}

fn assert_offer_refused(
    world: &mut World,
    run: &engine::Assignment,
    commit: u64,
    facts: wire::OfferFacts,
    words: &[u8],
) {
    let item = &run.workspace.repositories[0];
    let branch = item.copy.as_ref().expect("copy checkout").offer.as_ref();
    let name = forge_top::Name {
        forge: item.provider.forge,
        repository: item.provider.repository,
        what: forge_top::routing::branch_what(branch, world.env.limits.forge.name_bytes).expect("offer ref name"),
    };
    let writes = Key::Forge(forge_top::Key::Writes(name));
    let before = world.store.rows.get(&writes).cloned();
    let branch_before = world.fake.branch(REPO_PATH, branch);
    let copy_before = copy(world, run.task).clone();
    assert_eq!(
        ask_offer(world, run, commit, facts),
        Some(wire::Answer::Unadmitted(wire::Unadmitted { words: words.into() }))
    );
    assert_eq!(world.store.rows.get(&writes), before.as_ref(), "no write admitted for the offer ref");
    assert_eq!(world.fake.branch(REPO_PATH, branch), branch_before);
    let kept = copy(world, run.task);
    assert_eq!(
        (&kept.offer, &kept.offers, kept.next_offer),
        (&copy_before.offer, &copy_before.offers, copy_before.next_offer)
    );
}

#[test]
fn stock_chat_gets_checked_copy_tools_and_inherits_shell() {
    const IMPLEMENTER: u32 = 2;
    const START_CHAT: u8 = 181;
    for shell in [false, true] {
        let mut defaults = goal_branch::stock_defaults();
        let implementer =
            defaults.charters.iter_mut().find(|charter| charter.number == IMPLEMENTER).expect("implementer");
        implementer.policy.shell = shell;
        let mut world = adopted(unadopted_with(&defaults));
        host_stock(&mut world);
        let (task, _, _) = started(begin_chat(&mut world, START_CHAT, chat_request()), b"chat");
        let run = first_turn(&mut world, task);
        let [item] = run.workspace.repositories.as_ref() else { panic!("one home") };
        let documents = run.workspace.documents.as_ref().expect("a chat with a copy writes its own documents");
        assert_eq!(documents.reference.as_ref(), format!("refs/temper/temper/{task}/d{task}").as_bytes());
        assert_eq!((documents.tag, documents.start, documents.writable), (item.tag, None, true));
        assert_eq!(
            super::super::work_documents::documents_text(&run).split(|b| *b == b'\n').next(),
            Some(super::super::work_documents::chat_line("documents").as_bytes()),
        );
        assert!(item.delivers);
        assert!(item.copy.is_some() && item.landing.is_none(), "deliver to the offer, not to a goal's design");
        assert_eq!(run.charter, 17);
        assert_eq!(run.run.authority.delegation.depth, 0);
        let charter = temper_engine_smith::charter(&run);
        assert_eq!(charter.mode, smith_domain_run::Mode::Finite);
        assert!(charter.conversation);
        assert!(charter.grants.deliver.expect("copy delivery").checks_must_pass);
        assert!(charter.grants.save);
        assert!(charter.grants.tools.modify);
        assert_eq!(charter.grants.tools.shell, shell);
        assert!(charter.grants.host_tools.iter().any(|tool| tool.name.as_ref() == b"decided"));
        reply(&mut world, &run, engine::Parts::none());
        world.close();
    }
}

#[test]
fn a_kept_chat_gets_the_stock_shell_on_its_next_run_after_upgrade() {
    use temper_engine_domain_world::kinds::revision;

    const IMPLEMENTER: u32 = 2;
    const WAKE_CHAT: u8 = 182;
    let released = goal_branch::stock_defaults();
    let mut previous = goal_branch::stock_defaults();
    previous.charters.iter_mut().find(|charter| charter.number == IMPLEMENTER).unwrap().policy.shell = false;
    let mut world = adopted(unadopted_with(&previous));
    let (task, first) = delegate::chat(&mut world);
    let old = first.run.revision;
    assert!(!temper_engine_smith::charter(&first).grants.tools.shell);
    reply(&mut world, &first, engine::Parts::none());

    world.drain_cut();
    world.restart_with_charter_defaults(released.charters);
    world.sign_in();
    host_stock(&mut world);
    let newest = revision(&world.store.rows);
    assert!(newest > old, "the release makes a new revision");
    assert_eq!(live_task(&world, task).settings.task, old, "the restart does not move the chat's revision");
    let next = say(&mut world, task, WAKE_CHAT);
    assert_eq!(next.run.revision, newest);
    assert!(temper_engine_smith::charter(&next).grants.tools.shell);
    reply(&mut world, &next, engine::Parts::none());
    world.close();
}

#[test]
fn an_upgraded_project_starts_a_copy_chat() {
    const CHAT: u32 = 17;
    const START_CHAT: u8 = 181;
    const DELEGATING_ROLES: [u32; 3] = [0, 1, 2];
    const READER: u32 = 3;
    let added = [
        authority::Executor::Charter(CHAT),
        authority::Executor::Job(forge_top::FINISH_KIND),
        authority::Executor::Job(forge_top::HEAD_KIND),
    ];
    let defaults = goal_branch::stock_defaults();
    let mut old = defaults.policies.get(&1).expect("stock policy 1").clone();
    let delegates =
        std::iter::once(&mut old.policy.ceiling).chain(old.policy.roles.iter_mut().map(|role| &mut role.authority));
    for held in delegates {
        held.delegation.kinds = held.delegation.kinds.iter().copied().filter(|kind| !added.contains(kind)).collect();
    }
    let mut world = adopted(unadopted_with(&defaults).with_project_policy(old));
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, START_CHAT, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    assert_eq!(run.charter, CHAT);
    assert!(run.workspace.repositories[0].copy.is_some());

    let upgraded = kept_policy(&world).clone();
    let added = [
        people::Executor::Charter(CHAT),
        people::Executor::Job(forge_top::FINISH_KIND),
        people::Executor::Job(forge_top::HEAD_KIND),
    ];
    for scope in std::iter::once(&upgraded.ceiling)
        .chain(DELEGATING_ROLES.map(|number| &policy_role(&upgraded, number).authority))
    {
        for executor in &added {
            assert!(scope.delegation.kinds.contains(executor), "missing brought executor {executor:?}");
        }
    }
    assert!(policy_role(&upgraded, READER).authority.delegation.kinds.is_empty());
    reply(&mut world, &run, engine::Parts::none());
    world.drain_cut();
    world.restart_same();
    world.sign_in();
    assert_eq!(kept_policy(&world), &upgraded);
    world.close();
}

fn kept_policy(world: &World) -> &people::PolicyValue {
    let key = Key::Core(core::Key::People(people::Key::Policy(PROJECT)));
    let Some(Record::Core(core::Record::People(people::Stored::Policy { value, .. }))) = world.store.rows.get(&key)
    else {
        panic!("stored project policy")
    };
    value
}

fn policy_role(policy: &people::PolicyValue, number: u32) -> &people::PolicyRole {
    policy.roles.iter().find(|role| role.number == number).expect("stock role")
}

#[test]
fn a_chat_without_a_home_is_refused() {
    let mut world = unadopted();
    world.sign_in();
    world.work_answers = Some(Vec::new());
    assert_eq!(
        begin_chat(&mut world, 199, chat_request()),
        ApplicationAnswer::Work(WorkOutcome::Refused {
            words: b"a copy needs a project with an adopted home".as_slice().into(),
        }),
    );
    world.close();
}

#[test]
fn project_chat_uses_its_written_recipe_or_the_stock_recipe_with_project_words() {
    const WORDS: &[u8] = b"Show the code before suggesting a change.";
    const OFFER: &[u8] = b"offer = ['deliver']\n";
    const WRITTEN: &[u8] = b"offer = ['deliver']\n[chat]\nexecutor = { agent = 'guide' }\nholds = ['copy']\nconversation = true\nwakes = ['words']\n";
    let charter_file = [b"+++\nsettings = 'implementer'\n+++\n".as_slice(), WORDS, b"\n"].concat();
    for (offers, path, charter, words_only) in [
        (WRITTEN, b".temper/charters/guide.md".as_slice(), b"guide".as_slice(), true),
        (OFFER, b".temper/charters/chat.md".as_slice(), b"chat".as_slice(), false),
    ] {
        let mut world = method_world(
            unadopted(),
            &[
                (WAY_FILE, offers),
                (path, &charter_file),
                (CHARTER, CHARTER_WORDS),
                (b".temper/ways/deliver.toml", GOAL),
            ],
        );
        host_stock(&mut world);
        let WorkWaysState::Own { revision, source } = ways(&mut world).state else { panic!("project ways") };
        let (task, answer_source, ignored) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
        assert_eq!(answer_source, source);
        assert!(ignored.is_empty());
        assert_eq!(live_task(&world, task).scope().cloned(), Some(tasks::CharterRef::Project(charter.into())));
        let work = test_access::core(world.root.test_engine()).work(task).expect("chat record");
        assert_eq!((work.name.as_ref(), work.revision, &work.source), (b"chat".as_slice(), revision, &source));
        let [recipe] = work.recipes.as_ref() else { panic!("no landing exit: only the chat is recorded") };
        assert_eq!(recipe.name.as_ref(), b"chat");
        assert!(recipe.parameters.is_empty());
        assert_eq!(recipe.template.wake.is_some(), words_only);
        let run = first_turn(&mut world, task);
        assert_eq!(run.run.policy.instructions.as_ref(), WORDS);
        let branch = run.workspace.repositories[0].push.clone().expect("copy ref");
        let commit = world.run_push_edit(&run, &branch, b"chat.txt", b"optional landing", 1);
        refuse_offer(&mut world, &run, commit, None, b"deliver: name a way: none");
        assert!(copy(&world, task).offer.is_none());
        assert!(copy(&world, task).change.is_none());
        world.close();
    }
}

#[test]
fn a_project_without_a_chat_charter_can_offer_ways_but_cannot_start_the_chat() {
    let mut world = installed();
    assert!(matches!(ways(&mut world).state, WorkWaysState::Own { .. }));
    let project = test_access::core(world.root.test_engine()).project_name(PROJECT).expect("the test project is named");
    let words = format!(
        "{project}'s ways hold no chat charter: .temper/charters/chat.md; temper ctl charter copy chat writes the stock's"
    );
    assert_eq!(
        begin_chat(&mut world, 181, chat_request()),
        ApplicationAnswer::Work(WorkOutcome::Refused { words: words.into_bytes().into_boxed_slice() }),
    );
    world.close();
}

const LAND_WITH_REVIEW: &[u8] = br#"headline = "Ship"
start = "accept"
takes = ["diff"]
[tasks.accept]
executor = "change"
producer = "handed"
into = "base"
gates = ["review"]
landing = { ci = false }
[tasks.review]
executor = { agent = { instructions = ["careful"] } }
contract = "verdict"
"#;

#[test]
fn accept_refuses_the_changed_recipe_and_reoffers_the_same_checked_commit() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['land']\n"),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
            (EXIT_FILE, LAND_WITH_REVIEW),
        ],
    );
    host_stock(&mut world);
    let revision = world.root.project_temper_revision(PROJECT).unwrap().number;
    let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    let item = &run.workspace.repositories[0];
    let branch = item.push.clone().expect("copy ref");
    let offer_branch = item.copy.as_ref().unwrap().offer.clone();
    let name = forge_top::Name {
        forge: item.provider.forge,
        repository: item.provider.repository,
        what: forge_top::routing::branch_what(&offer_branch, world.env.limits.forge.name_bytes).unwrap(),
    };
    let head = world.run_push_edit(&run, &branch, b"chat.txt", b"what we made", 1);
    let mut facts = offer_facts(wire::FinishHook::Same, Some(b"land"), Some(HOOK));
    facts.title = "é".repeat(61).into_bytes().into_boxed_slice();
    facts.wake = true;
    assert_eq!(
        deliver_as(&mut world, &run, head, facts),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(head) })
    );
    assert_named_offer_view(&mut world, task);
    let old = copy(&world, task).offer.clone().unwrap();
    let edited = std::str::from_utf8(LAND_WITH_REVIEW).unwrap().replace("ci = false", "ci = true");
    let latest = publish(&mut world, &[(EXIT_FILE, edited.as_bytes())], false);
    assert!(latest.number > revision);
    host_stock(&mut world);
    let work = test_access::core(world.root.test_engine()).work(task).unwrap();
    assert_eq!(work.revision, revision);
    assert_eq!(work.recipes.len(), 1);
    let request = accept_request(task, 1);
    let writes = Key::Forge(forge_top::Key::Writes(name));
    let before = world.store.rows.get(&writes).cloned();
    let starts = world.assigned.len();
    let refused = application(&mut world, 182, 182, Application::AcceptOffer(request));
    assert_eq!(
        refused,
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 1,
            reason: forge_top::LandRefusal::RecipeChanged {
                way: b"land".as_slice().into(),
                offered_revision: revision,
                current_revision: latest.number,
                again: Some(2),
            },
        })
    );
    let again = copy(&world, task).offer.clone().unwrap();
    assert_eq!(again.number, 2);
    assert_eq!(again.revision, latest.number);
    assert_reoffered_recipe(&old, &again);
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(head));
    assert_eq!(world.store.rows.get(&writes), before.as_ref(), "re-offering did not admit a write");
    assert!(copy(&world, task).change.is_none());
    assert_eq!(world.assigned.len(), starts, "the news did not wake the chat");
    world.crash_restart(90);
    world.sign_in();
    host_stock(&mut world);
    assert_eq!(application(&mut world, 182, 183, Application::AcceptOffer(request)), refused);
    assert_eq!(copy(&world, task).offer.as_ref(), Some(&again));
    let run = say(&mut world, task, 184);
    assert!(run.messages.iter().any(|note| note.words.ends_with(b"; offer 2 stands for the same commit")));
    let answer = application(&mut world, 185, 185, Application::AcceptOffer(accept_request(task, 2)));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("accept by the replacement recipe: {answer:?}");
    };
    let row = world.store.change(change).expect("registered change");
    let policy = row.way_policy.as_ref().expect("the replacement exit's rule");
    assert!(policy.landing.ci);
    assert!(
        live_task(&world, change)
            .spec
            .parameters
            .contains(&tasks::Parameter::Bytes { name: forge_top::WAY_CHANGE, value: again.recipe })
    );
    let [gate] = policy.gates.as_ref() else { panic!("the kept exit's review gate") };
    assert_eq!(
        gate.charter,
        forge_top::change_way::WayCharter::Composed {
            way: b"land".as_slice().into(),
            recipe: b"review".as_slice().into(),
        }
    );
    reply(&mut world, &run, engine::Parts::none());
    cancel_task(&mut world, change);
    world.close();
}

fn assert_reoffered_recipe(old: &forge_top::CopyOffer, again: &forge_top::CopyOffer) {
    assert_ne!(again.recipe, old.recipe);
    assert_ne!(again.prompt, old.prompt);
    assert!(old.wake && again.wake);
    assert!(again.prompt.ends_with(b" The chat wakes when it lands, or when it won't."));
    assert_eq!(
        (again.commit, again.base, again.finish, again.hook.as_ref()),
        (old.commit, old.base, old.finish, old.hook.as_ref())
    );
}

fn assert_named_offer_view(world: &mut World, task: u64) {
    let view = world.party_copy(PROJECT, task).expect("copy read");
    let [exit] = view.exits.as_ref() else { panic!("one landing exit") };
    assert_eq!(
        (exit.name.as_ref(), exit.kind, exit.headline.as_ref(), exit.takes.as_ref()),
        (
            b"land".as_slice(),
            forge_top::CopyExitKind::Landing,
            b"Ship".as_slice(),
            &[forge_top::CopyExitTake::Diff][..]
        )
    );
    let view = view.offer.expect("standing offer");
    assert_eq!(view.title.as_ref(), "é".repeat(60).as_bytes());
    assert_eq!(view.way.as_deref(), Some(b"land".as_slice()));
}

pub(super) fn observe_revision(world: &mut World, files: &[(&[u8], &[u8])]) -> u64 {
    let tip = translate::commit(put_files(world, files));
    goal_branch::hint_goal_branch(world, b"main");
    for _ in 0..BOUND {
        world.tick();
        if let Some(row) = world.root.project_temper_revision(PROJECT)
            && row.commit == Some(tip)
        {
            return row.number;
        }
    }
    panic!("home did not take the new revision: {:?}", world.root.project_temper_revision(PROJECT));
}

const DIFF_EXITS: [(&[u8], &[u8]); 2] = [(b"land", EXIT_FILE), (b"ship", b".temper/ways/ship.toml")];
const EXIT_ORDERS: [(&[u8], &[usize]); 4] = [
    (b"offer = ['land', 'ship']", &[0, 1]),
    (b"offer = ['ship', 'land']", &[1, 0]),
    (b"offer = ['land']", &[0]),
    (b"offer = ['ship']", &[1]),
];

pub(crate) fn seeded_copy_accepts(seed: u64) -> [bool; 5] {
    let mut rng = skein_lib::Rng::new(seed);
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, EXIT_ORDERS[0].0),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
            (EXIT_FILE, LAND_AT_ONCE),
            (DIFF_EXITS[1].1, LAND_AT_ONCE),
        ],
    );
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, 160, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    let mut ci = [false; 2];
    let mut order = EXIT_ORDERS[0].1;
    let mut covered = [false; 5];
    if seed == 0 {
        // A removal with both exits standing, before the draws can close or supersede either.
        let commit = multiple::deliver_exit(&mut world, &run, DIFF_EXITS[1].0, b"First checked patch");
        let run = say(&mut world, task, 159);
        assert_eq!(
            deliver_as(&mut world, &run, commit, offer_facts(wire::FinishHook::Same, Some(DIFF_EXITS[0].0), None)),
            wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
        );
        observe_revision(&mut world, &[(WAY_FILE, EXIT_ORDERS[3].0)]);
        order = EXIT_ORDERS[3].1;
        let exits = [DIFF_EXITS[1].0];
        for (key, index) in [(158, 0), (157, 1), (156, 0)] {
            assert_seeded_accept(&mut world, key, task, DIFF_EXITS[index].0, &exits, ci[index], &mut covered);
        }
    } else {
        reply(&mut world, &run, engine::Parts::none());
    }
    for key in 161..177 {
        let index = usize::try_from(rng.below(2)).expect("one of two diff ways");
        let action = rng.below(7);
        match action {
            0 | 1 => {
                let way = DIFF_EXITS[order[index % order.len()]].0;
                let run = say(&mut world, task, key);
                let row = copy(&world, task);
                if action == 1 && row.copy_head != row.base {
                    let head = row.copy_head;
                    let unchanged = row.newest_for_way(way).is_some_and(|offer| {
                        offer.state == forge_top::CopyOfferState::Standing && offer.commit == head
                    });
                    let expected = if unchanged {
                        wire::Landing::Unchanged
                    } else {
                        wire::Landing::Landed(wire::Commit { commit: head })
                    };
                    let facts = offer_facts(wire::FinishHook::Same, Some(way), None);
                    assert_eq!(deliver_as(&mut world, &run, raw_commit(head), facts), expected);
                } else {
                    let text = format!("seed {seed}, delivery {key}");
                    multiple::deliver_exit(&mut world, &run, way, text.as_bytes());
                }
            }
            2 | 3 => {
                let exits = order.iter().map(|&i| DIFF_EXITS[i].0).collect::<Vec<_>>();
                let mut index = index;
                if action == 3
                    && let Some(live) = copy(&world, task).change.filter(|change| !change.landed)
                    && let Some(row) = world.store.change(live.task)
                    && row.opening_way() == Some(DIFF_EXITS[index].0)
                {
                    index = 1 - index;
                }
                assert_seeded_accept(&mut world, key, task, DIFF_EXITS[index].0, &exits, ci[index], &mut covered);
            }
            4 => {
                ci[index] = !ci[index];
                let edited = std::str::from_utf8(LAND_AT_ONCE)
                    .expect("landing file is TOML")
                    .replace("ci = false", if ci[index] { "ci = true" } else { "ci = false" });
                observe_revision(&mut world, &[(DIFF_EXITS[index].1, edited.as_bytes())]);
            }
            5 => {
                let (file, new) = EXIT_ORDERS[usize::try_from(rng.below(4)).expect("one of four exit orders")];
                if order != new {
                    observe_revision(&mut world, &[(WAY_FILE, file)]);
                    order = new;
                }
            }
            6 => {
                if let Some(change) = copy(&world, task).change.filter(|change| !change.landed) {
                    super::super::cancel_task_with_key(&mut world, change.task, key);
                    assert!(copy(&world, task).change.is_none());
                }
            }
            _ => unreachable!("seven actions"),
        }
    }
    if let Some(change) = copy(&world, task).change.filter(|change| !change.landed) {
        super::super::cancel_task_with_key(&mut world, change.task, 177);
    }
    world.close();
    covered
}

fn assert_seeded_accept(
    world: &mut World,
    key: u8,
    task: u64,
    way: &[u8],
    exits: &[&[u8]],
    ci: bool,
    covered: &mut [bool; 5],
) {
    use forge_top::{CopyOfferState as State, LandRefusal as No};
    let before = copy(world, task);
    let change = before.change;
    let live = change.filter(|change| !change.landed);
    let opening = live.and_then(|link| world.store.change(link.task));
    let offer = before.newest_for_way(way).cloned();
    let next = before.next_offer;
    // Ask for an unallocated number if this way has never offered.
    let number = offer.as_ref().map_or(next, |offer| offer.number);
    let revision = world.root.project_temper_revision(PROJECT).expect("read project ways").number;
    let request = Application::AcceptOffer(accept_request(task, number));
    let answer = application(world, key, u64::from(key), request.clone());
    let reason = match offer {
        None => No::NoOffer,
        Some(offer) => match offer.state {
            State::Landed => match change {
                Some(link) if link.landed => No::Landed,
                Some(link) => No::Landing { task: link.task },
                None => No::NotLanded,
            },
            State::Retired => No::Retired,
            State::Superseded => No::Superseded { newest: number },
            State::Started { task } | State::Starting { task } => No::Started { task },
            State::Standing => {
                let kept = temper_protocol_temper_dir::read_change(&offer.recipe).expect("kept landing recipe");
                if let Some(row) = &opening
                    && row.opening_way() != Some(way)
                {
                    covered[2] = true;
                    No::Busy { change: row.task }
                } else if !exits.contains(&way) {
                    covered[3] = true;
                    No::WayNotExit {
                        way: way.into(),
                        exits: exits.iter().map(|&exit| exit.into()).collect(),
                        again: None,
                    }
                } else if kept.landing.ci != ci {
                    let again = copy(world, task).offer(next).expect("only a changed recipe is reoffered");
                    assert_eq!((again.commit, again.way.as_deref()), (offer.commit, Some(way)));
                    assert_eq!(application(world, key, u64::from(key) + 100, request), answer);
                    covered[1] = true;
                    No::RecipeChanged {
                        way: way.into(),
                        offered_revision: offer.revision,
                        current_revision: revision,
                        again: Some(next),
                    }
                } else if let Some(row) = &opening {
                    No::Busy { change: row.task }
                } else {
                    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
                        panic!("key {key}: a current offer should open: {answer:?}");
                    };
                    assert!(
                        live_task(world, change)
                            .spec
                            .parameters
                            .contains(&tasks::Parameter::Bytes { name: forge_top::WAY_CHANGE, value: offer.recipe })
                    );
                    let row = world.store.change(change).expect("opened by the offer recipe");
                    assert_eq!(row.opening_way(), Some(way));
                    assert_eq!(row.way_policy.as_ref().expect("retained policy").landing.ci, ci);
                    assert_eq!(copy(world, task).change.expect("change link").task, change);
                    covered[0] = true;
                    covered[4] |= revision != offer.revision;
                    return;
                }
            }
        },
    };
    assert_eq!(answer, ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused { task, offer: number, reason }));
}

fn accept_request(task: u64, offer: u32) -> forge_top::AcceptOffer {
    forge_top::AcceptOffer { project: PROJECT, task, offer, budget: forge_top::OpenBudget::Amount(100_000) }
}

#[test]
fn accept_refuses_a_missing_exit_even_when_another_landing_way_is_offered() {
    for (new_offer, names) in [
        (b"offer = ['ship']".as_slice(), vec![b"ship".as_slice().into()].into_boxed_slice()),
        (b"offer = ['deliver']".as_slice(), Box::<[Box<[u8]>]>::default()),
    ] {
        let mut world = method_world(
            unadopted(),
            &[
                (WAY_FILE, b"offer = ['land']"),
                (b".temper/charters/chat.md", CHARTER_WORDS),
                (CHARTER, CHARTER_WORDS),
                (EXIT_FILE, LAND_AT_ONCE),
            ],
        );
        host_stock(&mut world);
        let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
        let run = first_turn(&mut world, task);
        let branch = run.workspace.repositories[0].push.clone().unwrap();
        let head = world.run_push_edit(&run, &branch, b"chat.txt", b"checked", 1);
        deliver_saved(&mut world, &run, head);
        publish(
            &mut world,
            &[(WAY_FILE, new_offer), (b".temper/ways/ship.toml", LAND_AT_ONCE), (b".temper/ways/deliver.toml", GOAL)],
            false,
        );
        let view = world.party_copy(PROJECT, task).unwrap();
        assert_eq!(
            view.exits.iter().map(|exit| exit.name.as_ref()).collect::<Vec<_>>(),
            names.iter().map(Box::as_ref).collect::<Vec<_>>()
        );
        assert_eq!(view.offer.unwrap().way.as_deref(), Some(b"land".as_slice()), "the standing offer is as kept");
        let refused = application(&mut world, 182, 182, Application::AcceptOffer(accept_request(task, 1)));
        assert_eq!(
            refused,
            ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
                task,
                offer: 1,
                reason: forge_top::LandRefusal::WayNotExit {
                    way: b"land".as_slice().into(),
                    exits: names,
                    again: None
                },
            })
        );
        let row = copy(&world, task);
        assert_eq!(row.offer(1).unwrap().commit, translate::commit(head));
        assert!(row.change.is_none());
        assert_eq!(row.next_offer, 2);
        world.close();
    }
}

pub(super) const EXIT_FILE: &[u8] = b".temper/ways/land.toml";
pub(super) const LAND_AT_ONCE: &[u8] = br"headline = 'Land it'
start = 'accept'
takes = ['diff']
[tasks.accept]
executor = 'change'
producer = 'handed'
into = 'base'
budget = 1.05
gates = []
landing = { ci = false, up_to_date = false }
";
const HOOK: &[u8] = b"d8988353db211d59bec6e0f8164c5d68194571f5";

fn raw_commit(commit: skein_forge::api::Commit) -> u64 {
    skein_fake_forge_domain::commit_count(&commit).expect("fake commit")
}

fn check_offer_way(world: &mut World, run: &engine::Assignment, way: Option<&[u8]>) -> Option<wire::Answer> {
    let item = &run.workspace.repositories[0];
    world.ask_worker(
        (CHANNEL, run.task, run.attempt),
        &wire::Ask::CheckOfferWay(wire::CheckOfferWay {
            tag: item.tag,
            branch: item.copy.as_ref().expect("copy checkout").offer.clone(),
            way: way.map(Box::from),
        }),
    )
}

#[test]
fn dirty_unnamed_delivery_publishes_neither_copy_nor_documents() {
    const EXIT_ORDER: &[u8] = b"offer = ['goal', 'deliver', 'land']";
    const GOAL_EXIT: &[u8] = b"headline = 'Build a goal'\nstart = 'goal'\ntakes = ['words']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['land']"),
            (EXIT_FILE, LAND_AT_ONCE),
            (b".temper/ways/goal.toml", GOAL_EXIT),
            (b".temper/ways/deliver.toml", GOAL),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
        ],
    );
    let (task, run) = delegate::chat(&mut world);
    // The turn was assigned with only land. The refusal must read the latest offer order.
    observe_revision(&mut world, &[(WAY_FILE, EXIT_ORDER)]);
    for (way, words) in [
        (None, b"deliver: name a way: goal, land".as_slice()),
        (
            Some(b"deliver".as_slice()),
            b"way `deliver` isn't one of this chat's exits; its exits: goal, land".as_slice(),
        ),
    ] {
        assert_dirty_delivery_refused(&mut world, &run, way, words);
    }
    observe_revision(&mut world, &[(WAY_FILE, b"offer = ['deliver']")]);
    assert_dirty_delivery_refused(&mut world, &run, None, b"deliver: name a way: none");
    assert_eq!(copy(&world, task).next_offer, 1);
    world.close();
}

fn assert_dirty_delivery_refused(world: &mut World, run: &engine::Assignment, way: Option<&[u8]>, words: &[u8]) {
    use super::super::{saved_retry::dirty_delivery, work_documents};
    use temper_worker_domain_checkout::{Landing, Outcome};
    let repository = &run.workspace.repositories[0];
    let branch = repository.push.as_deref().expect("copy ref");
    let offer = &repository.copy.as_ref().expect("offer checkout").offer;
    let refs = |world: &World| (world.fake.branch(REPO_PATH, branch), world.fake.branch(REPO_PATH, offer));
    let before = refs(world);
    let row = copy(world, run.task).clone();
    let documents = work_documents::record(world, run.task).cloned();
    assert_eq!(
        dirty_delivery(world, run, way),
        Outcome::Pushed { landings: Box::new([Landing::Unadmitted { words: words.into() }]), documents: None }
    );
    assert_eq!(refs(world), before);
    assert_eq!(copy(world, run.task), &row);
    assert_eq!(work_documents::record(world, run.task), documents.as_ref());
}

#[test]
fn chat_deliveries_keep_their_exit_at_admission_and_refuse_an_unknown_way() {
    use temper_protocol_temper_dir::{read_change, write_change};
    let mut world = method_world(
        unadopted(),
        &[(WAY_FILE, b"offer = ['land']\n"), (b".temper/charters/chat.md", CHARTER_WORDS), (EXIT_FILE, LAND_AT_ONCE)],
    );
    host_stock(&mut world);
    let first_revision = world.root.project_temper_revision(PROJECT).expect("retained revision").number;
    let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let first = first_turn(&mut world, task);
    let branch = first.workspace.repositories[0].push.clone().expect("copy ref");
    let first_commit = world.run_push_edit(&first, &branch, b"chat.txt", b"first edit", 1);
    assert_eq!(
        deliver_as(&mut world, &first, first_commit, offer_facts(wire::FinishHook::Other, Some(b"land"), Some(HOOK))),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(first_commit) })
    );
    let offer = copy(&world, task).offer.clone().expect("standing offer");
    assert_eq!(
        (offer.number, offer.way.as_deref(), offer.revision, offer.hook.as_deref()),
        (1, Some(b"land".as_slice()), first_revision, Some(HOOK))
    );
    assert_eq!(offer.prompt.as_ref(), b"It lands at once.");
    assert_eq!(offer.spend, Some(105));
    let parsed = read_change(&offer.recipe).expect("kept change text");
    assert_eq!(offer.recipe, write_change(&parsed));
    assert!(parsed.handed && !parsed.landing.ci && !parsed.landing.up_to_date);

    host_stock(&mut world);
    let second = say(&mut world, task, 182);
    assert_eq!(check_offer_way(&mut world, &second, Some(b"land")), Some(wire::Answer::Admitted));
    // The admission reads the recipe again, even after the name passed preflight.
    let revised = std::str::from_utf8(LAND_AT_ONCE).expect("way text").replace("ci = false", "ci = true");
    let latest = publish(&mut world, &[(EXIT_FILE, revised.as_bytes())], false);
    assert!(latest.number > first_revision);
    assert_eq!(
        test_access::core(world.root.test_engine()).work(task).expect("chat work").revision,
        first_revision,
        "the chat itself has not moved"
    );
    let second_commit = world.run_push_edit(&second, &branch, b"chat.txt", b"second edit", 1);
    assert_eq!(
        deliver_as(&mut world, &second, second_commit, offer_facts(wire::FinishHook::Same, Some(b"land"), Some(HOOK))),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(second_commit) })
    );
    let offer = copy(&world, task).offer.as_ref().expect("standing offer");
    assert_eq!(
        (offer.number, offer.way.as_deref(), offer.revision, offer.hook.as_deref()),
        (2, Some(b"land".as_slice()), latest.number, Some(HOOK))
    );
    assert_eq!(offer.prompt.as_ref(), b"It lands after CI.");
    let mut expected = parsed;
    expected.landing.ci = true;
    assert_eq!(offer.recipe, write_change(&expected));
    assert_eq!(offer.state, forge_top::CopyOfferState::Standing);

    let third = say(&mut world, task, 183);
    let third_commit = world.run_push_edit(&third, &branch, b"chat.txt", b"third edit", 1);
    refuse_offer(
        &mut world,
        &third,
        third_commit,
        Some(b"ship"),
        b"way `ship` isn't one of this chat's exits; its exits: land",
    );
    world.close();
}

#[test]
fn a_chat_cannot_offer_while_its_home_temper_dir_is_unread() {
    let mut world = world();
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    reply(&mut world, &run, engine::Parts::none());
    // Restart without a good revision to keep and without a fresh forge answer.
    world.refuse_temper_reads(true);
    world.store.seed(Box::new([]), Box::new([Key::Forge(forge_top::Key::DotTemperRevision { project: PROJECT })]));
    world.crash_restart(93);
    world.sign_in();
    host_stock(&mut world);
    let run = say(&mut world, task, 182);
    assert_dirty_delivery_refused(&mut world, &run, Some(b"land"), b"this project's `.temper/` has not been read yet");
    let commit = raw_commit(copy(&world, task).copy_head);
    refuse_offer(&mut world, &run, commit, None, b"this project's `.temper/` has not been read yet");
    world.close();
}

/// Shape kept by stock Pair: two recipes, the holder's link and land's change text.
fn seed_stock_pair(world: &mut World, task: u64) {
    const PAIR: &[u8] = b"pair";
    const LAND: &[u8] = b"land";
    const KEPT: &[u8] = b"into = 'base'\nquestions = 'none'\nhanded = true\ngates = []\nrules = []\nlanding = { ci = true, up_to_date = true, approvals = [] }";
    world.drain_cut();
    let mut row = live_task(world, task).clone();
    let mut work =
        test_access::core(world.root.test_engine()).tasks.work_record(task).expect("chat work record").clone();
    row.recipe = Some(PAIR.into());
    work.start = PAIR.into();
    work.recipes.name = PAIR.into();
    let [holder] = work.recipes.recipes.as_ref() else { panic!("only the chat's own recipe") };
    let mut holder = holder.clone();
    let mut land = holder.clone();
    holder.name = PAIR.into();
    holder.parameters = Box::new([tasks::Parameter::Bytes { name: 3, value: LAND.into() }]);
    land.name = LAND.into();
    land.template.executor = jig_domain_contract::recipes::RecipeExecutor::Procedure { connector: 1, code: 2 };
    land.template.flags = tasks::Flags::PLAIN;
    land.template.contract = tasks::Contract::Change {
        connector: 1,
        kind: 1,
        words: world.env.limits.tasks.result_bytes,
        choices: Box::new([]),
    };
    land.template.resources = Box::new([]);
    land.parameters = Box::new([tasks::Parameter::Bytes { name: 1, value: KEPT.into() }]);
    work.recipes.recipes = Box::new([holder, land]);
    let mut copy = copy(world, task).clone();
    if let Some(offer) = &mut copy.offer {
        // A stored Pair receipt predates the way and hook fields.
        offer.way = None;
        offer.revision = 0;
        offer.recipe = Box::new([]);
        offer.spend = None;
        offer.prompt = Box::new([]);
        offer.hook = None;
    }
    world.store.seed(
        Box::new([
            Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row)))),
            Record::Core(core::Record::Tasks(tasks::Stored::Work(Box::new(work)))),
            Record::Forge { row: Box::new(forge_top::Stored::Copy(Box::new(copy))) },
        ]),
        Box::new([]),
    );
    world.restart_same();
    world.sign_in();
    host_stock(world);
}

#[test]
fn an_old_pair_must_name_a_current_exit_too() {
    const WORDS: &[u8] = b"deliver: name a way: land, change, goal, milestone";
    let mut world = world();
    let (task, run) = delegate::chat(&mut world);
    reply(&mut world, &run, engine::Parts::none());
    seed_stock_pair(&mut world, task);
    let run = say(&mut world, task, 182);
    let commit = raw_commit(copy(&world, task).copy_head);
    assert_eq!(
        check_offer_way(&mut world, &run, None),
        Some(wire::Answer::Unadmitted(wire::Unadmitted { words: WORDS.into() }))
    );
    refuse_offer(&mut world, &run, commit, None, WORDS);

    let run = say(&mut world, task, 183);
    assert_eq!(check_offer_way(&mut world, &run, Some(b"land")), Some(wire::Answer::Admitted));
    assert_eq!(
        ask_offer(&mut world, &run, commit, offer_facts(wire::FinishHook::Same, Some(b"land"), Some(HOOK))),
        Some(wire::Answer::Offered(wire::Offered { number: 1, way: Some(b"land".as_slice().into()), standing: false }))
    );
    push_admitted_offer(&mut world, &run, commit, 1);
    let offer = copy(&world, task).offer.as_ref().expect("standing offer");
    assert_eq!((offer.way.as_deref(), offer.hook.as_deref()), (Some(b"land".as_slice()), Some(HOOK)));
    world.close();
}

#[test]
fn an_old_pairs_unnamed_offer_is_retained_but_neither_served_nor_accepted() {
    let mut world = world();
    let (task, run) = delegate::chat(&mut world);
    let branch = run.workspace.repositories[0].push.clone().expect("copy ref");
    let commit = world.run_push_edit(&run, &branch, b"chat.txt", b"old Pair's edit", 1);
    deliver_saved(&mut world, &run, commit);
    seed_stock_pair(&mut world, task);
    let offer = copy(&world, task).offer.clone().expect("standing historical offer");
    assert_eq!(
        (offer.number, offer.way.as_deref(), offer.revision, offer.spend, offer.hook.as_deref()),
        (1, None, 0, None, None)
    );
    assert!(offer.recipe.is_empty() && offer.prompt.is_empty());
    publish(
        &mut world,
        &[(WAY_FILE, b"offer = ['land']"), (EXIT_FILE, LAND_AT_ONCE), (b".temper/charters/chat.md", CHARTER_WORDS)],
        false,
    );
    assert_eq!(copy(&world, task).offer.as_ref(), Some(&offer), "the retained offer survived restart");
    let view = world.party_copy(PROJECT, task).unwrap();
    assert!(view.offer.is_none() && view.offers.is_empty());
    attention::watch_offers(&mut world);
    assert!(attention::watched_offers(&mut world).rows.is_empty());
    let before = world.root.deployment().tasks;
    assert_eq!(
        application(&mut world, 183, 183, Application::AcceptOffer(accept_request(task, 1))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 1,
            reason: forge_top::LandRefusal::NoOffer,
        })
    );
    assert_eq!(world.root.deployment().tasks, before);
    assert_eq!(copy(&world, task).offer.as_ref(), Some(&offer));
    world.close();
}

#[test]
fn a_copy_survives_a_finished_turn_and_is_deleted_on_cancel() {
    const REPORT: &[u8] = b"The copy is ready";
    let mut world = world();
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    let before = copy(&world, task).clone();
    let copy_ref = format!("temper/{task}/p{task}");
    let offer_ref = format!("temper/{task}/o{task}");
    let before_copy = world.fake.branch(REPO_PATH, copy_ref.as_bytes()).expect("copy ref");
    let before_offer = world.fake.branch(REPO_PATH, offer_ref.as_bytes()).expect("offer ref");

    assert!(live_task(&world, task).flags.result_conversation());
    let end = tasks::End::Finished {
        result: tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() },
        cancel_delegates: false,
    };
    park_after_reply(&mut world, &run, REPORT, end, engine::Parts::none());
    world.until(Until::Ready);
    let parked = live_task(&world, task);
    assert_eq!(parked.last_reply(), 1);
    assert_eq!(parked.tries(), tasks::Tries::NONE);
    assert!(!parked.inbox.iter().any(|word| word.kind == tasks::MessageKind::NothingAwaited));
    assert_eq!(copy(&world, task), &before);
    assert_eq!(world.fake.branch(REPO_PATH, copy_ref.as_bytes()), Some(before_copy));
    assert_eq!(world.fake.branch(REPO_PATH, offer_ref.as_bytes()), Some(before_offer));

    let next = say(&mut world, task, 182);
    assert!(next.attempt > run.attempt);
    assert_eq!(next.conversation, run.conversation);
    assert_eq!(next.transcript.as_ref(), &[Box::<[u8]>::from(REPORT)]);
    assert!(next.messages.iter().any(|word| word.words.as_ref() == b"Go on"));
    reply(&mut world, &next, engine::Parts::none());
    cancel_task(&mut world, task);
    assert_eq!(world.fake.branch(REPO_PATH, copy_ref.as_bytes()), None);
    assert_eq!(world.fake.branch(REPO_PATH, offer_ref.as_bytes()), None);
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(task))));
    world.close();
}

#[track_caller]
fn task_header(world: &mut World, task: u64) -> (Box<[u8]>, u64) {
    let core::reads::Answer::Document(document) = world.party_read(core::reads::Read::Task { task }) else {
        panic!("read task {task}")
    };
    let core::documents::Document::Task(row) = *document else { panic!("task page for {task}") };
    (row.chip.title.bytes, row.last_activity.as_nanos())
}

const COPY_WATCH: Token = Token::new(0x4e33);
const COPY_START: u8 = 181;

fn start_watched_chat() -> (World, u64) {
    start_watched_chat_in(world())
}

fn start_watched_chat_in(mut world: World) -> (World, u64) {
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, COPY_START, chat_request()), b"chat");
    (world, task)
}

fn watch_copy(world: &mut World, task: u64) {
    use temper_client_protocol_wire::{self as client, v1 as c};
    use temper_engine_service_vocabulary::{family, forges::Forges};
    let record = client::watching(&c::Watching { watch: c::Watch::Copy(c::CopySubject { task }) });
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        jig_protocol_engine_clients::ToApplication::Watch {
            watcher: COPY_WATCH,
            sign_in: world.signed_in.expect("copy reader"),
            family: client::FORGE,
            version: client::CLIENT_VERSION,
            record,
            scope: ApplicationScope::Deployment,
            window: core::documents::Window { rows: 1, after: None },
        },
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: true, program_login: None, push: None },
        None,
        &c::CEILINGS,
    )
    .expect("copy watch translated");
    world.send(event);
}

fn watched_copy(world: &mut World) -> temper_client_protocol_wire::v1::CopyAnswer {
    use temper_client_protocol_wire::{self as client, v1 as c};
    use temper_engine_service_vocabulary::{family, forges::Forges};
    for _ in 0..BOUND {
        if let Some(index) = world.oracle_documents.iter().position(|(watcher, _)| *watcher == COPY_WATCH) {
            let (_, document) = world.oracle_documents.remove(index);
            world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: COPY_WATCH }));
            let bytes = family::document(document, &Forges::with_capacity(0), &c::CEILINGS).expect("copy document");
            return client::decode_copy_answer(&bytes, &c::CEILINGS).expect("kept copy record");
        }
        world.tick();
    }
    panic!("copy watch did not deliver");
}

#[test]
fn a_copy_watch_delivers_the_offer_kept_by_settlement() {
    const NEXT_TURN: u8 = COPY_START + 1;
    let (mut world, task) = start_watched_chat();
    let run = first_turn(&mut world, task);
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy destination");
    let commit = saved(&mut world, &run, branch, b"a watched edit");
    let run = say(&mut world, task, NEXT_TURN);
    watch_copy(&mut world, task);
    assert_eq!(watched_copy(&mut world).offer, None);

    deliver_saved(&mut world, &run, commit);
    for _ in 0..BOUND {
        if let Some(offer) = watched_copy(&mut world).offer {
            assert_eq!(
                (offer.number, offer.commit, offer.title.as_ref()),
                (1, translate::commit(commit), DELIVERY_TITLE)
            );
            world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: COPY_WATCH }));
            world.oracle_settle();
            return;
        }
    }
    panic!("copy watch did not deliver a standing offer");
}

#[test]
fn a_hidden_chat_does_not_deliver_a_copy_watch() {
    const OUTSIDE_PERSON: u64 = 48;
    const OUTSIDE_SIGN_IN: Token = Token::new(0x4e34);
    let (mut world, task) = start_watched_chat();
    first_turn(&mut world, task);
    world.signed_in = None;
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(OUTSIDE_SIGN_IN),
        identity: people::Identity {
            key: forge_top::user_key(1, OUTSIDE_PERSON),
            login: b"outside".as_slice().into(),
            name: b"Outside".as_slice().into(),
        },
    }));
    world.oracle_settle();
    world.watch_ends = Some(Vec::new());
    watch_copy(&mut world, task);
    world.oracle_settle();
    assert_eq!(world.watch_ends, Some(vec![(COPY_WATCH, jig_domain_views::End::NotAllowed)]));
    assert!(!world.oracle_documents.iter().any(|(watcher, _)| *watcher == COPY_WATCH));
    assert_eq!(world.party_copy(PROJECT, task), None);
}

#[test]
fn stock_chat_accepts_its_land_offer_and_replays_onto_the_landed_commit() {
    let mut world = world();
    host_stock(&mut world);
    assert_eq!(ways(&mut world).state, WorkWaysState::Stock);
    let (task, source, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    assert!(source.starts_with(b"stock at temper-engine "));
    let work = test_access::core(world.root.test_engine()).work(task).expect("chat record");
    assert_eq!((work.name.as_ref(), &work.source, work.revision), (b"chat".as_slice(), &source, 0));
    let run = first_turn(&mut world, task);
    let [item] = run.workspace.repositories.as_ref() else { panic!("one home") };
    let base = world.fake.branch(REPO_PATH, b"main").expect("home base");
    let base_id = translate::commit(base);
    let copy_branch = format!("temper/{task}/p{task}").into_bytes();
    let offer_branch = format!("temper/{task}/o{task}").into_bytes();
    assert_eq!(world.fake.branch(REPO_PATH, &copy_branch), Some(base));
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(base));
    assert_eq!(item.start, engine::ForgeStart::Commit(base_id));
    assert_eq!(item.pin, Some(base_id));
    assert_eq!(item.push.as_deref(), Some(copy_branch.as_slice()));
    assert_eq!(item.save, item.push);
    assert!(run.run.policy.resume);
    let first = saved(&mut world, &run, &copy_branch, b"first edit");

    deliver_first_offer_asking_wake(&mut world, task, first, &offer_branch);

    let run = say(&mut world, task, 183);
    let second = saved(&mut world, &run, &copy_branch, b"second edit");
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(first));
    assert_eq!(copy(&world, task).saves_after, 1);

    let run = say(&mut world, task, 184);
    assert_eq!(
        deliver_saved(&mut world, &run, second),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(second) })
    );
    let offered = copy(&world, task).offer.clone().expect("standing offer");
    assert_eq!(
        (offered.number, offered.commit, offered.state, offered.wake),
        (2, translate::commit(second), forge_top::CopyOfferState::Standing, false)
    );
    assert_eq!(world.fake.branch(REPO_PATH, &copy_branch), Some(second));
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(second));
    assert_eq!(copy(&world, task).saves_after, 0);

    let run = say(&mut world, task, 185);
    assert_eq!(deliver_saved(&mut world, &run, second), wire::Landing::Unchanged);
    assert_eq!(copy(&world, task).offer.as_ref(), Some(&offered));
    assert_eq!(copy(&world, task).next_offer, 3);
    let request =
        forge_top::AcceptOffer { project: PROJECT, task, offer: 2, budget: forge_top::OpenBudget::Amount(100_000) };
    let answer = application(&mut world, 186, 186, Application::AcceptOffer(request));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("land the second offer: {answer:?}");
    };
    assert_eq!(application(&mut world, 186, 187, Application::AcceptOffer(request)), answer);
    assert_eq!(offered.way.as_deref(), Some(b"land".as_slice()));
    assert_eq!(
        application(&mut world, 198, 198, Application::AcceptOffer(request)),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 2,
            reason: forge_top::LandRefusal::Landing { task: change }
        })
    );
    assert_opened_offer(&world, task, change, &offered, &offer_branch);
    let head = translate::commit(second);
    assert_eq!(
        copy(&world, task).change,
        Some(forge_top::CopyChange {
            wake: None,
            task: change,
            offer: 2,
            commit: Some(head),
            landed: false,
            onto: None
        })
    );
    assert_eq!(copy(&world, task).offer.as_ref().unwrap().state, forge_top::CopyOfferState::Landed);
    let change_branch = format!("temper/{change}/c{change}").into_bytes();
    for _ in 0..BOUND {
        if world.fake.branch(REPO_PATH, &change_branch) == Some(second) {
            break;
        }
        world.tick();
    }
    assert_eq!(world.fake.branch(REPO_PATH, &change_branch), Some(second));
    assert!(world.jobs.is_empty(), "same finish hook places no job");
    let row = world.store.change(change).expect("registered change");
    assert_eq!(row.kept, Some(head));
    let policy = row.way_policy.as_ref().expect("the chat's recorded landing rule");
    assert!(policy.landing.ci && policy.landing.up_to_date);
    wait_landed(&mut world, CHANNEL, task, change, second);
    assert_eq!(
        application(&mut world, 199, 199, Application::AcceptOffer(request)),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 2,
            reason: forge_top::LandRefusal::Landed
        })
    );
    replay_chat(&mut world, task, change, second, base_id, &copy_branch);
    world.close();
}

fn deliver_first_offer_asking_wake(world: &mut World, task: u64, first: u64, offer_branch: &[u8]) {
    let run = say(world, task, 182);
    assert_eq!(run.workspace.repositories[0].start, engine::ForgeStart::Commit(translate::commit(first)));
    let asks_wake = wire::OfferFacts { wake: true, ..offer_facts(wire::FinishHook::Same, Some(b"land"), None) };
    assert_eq!(
        deliver_as(world, &run, first, asks_wake),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(first) })
    );
    let offered = copy(world, task).offer.as_ref().expect("standing offer");
    assert_eq!((offered.number, offered.wake), (1, true));
    assert_eq!(
        offered.prompt.as_ref(),
        b"It lands after CI, once up to date. The chat wakes when it lands, or when it won't."
    );
    assert_eq!(world.fake.branch(REPO_PATH, offer_branch), Some(first));
}

fn assert_opened_offer(world: &World, task: u64, change: u64, offered: &forge_top::CopyOffer, offer_branch: &[u8]) {
    let change_task = live_task(world, change);
    assert_eq!(change_task.requester, tasks::Party::Person(1));
    assert_eq!(change_task.root, change);
    assert_eq!(change_task.numbers.budget, 100_000);
    assert!(matches!(change_task.funder, tasks::Funder::Pool { project: PROJECT, person: 1, .. }));
    let head = offered.commit;
    assert!(change_task.spec.parameters.contains(&tasks::Parameter::Number { name: 20, value: task }));
    assert!(change_task.spec.parameters.contains(&tasks::Parameter::Bytes { name: 10, value: offered.title.clone() }));
    assert!(change_task.spec.parameters.contains(&tasks::Parameter::Bytes {
        name: 19,
        value: [offer_branch, b":", &forge_top::commit_text(&head)].concat().into_boxed_slice(),
    }));
    assert_eq!(change_task.spec.words.as_ref(), b"The chat's edit\n\nChecked changes");
}

fn wait_landed(world: &mut World, channel: Token, task: u64, change: u64, commit: u64) {
    super::super::goal_landing::status(world, commit, raw::Check::Passed);
    world.tick_interval = skein_lib::Duration::from_secs(1);
    let mut reviewed = std::collections::BTreeSet::new();
    for _ in 0..BOUND {
        if copy(world, task).due.is_some() {
            break;
        }
        if let Some(run) = world
            .assigned
            .iter()
            .find(|run| {
                run.task != task
                    && !reviewed.contains(&run.task)
                    && test_access::core(world.root.test_engine())
                        .tasks
                        .task(run.task)
                        .is_some_and(|row| matches!(row.contract, tasks::Contract::Verdict { .. }))
            })
            .cloned()
        {
            reviewed.insert(run.task);
            let result = tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"Approved".as_slice().into(),
            };
            let answer = world.protocol.answer(
                channel,
                run.task,
                run.attempt,
                5,
                tasks::End::Finished { result, cancel_delegates: false },
                engine::Parts::none(),
            );
            world.send(answer);
        }
        world.tick();
    }
    assert!(
        copy(world, task).due.is_some(),
        "stuck change: {:?}; task {:?}",
        world.store.change(change).map(|row| (row.change.state, row.effect, row.effect_account, row.pending)),
        test_access::core(world.root.test_engine()).tasks.task(change).map(|row| (&row.phase, row.due_reason))
    );
}

fn replay_chat(
    world: &mut World,
    task: u64,
    change: u64,
    second: u64,
    base_id: skein_forge::api::Commit,
    copy_branch: &[u8],
) {
    let head = translate::commit(second);
    let onto = world.fake.branch(REPO_PATH, b"main").map(translate::commit).expect("landed base");
    assert_ne!(onto, base_id);
    assert_eq!(
        copy(world, task).change,
        Some(forge_top::CopyChange {
            wake: None,
            task: change,
            offer: 2,
            commit: Some(head),
            landed: true,
            onto: Some(onto)
        })
    );
    assert_eq!(copy(world, task).due, Some(forge_top::CopyDue::Replay { from: head, onto }));
    let run = say(world, task, 188);
    let item = &run.workspace.repositories[0];
    assert_eq!(item.start, engine::ForgeStart::Replay { branch: Box::from(copy_branch), from: head, onto });
    assert_eq!(
        world.ask_admission(
            (CHANNEL, task, run.attempt),
            wire::Admit {
                merge_base: None,
                finish_hook: false,
                documents_parent: None,
                claims: None,
                documents: None,
                tag: item.tag,
                branch: Box::from(copy_branch),
                expected: Some(head),
                commit: onto,
                offer: None,
                rewind: true,
            }
        ),
        Some(wire::Answer::Admitted)
    );
    let merged = world.fake.branch(REPO_PATH, b"main").expect("landed tip");
    assert_eq!(world.fake.branch(REPO_PATH, copy_branch), Some(second), "replay's lease");
    fake::reset_branch(&mut world.fake, &world.fake_env, REPO_PATH, copy_branch, merged, 1)
        .expect("replay rewinds under its lease");
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed { tag: item.tag, commit: onto, checked: false }])),
        replayed: skein_lib::List::uncapped(),
    };
    reply(world, &run, temper_engine_service_vocabulary::translate::parts(Some(left), None, None));
    for _ in 0..BOUND {
        if copy(world, task).due.is_none() {
            break;
        }
        world.tick();
    }
    assert_eq!((copy(world, task).base, copy(world, task).due), (onto, None));
}

#[test]
fn ordinary_chat_keeps_its_original_workspace() {
    let mut world = World::configured(true, true);
    world.adopt();
    world.send(protocol::hello(CHANNEL, Box::new([])));
    let ask = adoption_chat(&world);
    let run = assigned_chat(&mut world, 190, ask);
    let [item] = run.workspace.repositories.as_ref() else { panic!("one home") };
    assert_eq!(item.start, engine::ForgeStart::Base(b"main".as_slice().into()));
    assert_eq!(item.push.as_deref(), Some(format!("temper/{}/r{}", run.task, run.task).as_bytes()));
    assert_eq!(item.save.as_deref(), Some(format!("temper/{}/s{}", run.task, run.task).as_bytes()));
    assert!(run.workspace.documents.is_none());
    assert!(item.copy.is_none() && item.pin.is_none());
    world.work_answers = Some(Vec::new());
    let request =
        forge_top::AcceptOffer { project: PROJECT, task: run.task, offer: 1, budget: forge_top::OpenBudget::AsAllowed };
    assert_eq!(
        application(&mut world, 189, 189, Application::AcceptOffer(request)),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: run.task,
            offer: 1,
            reason: forge_top::LandRefusal::NoCopy,
        })
    );
    park_chat(&mut world, &run);
    world.close();
}

#[test]
fn finish_is_placed_only_with_kind_five_and_keeps_the_offer_replaced_while_waiting() {
    use wire::Record as _;
    let mut world = adopted(unadopted().with_finish_job());
    host_stock(&mut world); // This worker does not declare finish.
    let (task, _, _) = started(begin_chat(&mut world, 191, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    let copy_branch = run.workspace.repositories[0].push.clone().unwrap();
    let first = world.run_push_edit(&run, &copy_branch, b"chat.txt", b"checked by other", 1);
    deliver(&mut world, &run, first, wire::FinishHook::Other);
    let offer = copy(&world, task).offer.clone().unwrap();
    let request = accept_request(task, 1);
    let outcome = application(&mut world, 192, 192, Application::AcceptOffer(request));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = outcome else {
        panic!("opening from finish other: {outcome:?}");
    };
    let pinned = world.store.change(change).unwrap().opened_source.unwrap();
    assert_eq!((pinned.at, pinned.finish), (Some(offer.commit), Some(offer.base)));
    let branch = format!("temper/{change}/c{change}").into_bytes();
    let next = say(&mut world, task, 193);
    let second = world.run_push_edit(&next, &copy_branch, b"chat.txt", b"a later offer", 1);
    deliver(&mut world, &next, second, wire::FinishHook::None);
    assert_eq!(copy(&world, task).offer.as_ref().unwrap().number, 2);
    assert_eq!(world.fake.branch(REPO_PATH, &pinned.branch), Some(second));
    assert_eq!(world.fake.branch(REPO_PATH, &branch), None);
    assert!(world.jobs.is_empty(), "the first worker did not declare kind five");
    let other =
        application(&mut world, 194, 194, Application::AcceptOffer(forge_top::AcceptOffer { offer: 2, ..request }));
    assert_eq!(
        other,
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 2,
            reason: forge_top::LandRefusal::Busy { change },
        })
    );
    let capable = Token::new(8);
    let bound = temper_engine_service_vocabulary::limits::finish_bound();
    let mut hello = protocol::hello_with(capable, 0, 2, stock_bounds(), Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: declared, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    declared.jobs = Box::new([bound]);
    world.send(protocol::lost(CHANNEL));
    world.send(hello);
    for _ in 0..BOUND {
        if !world.jobs.is_empty() {
            break;
        }
        world.tick();
    }
    let [job] = world.jobs.as_slice() else {
        let delegate = world.store.change(change).and_then(|row| row.delegate);
        let core = test_access::core(world.root.test_engine());
        let job = delegate.as_ref().map(|(job, _)| *job);
        let task = job.and_then(|job| core.tasks.task(job));
        panic!(
            "finish: {delegate:?}, job={:?}, worker={:?}, refusal={:?}",
            task.map(|row| (&row.phase, &row.run().expect("hosted fixture").invalid_result)),
            core.fleet.channel_worker(capable),
            job.and_then(|job| core.fleet.job_refusal(Token::new(job), bound, None))
        );
    };
    assert_eq!(job.kind, bound.kind);
    let spec = wire::JobSpec::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).unwrap();
    let request = wire::FinishRequest::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&spec.request)).unwrap();
    assert_eq!(request, wire::FinishRequest { hook: true, push: false });
    let [item] = world.job_workspaces[&job.run.raw()].repositories.as_ref() else { panic!("one home") };
    assert_eq!(item.start, engine::ForgeStart::Commit(offer.commit));
    assert_eq!(item.pin, Some(offer.base));
    assert_eq!(world.fake.branch(REPO_PATH, &branch), None);
    let result = wire::FinishAnswer::Passed(wire::Pushed { commit: None }).encode(&wire::CEILINGS).unwrap();
    let answer = world.protocol.answer_job(
        capable,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } },
    );
    world.send(answer);
    for _ in 0..BOUND {
        if world.fake.branch(REPO_PATH, &branch).is_some() {
            break;
        }
        world.tick();
    }
    assert_eq!(world.fake.branch(REPO_PATH, &branch), Some(first));
    wait_landed(&mut world, capable, task, change, first);
    let retired = copy(&world, task).offer.as_ref().expect("later offer");
    assert_eq!((retired.number, retired.state), (2, forge_top::CopyOfferState::Retired));
    let retired_call =
        forge_top::AcceptOffer { project: PROJECT, task, offer: 2, budget: forge_top::OpenBudget::AsAllowed };
    assert_eq!(
        application(&mut world, 195, 195, Application::AcceptOffer(retired_call)),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 2,
            reason: forge_top::LandRefusal::Retired
        })
    );
    world.close();
}

const IDLE_SECONDS: u32 = 3_600;

fn copies_with_settings_owner() -> World {
    let owner = forge_top::user_key(1, 7_u64);
    adopted(unadopted().with_settings_owner(&owner))
}

fn change_copy_idle_span(world: &mut World, seconds: u32) {
    let body = format!("[landing]\ncopy_idle_ask_seconds = {seconds}\n");
    world.advance_home_file(temper_protocol_temper_dir::LANDING_TOML, body.as_bytes());
}

pub(crate) fn chat_request() -> StartChat {
    StartChat {
        project: PROJECT,
        words: b"Fix a typo in the docs".as_slice().into(),
        budget: None,
        deadline: None,
        llm: None,
        after: Box::new([]),
    }
}

fn ask_temper(world: &World, words: &[u8]) -> people::PartyIntent {
    let mut ask = world.chat(PROJECT, words);
    let Some(Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) = ask.ops.get_mut(0) else {
        unreachable!("chat creation")
    };
    // Ask temper still has a non-copy chat, on stock charter 11.
    batch[0].executor = people::TaskExecutor::Agent { charter: 11 };
    batch[0].flags.ended_by = people::EndedBy::Requester;
    batch[0].wake = None;
    ask
}

fn ordinary_start(world: &mut World, key: u8) -> u64 {
    let before = test_access::core(world.root.test_engine()).tasks.view_tasks().len();
    let ask = ask_temper(world, b"Explain how our work runs");
    let outcome = milestones::ask(world, key, ask);
    let people::Outcome::Created { first, .. } = outcome else { panic!("Ask temper did not start: {outcome:?}") };
    let live = test_access::core(world.root.test_engine()).tasks.view_tasks();
    assert_eq!(live.len(), before + 1, "non-copy chat starts");
    assert!(world.root.forge().copy(first).is_none());
    first
}

#[test]
fn copy_start_uses_the_live_per_person_cap_and_ignores_ask_temper() {
    use jig_domain_core::settings::Override;
    use temper_engine_domain_world::kinds;

    let owner = forge_top::user_key(1, 7_u64);
    let mut configured = unadopted();
    configured.env.limits.forge.live_copies_per_person = 2;
    let mut world = adopted(configured.with_settings_owner(&owner));
    host_stock(&mut world);
    let ordinary = ordinary_start(&mut world, 193);
    let (first, _, _) = started(begin_chat(&mut world, 194, chat_request()), b"chat");
    let run = first_turn(&mut world, first);
    reply(&mut world, &run, engine::Parts::none());
    let mut waiting = chat_request();
    waiting.after = Box::new([ordinary]);
    let (second, _, _) = started(begin_chat(&mut world, 195, waiting), b"chat");
    world.until(Until::Ready);
    assert_eq!(live_task(&world, second).phase, tasks::Phase::Waiting);
    assert!(world.root.forge().copy(second).is_none(), "the admitted recipe counts before its refs exist");
    let holders = world.root.forge().copy_holders(PROJECT, world.env.limits.forge.name_bytes);
    assert!(holders.iter().any(|holder| holder.task == second && holder.phase == tasks::Phase::Waiting));
    let before = test_access::core(world.root.test_engine()).tasks.view_tasks();
    let writes = world.writes.len();
    let response = begin_chat(&mut world, 196, chat_request());
    assert_eq!(
        response,
        ApplicationAnswer::Work(WorkOutcome::Refused {
            words: format!(
                "you have 2 live copies in project 1, at most 2 (forge.live_copies_per_person): tasks {first}, {second}"
            )
            .into_bytes()
            .into_boxed_slice(),
        })
    );
    assert_eq!(test_access::core(world.root.test_engine()).tasks.view_tasks(), before, "the refusal makes no task");
    assert_eq!(world.writes.len(), writes, "the refusal makes no ref");
    ordinary_start(&mut world, 197);
    kinds::commit_limits(
        &mut world,
        198,
        &[Override {
            name: b"forge.live_copies_per_person".as_slice().into(),
            value: 3,
            reason: b"room for one more copy".as_slice().into(),
        }],
    );
    world.env.limits.forge.live_copies_per_person = 3;
    world.send(engine::Event::LimitsRaised);
    started(begin_chat(&mut world, 199, chat_request()), b"chat");
    world.close();
}

fn jump(world: &mut World, seconds: u64) {
    world.jump(skein_lib::Duration::from_secs(seconds));
    world.until(Until::Ready);
}

fn ask_revision(world: &World, task: u64, since: Wall) -> u64 {
    let row = live_task(world, task);
    let tasks::Phase::Held {
        why: tasks::Hold::Waited,
        was: tasks::Was::Active(tasks::Active::Idle),
        source: Some(source),
    } = &row.phase
    else {
        panic!("idle copy not asked: {:?}, as of {:?}, idle since {since:?}", row.phase, world.env.wall)
    };
    let tasks::HoldSource::Account { words, entry: None, .. } = source.as_ref() else { panic!("account source") };
    let minute = since.utc_second();
    let minute = std::str::from_utf8(&minute[..16]).expect("UTC timestamp is ASCII");
    assert_eq!(
        words.as_ref(),
        format!("Idle since {minute}Z: release it to keep it, or cancel it to close it.").as_bytes()
    );
    row.revisions.hold
}

fn park_copy(world: &mut World, key: u8) -> u64 {
    host_stock(world);
    let (task, _, _) = started(begin_chat(world, key, chat_request()), b"chat");
    let run = first_turn(world, task);
    reply(world, &run, engine::Parts::none());
    task
}

#[test]
fn an_idle_copy_asks_again_after_release_and_closes_only_on_cancel() {
    let mut world = copies_with_settings_owner();
    change_copy_idle_span(&mut world, IDLE_SECONDS);
    let task = park_copy(&mut world, 198);
    let since = live_task(&world, task).phase_since;
    let hour = u64::from(IDLE_SECONDS);
    jump(&mut world, hour / 2);
    world.drain_cut();
    world.restart_same();
    world.sign_in();
    assert_eq!(live_task(&world, task).phase_since, since);
    assert_eq!(live_task(&world, task).phase, tasks::Phase::Active(tasks::Active::Idle), "half the span is not due");
    jump(&mut world, hour);
    let first = ask_revision(&world, task, since);
    let row = live_task(&world, task);
    assert!(
        matches!(row.escalation, tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(holder), .. }
        if row.requester == tasks::Party::Person(holder)),
        "the first hold reaches its person: {:?}",
        row.escalation
    );
    world.drain_cut();
    world.restart_same();
    world.sign_in();
    jump(&mut world, hour + 1);
    assert_eq!(ask_revision(&world, task, since), first, "a held span is not asked twice");

    let starts = world.assigned.len();
    review_person(
        &mut world,
        199,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Release { task, revision: first, again: None },
        ),
    );
    world.until(Until::Ready);
    let row = live_task(&world, task);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    let released = row.phase_since;
    assert!(released > since);
    assert_eq!(world.assigned.len(), starts, "release starts no turn");
    jump(&mut world, hour / 2);
    assert_eq!(live_task(&world, task).phase, tasks::Phase::Active(tasks::Active::Idle), "the fresh span is not due");
    jump(&mut world, hour + 1);
    let second = ask_revision(&world, task, released);
    assert!(second > first);
    for branch in [format!("temper/{task}/p{task}"), format!("temper/{task}/o{task}")] {
        assert!(world.fake.branch(REPO_PATH, branch.as_bytes()).is_some(), "neither hold deletes a ref");
    }
    cancel_task(&mut world, task);
    for branch in [format!("temper/{task}/p{task}"), format!("temper/{task}/o{task}")] {
        assert_eq!(world.fake.branch(REPO_PATH, branch.as_bytes()), None);
    }
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(task))));
    world.close();
}

#[test]
fn a_shorter_project_idle_bound_applies_to_both_standing_copy_refs() {
    const DAY: u32 = 86_400;
    let mut world = copies_with_settings_owner();
    let task = park_copy(&mut world, 198);
    let row = live_task(&world, task);
    let since = row.phase_since.max(row.last_activity);
    let assert_bounds = |world: &World, days: u32| {
        for marker in ['p', 'o'] {
            let branch = format!("temper/{task}/{marker}{task}");
            let holding = live_task(world, task).holdings.iter().find(|holding| match holding {
                tasks::Holding::Write { resource, .. } => {
                    resource.path.last().is_some_and(|part| part.as_ref() == branch.as_bytes())
                }
                tasks::Holding::Slot { .. } => false,
            });
            let Some(tasks::Holding::Write { idle_bound: Some(bound), .. }) = holding else {
                panic!("idle bound for {branch}");
            };
            assert_eq!(bound.span, skein_lib::Duration::from_secs(u64::from(days * DAY)), "{branch}");
        }
    };
    assert_bounds(&world, 3);
    jump(&mut world, u64::from(DAY / 2));
    change_copy_idle_span(&mut world, DAY);
    assert_bounds(&world, 1);
    let at = since.as_nanos() + skein_lib::Duration::from_secs(u64::from(DAY)).as_nanos();
    let before = at - skein_lib::Duration::from_secs(1).as_nanos();
    let to_before = skein_lib::Duration::from_nanos(before - world.env.wall.as_nanos());
    world.jump(to_before);
    world.until(Until::Ready);
    assert_eq!(live_task(&world, task).phase, tasks::Phase::Active(tasks::Active::Idle));
    jump(&mut world, 1);
    ask_revision(&world, task, since);
    world.close();
}

fn host_chat_and_finish(world: &mut World) {
    let mut hello = protocol::hello_with(CHANNEL, 0, 3, stock_bounds(), Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: declared, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello");
    };
    declared.jobs = Box::new([temper_engine_service_vocabulary::limits::finish_bound()]);
    world.send(hello);
}

fn held_chat() -> (World, u64, u64, u64) {
    held_chat_in(unadopted())
}

fn held_chat_in(world: World) -> (World, u64, u64, u64) {
    let (world, holder, change, commit, _) = held_chat_with_handover(world, false);
    (world, holder, change, commit)
}

fn held_chat_with_handover(world: World, handover: bool) -> (World, u64, u64, u64, Option<u64>) {
    let mut world = adopted(world.with_finish_job());
    host_chat_and_finish(&mut world);
    let (holder, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let mut run = first_turn(&mut world, holder);
    let watched = if handover {
        multiple::deliver_exit(&mut world, &run, b"change", b"Related work");
        let request = forge_top::AcceptOffer {
            project: PROJECT,
            task: holder,
            offer: 1,
            budget: forge_top::OpenBudget::Amount(3_000),
        };
        let answer = application(&mut world, 180, 180, Application::AcceptOffer(request));
        let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, .. }) = answer else {
            panic!("a related handover: {answer:?}");
        };
        assert_eq!(live_task(&world, task).requester, tasks::Party::Task(holder));
        world.until(Until::Ready);
        run = say(&mut world, holder, 190);
        Some(task)
    } else {
        None
    };
    let offset = u32::from(handover);
    let copy_branch = run.workspace.repositories[0].push.clone().expect("copy ref");
    let mut commit = 0;
    for (number, words) in [(1, b"edit 1"), (2, b"edit 2"), (3, b"edit 3")] {
        commit = world.run_push_edit(&run, &copy_branch, b"chat.txt", words, 1);
        assert_eq!(
            deliver_saved(&mut world, &run, commit),
            wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
        );
        assert_eq!(copy(&world, holder).offer.as_ref().expect("standing repair offer").number, number + offset);
        if number != 3 {
            run = say(&mut world, holder, 181 + u8::try_from(number).expect("three offers"));
        }
    }
    super::super::goal_landing::status(&mut world, commit, raw::Check::Failed);
    let request = forge_top::AcceptOffer {
        project: PROJECT,
        task: holder,
        offer: 3 + offset,
        budget: forge_top::OpenBudget::Amount(100_000),
    };
    let answer = application(&mut world, 186, 186, Application::AcceptOffer(request));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("initial landing: {answer:?}")
    };
    wait_repair_hold(&mut world, holder, change, commit);
    (world, holder, change, commit, watched)
}

fn wait_repair_hold(world: &mut World, holder: u64, change: u64, commit: u64) {
    world.tick_interval = skein_lib::Duration::from_secs(1);
    let mut reviewed = std::collections::BTreeSet::new();
    for _ in 0..BOUND {
        if copy(world, holder).due.is_some() && matches!(live_task(world, change).phase, tasks::Phase::Held { .. }) {
            break;
        }
        if let Some(review) = world
            .assigned
            .iter()
            .find(|run| {
                run.task != holder
                    && !reviewed.contains(&run.task)
                    && test_access::core(world.root.test_engine())
                        .tasks
                        .task(run.task)
                        .is_some_and(|row| matches!(row.contract, tasks::Contract::Verdict { .. }))
            })
            .cloned()
        {
            reviewed.insert(review.task);
            let result = tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"Approved".as_slice().into(),
            };
            let answer = world.protocol.answer(
                CHANNEL,
                review.task,
                review.attempt,
                0,
                tasks::End::Finished { result, cancel_delegates: false },
                engine::Parts::none(),
            );
            world.send(answer);
        }
        world.tick();
    }
    let row = world.store.change(change).expect("handed change");
    let change::State::Held { hold, .. } = &row.change.state else { panic!("no copy hold: {:?}", row.change.state) };
    assert_eq!(hold.cause, change::Cause::Copy { holder });
    assert_eq!(row.change.repairs, 0);
    let head = translate::commit(commit);
    assert_eq!(copy(world, holder).due, Some(forge_top::CopyDue::Repair { change, head }));
    assert!(
        matches!(
            live_task(world, change).escalation,
            tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(1), .. }
        ),
        "the person hears the hold"
    );
    assert!(
        matches!(live_task(world, holder).phase, tasks::Phase::Active(tasks::Active::Idle)),
        "kept news must not wake it"
    );
}

#[test]
fn chat_repairs_its_held_change_with_offer_four() {
    let (mut world, holder, change, red) = held_chat();
    let head = translate::commit(red);
    let run = say(&mut world, holder, 187);
    assert_eq!(
        run.messages.iter().filter(|word| word.words.starts_with(format!("Change {change}:").as_bytes())).count(),
        1
    );
    let copy_branch = run.workspace.repositories[0].push.clone().expect("held branch");
    assert_eq!(
        run.workspace.repositories[0].start,
        engine::ForgeStart::Merge { branch: copy_branch.clone(), base: head }
    );
    let repaired = world.run_push_edit(&run, &copy_branch, b"chat.txt", b"fixed", 1);
    let facts = wire::OfferFacts { wake: true, ..offer_facts(wire::FinishHook::Other, Some(b"land"), None) };
    deliver_as(&mut world, &run, repaired, facts);
    let offer = copy(&world, holder).offer.as_ref().expect("standing repair offer");
    assert_eq!(offer.number, 4);
    assert_eq!(offer.repairs, Some(forge_top::CopyRepair { change, head }));
    let request =
        forge_top::AcceptOffer { project: PROJECT, task: holder, offer: 4, budget: forge_top::OpenBudget::AsAllowed };
    let answer = ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change });
    assert_eq!(application(&mut world, 188, 188, Application::AcceptOffer(request)), answer);
    assert_eq!(application(&mut world, 188, 189, Application::AcceptOffer(request)), answer);
    let old = copy(&world, holder).change.unwrap();
    assert_eq!(old.wake, None, "accepting a repair does not yet change the link");
    assert!(world.store.change(change).unwrap().copy_update.as_ref().expect("accepted update").wake);
    let applying = world.env.wall;
    finish_repair(&mut world, red, repaired, true);
    for _ in 0..BOUND {
        if copy(&world, holder).due.is_none() {
            break;
        }
        world.tick();
    }
    assert_eq!(copy(&world, holder).due, None);
    let linked = copy(&world, holder).change.expect("copy repair story fixture");
    assert_eq!((linked.offer, linked.commit), (4, Some(translate::commit(repaired))));
    assert!((applying..=world.env.wall).contains(&linked.wake.expect("repair took wake at apply")));
    assert_eq!(
        copy(&world, holder).offer.as_ref().expect("standing repair offer").state,
        forge_top::CopyOfferState::Landed
    );
    wait_landed(&mut world, CHANNEL, holder, change, repaired);
    assert!(matches!(copy(&world, holder).due, Some(forge_top::CopyDue::Replay { .. })));
    assert_eq!(world.merges, 1);
    world.close();
}

fn finish_repair(world: &mut World, red: u64, repaired: u64, hook: bool) {
    use wire::Record as _;
    let head = translate::commit(red);
    for _ in 0..BOUND {
        if world.jobs.iter().any(|job| job.kind == jig_domain_link::JobKind(5)) {
            break;
        }
        world.tick();
    }
    let position =
        world.jobs.iter().position(|job| job.kind == jig_domain_link::JobKind(5)).expect("repair finish job");
    let job = world.jobs.remove(position);
    let spec = wire::JobSpec::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&job.spec))
        .expect("copy repair story fixture");
    let request = wire::FinishRequest::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&spec.request))
        .expect("copy repair story fixture");
    assert_eq!(request, wire::FinishRequest { hook, push: true });
    let [item] = world.job_workspaces[&job.run.raw()].repositories.as_ref() else { panic!("one home") };
    let branch = item.push.clone().expect("change destination");
    assert_eq!(item.expected, Some(head));
    assert_eq!(item.start, engine::ForgeStart::Commit(translate::commit(repaired)));
    assert_eq!(world.fake.branch(REPO_PATH, &branch), Some(red));
    // Finish spends its assigned lease; unlike other writable jobs it sends no Admit.
    let answer = world.external_at(
        REPO_PATH,
        1,
        raw::Op::Git(raw::Git::PushWithLease { branch, commit: repaired, expected: red }),
    );
    assert_eq!(answer, raw::Answer::Pushed(raw::Pushed::Pushed));
    let result = wire::FinishAnswer::Passed(wire::Pushed { commit: Some(translate::commit(repaired)) })
        .encode(&wire::CEILINGS)
        .expect("copy repair story fixture");
    let ending = host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } };
    let answer = world.protocol.answer_job(CHANNEL, job.run.raw(), job.attempt.raw(), ending);
    world.send(answer);
}

#[test]
fn cancelling_a_copys_holder_returns_the_held_change_to_temper() {
    let (mut world, holder, change, _) = held_chat();
    cancel_task(&mut world, holder);
    for _ in 0..BOUND {
        if world.store.change(change).is_some_and(|row| matches!(row.delegate, Some((_, change::Delegate::Repair(_)))))
        {
            break;
        }
        world.tick();
    }
    let row = world.store.change(change).expect("retained change");
    assert!(matches!(row.delegate, Some((_, change::Delegate::Repair(_)))), "{:?}", row.change.state);
    assert_eq!(row.change.repairs, 1);
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Subscription {
        task: holder,
        topic: forge_top::Topic::Copy { holder }
    })));
    world.close();
}

#[test]
fn releasing_a_copy_hold_wakes_it_and_a_stale_push_supersedes_its_offer() {
    use wire::Record as _;
    let (mut world, holder, change, red) = held_chat();
    let starts = world.assigned.len();
    let revision = live_task(&world, change).revisions.hold;
    review_person(
        &mut world,
        187,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Release { task: change, revision, again: None },
        ),
    );
    for _ in 0..BOUND {
        if world.assigned.get(starts).is_some() {
            break;
        }
        world.tick();
    }
    let run = world.assigned.get(starts).expect("release wakes the holder").clone();
    assert_eq!(run.task, holder);
    assert_eq!(
        run.messages
            .iter()
            .filter(|word| word
                .words
                .starts_with(format!("Person 1 asks you to repair change {change} at ").as_bytes()))
            .count(),
        1
    );
    let copy_branch = run.workspace.repositories[0].push.clone().expect("held branch");
    let commit = world.run_push_edit(&run, &copy_branch, b"chat.txt", b"repair offered", 1);
    let offer = admit_delivery(&mut world, &run, commit, offer_facts(wire::FinishHook::Same, Some(b"land"), None));
    assert!(!offer.standing, "the repair makes a new offer");
    let parts = offer_parts(&mut world, &run, commit);
    // Offering a repair is not yet acceptance. The repair holding was heard,
    // but remains owed when the holder parks.
    send_reply(&mut world, &run, b"Here is the work", tasks::End::Parked, parts);
    wait_offer(&mut world, holder, offer.number, translate::commit(commit));
    let next = reviews::next_assignment(&mut world, starts + 1);
    assert_eq!(next.task, holder);
    let reminder = format!("You heard repair of change {change} and left it: settle it or defer it.");
    assert!(next.messages.iter().any(|entry| {
        entry.kind == tasks::MessageKind::HoldingReminder && entry.words.as_ref() == reminder.as_bytes()
    }));
    reply(&mut world, &next, engine::Parts::none());
    let request =
        forge_top::AcceptOffer { project: PROJECT, task: holder, offer: 4, budget: forge_top::OpenBudget::AsAllowed };
    assert_eq!(
        application(&mut world, 188, 188, Application::AcceptOffer(request)),
        ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change })
    );
    for _ in 0..BOUND {
        if world.jobs.iter().any(|job| job.kind == jig_domain_link::JobKind(5)) {
            break;
        }
        world.tick();
    }
    let position =
        world.jobs.iter().position(|job| job.kind == jig_domain_link::JobKind(5)).expect("repair finish job");
    let job = world.jobs.remove(position);
    let item = &world.job_workspaces[&job.run.raw()].repositories[0];
    let branch = item.push.clone().expect("held branch");
    assert_eq!(item.expected, Some(translate::commit(red)));
    let moved = fake::advance(&mut world.fake, &world.fake_env, REPO_PATH, &branch, b"other", b"new head", 2)
        .expect("outside write wins the lease");
    let result = wire::FinishAnswer::Stale.encode(&wire::CEILINGS).expect("copy repair story fixture");
    let ending = host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } };
    let answer = world.protocol.answer_job(CHANNEL, job.run.raw(), job.attempt.raw(), ending);
    world.send(answer);
    let due = Some(forge_top::CopyDue::Repair { change, head: translate::commit(moved) });
    for _ in 0..BOUND {
        if copy(&world, holder).due == due {
            break;
        }
        world.tick();
    }
    assert_eq!(copy(&world, holder).due, due);
    let row = world.store.change(change).expect("copy repair story fixture");
    let change::State::Held { hold, .. } = row.change.state else { panic!("stale offer holds again") };
    assert_eq!(hold.cause, change::Cause::Copy { holder });
    assert!(hold.words.starts_with(b"Change moved"));
    assert_eq!(
        application(&mut world, 189, 189, Application::AcceptOffer(request)),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: holder,
            offer: 4,
            reason: forge_top::LandRefusal::HeadMoved { change }
        })
    );
    world.close();
}

#[test]
fn changing_only_wake_makes_a_new_offer_for_the_same_commit_and_documents() {
    use super::super::work_documents::{edit, save};
    let mut world = world();
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    let documents =
        save(&mut world, &run, None, b"draft.md", b"Checked draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy ref");
    let commit = world.run_push_edit(&run, branch, b"chat.txt", b"checked offer", 1);
    let mut facts = offer_facts(wire::FinishHook::Same, Some(b"land"), None);
    let first = admit_delivery(&mut world, &run, commit, facts.clone());
    assert_eq!((first.number, first.standing), (1, false));
    push_admitted_offer(&mut world, &run, commit, first.number);
    assert!(!copy(&world, task).offer(1).unwrap().wake);

    let run = say(&mut world, task, 182);
    facts.wake = true;
    let second = admit_delivery(&mut world, &run, commit, facts.clone());
    assert_eq!((second.number, second.standing), (2, false));
    push_admitted_offer(&mut world, &run, commit, second.number);
    let row = copy(&world, task);
    assert!(row.offer(1).is_none());
    let offered = row.offer(2).unwrap();
    assert_eq!(
        (offered.commit, offered.documents, offered.wake),
        (translate::commit(commit), Some(translate::commit(documents)), true)
    );

    let run = say(&mut world, task, 183);
    let same = admit_delivery(&mut world, &run, commit, facts);
    assert_eq!((same.number, same.standing), (2, true));
    reply(&mut world, &run, engine::Parts::none());
    assert_eq!(copy(&world, task).next_offer, 3);
    let accepting = world.env.wall;
    let answer = application(&mut world, 184, 184, Application::AcceptOffer(accept_request(task, 2)));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("land the new offer: {answer:?}");
    };
    let linked = copy(&world, task).change.unwrap();
    assert_eq!((linked.task, linked.offer, linked.commit), (change, 2, Some(translate::commit(commit))));
    assert!((accepting..=world.env.wall).contains(&linked.wake.expect("the new offer asked to wake")));
    world.close();
}

#[test]
fn an_offer_pins_the_documents_head_its_delivery_checked() {
    use super::super::work_documents::{edit, save};
    let mut world = world();
    host_stock(&mut world);
    let (task, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let run = first_turn(&mut world, task);
    let initial =
        save(&mut world, &run, None, b"draft.md", b"Checked draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    let item = &run.workspace.repositories[0];
    let branch = item.push.as_ref().expect("copy ref");
    let commit = world.run_push_edit(&run, branch, b"chat.txt", b"checked offer", 1);
    let base = copy(&world, task).base;
    let offer_ref = &item.copy.as_ref().unwrap().offer;
    let expected = world.fake.branch(REPO_PATH, offer_ref).expect("offer ref");
    assert_eq!(
        ask_offer(&mut world, &run, commit, offer_facts(wire::FinishHook::Other, Some(b"land"), Some(HOOK))),
        Some(wire::Answer::Offered(wire::Offered { number: 1, way: Some(b"land".as_slice().into()), standing: false }))
    );

    // The observation may come later than the next documents save.
    let later = save(
        &mut world,
        &run,
        Some(initial),
        b"draft.md",
        b"Later draft\n",
        edit(b"draft.md", wire::DocumentEdit::Changed),
    );
    assert_ne!(initial, later);
    assert_eq!(
        world.external_at(
            REPO_PATH,
            1,
            raw::Op::Git(raw::Git::Push { branch: offer_ref.clone(), commit, expected: Some(expected) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed {
            tag: item.tag,
            commit: translate::commit(commit),
            checked: true,
        }])),
        replayed: skein_lib::List::uncapped(),
    };
    reply(&mut world, &run, temper_engine_service_vocabulary::translate::parts(Some(left), None, None));
    for _ in 0..BOUND {
        if copy(&world, task).offer.as_ref().is_some_and(|offer| offer.commit == translate::commit(commit)) {
            break;
        }
        world.tick();
    }
    let offer = copy(&world, task).offer.as_ref().expect("settled offer");
    assert_eq!(
        (offer.commit, offer.base, offer.documents, offer.hook.as_deref(), offer.finish),
        (translate::commit(commit), base, Some(translate::commit(initial)), Some(HOOK), forge_top::FinishHook::Other)
    );
    world.close();
}

#[test]
fn a_repair_yes_is_held_until_the_chat_closes() {
    let (mut world, holder, change, red) = held_chat();
    let revision = live_task(&world, change).revisions.hold;
    let run = assigned_chat(
        &mut world,
        187,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Release { task: change, revision, again: None },
        ),
    );
    assert_eq!(run.task, holder);
    let subject = format!("repair of change {change}");
    let kept = copy(&world, holder).repair_holding.as_ref().expect("the yes starts a holding");
    assert_eq!(kept.holding.generation, 1);
    assert_eq!(kept.holding.state, forge_top::HoldingState::Delivered);
    let head = String::from_utf8(forge_top::commit_text(&translate::commit(red)).into_vec()).unwrap();
    assert!(kept.line.starts_with(format!("Person 1 asks you to repair it at {head}: ").as_bytes()));
    assert!(
        run.messages.iter().any(|entry| entry
            .words
            .starts_with(format!("Person 1 asks you to repair change {change} at ").as_bytes()))
    );
    assert_eq!(live_task(&world, holder).connector_holdings()[0].subject.as_ref(), subject.as_bytes());

    world.scripted_read_inbox(&run);
    let kept = copy(&world, holder).repair_holding.as_ref().unwrap();
    let forge_top::HoldingState::Heard { attempt, at } = kept.holding.state else {
        panic!("the fence owes the repair")
    };
    assert_eq!(u64::from(attempt), run.attempt);
    assert!(at >= kept.holding.since);
    assert_eq!(kept.holding.due, None);

    let input =
        format!(r#"{{"form":"defer","holding":"{subject}","words":"waiting for checks","until":{{"task":{holder}}}}}"#);
    super::super::question_deferrals::host_write(&mut world, &run, b"message", input, 1);
    assert_eq!(
        copy(&world, holder).repair_holding.as_ref().unwrap().holding.state,
        forge_top::HoldingState::Deferred {
            until: tasks::DeferUntil::Task { task: holder },
            words: b"waiting for checks".as_slice().into()
        }
    );
    let turns = live_task(&world, holder).turn();
    super::super::park_after_turn(&mut world, &run, None, turns);
    cancel_task(&mut world, holder);
    for _ in 0..BOUND {
        world.tick();
        if !world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(holder))) {
            break;
        }
    }
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(holder))));
    world.close();
}

#[test]
fn a_copy_signal_is_merged_then_an_unheard_repair_is_raised_on_its_read() {
    let (mut world, holder, change, _) = held_chat();
    world.send(protocol::lost(CHANNEL));
    world.until(Until::Ready);
    let revision = live_task(&world, change).revisions.hold;
    review_person(
        &mut world,
        187,
        people::PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            Op::Release { task: change, revision, again: None },
        ),
    );
    world.until(Until::Ready);
    let kept = copy(&world, holder).repair_holding.as_ref().unwrap().holding.clone();
    let signal = format!("You hold 1 item not heard yet: repair of change {change}.");
    let signal_inbox = |world: &World| {
        live_task(world, holder).inbox.iter().find(|word| word.words.as_ref() == signal.as_bytes()).cloned()
    };
    assert!(signal_inbox(&world).is_none());
    let first = kept.due.unwrap();
    let advance = |world: &mut World, wall: skein_lib::Wall| {
        let delta = skein_lib::Duration::from_nanos(wall.as_nanos() - world.env.wall.as_nanos());
        world.advance_to(world.env.now.saturating_add(delta));
        world.until(Until::Ready);
    };
    advance(&mut world, first);
    let signalled = signal_inbox(&world).expect("first copy-topic signal");
    let mut inspection = skein_world::inspect::Inspection::new("engine", temper_engine_inspect::KINDS);
    temper_engine_inspect::inspect(&world.root, &mut inspection);
    let wait = inspection
        .waits()
        .iter()
        .find(|wait| wait.waiter == format!("task {change}") && wait.kind == "change: waiting for copy repair")
        .expect("a live copy-repair wait");
    assert_eq!(wait.bound, None, "no forge stall while the change waits on its copy");
    assert!(wait.wakes.contains(&skein_world::inspect::Wake::Party(format!("person of copy holder {holder}"))));
    assert!(!signalled.each);
    assert!(matches!(signalled.kind, tasks::MessageKind::News { class: tasks::NewsClass::Wakes, .. }));
    let next = copy(&world, holder).repair_holding.as_ref().unwrap().holding.due.unwrap();
    advance(&mut world, next);
    assert_eq!(signal_inbox(&world), Some(signalled.clone()), "an identical pending signal is not numbered again");
    let raise = skein_lib::Wall::from_nanos(kept.since.as_nanos() + 6 * 60 * 60 * 1_000_000_000);
    advance(&mut world, raise);
    let raised = &copy(&world, holder).repair_holding.as_ref().unwrap().holding;
    assert!(raised.raised);
    assert_eq!(raised.due, None);
    assert_eq!(signal_inbox(&world), Some(signalled));
    watch_copy(&mut world, holder);
    let read = watched_copy(&mut world);
    let held = read.repair_holding.as_ref().expect("the copy record projects delivery");
    assert_eq!((held.task, held.generation, held.since, held.raised), (holder, 1, kept.since.as_nanos(), true));
    assert_eq!(held.state, temper_client_protocol_wire::v1::FindingHoldingState::Delivered);
    world.close();
}
