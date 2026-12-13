//! Rules cover a change's own diff at its judged head, and a sign-off waits outside the queue
//! (temper/docs/design/domain/forge/change/gates.md, 2; queues.md; change/questions.md, 2).
//! A turn takes its matching branch rule from the home (temper/docs/design/domain/landing-settings.md, 1.5).
//! The stock's rule 1 has no gate and no approvals
//! (temper/docs/design/protocol/configuration/stock-settings.md, 1), so the gates these
//! stories wait on are declared in their home's landing file
//! (temper/docs/design/protocol/landing-file.md, 2).
use super::approval_identity::{approvals_of, forge_with_only_temper, post_approval, post_approval_read, settle};
use super::landing::task_row;
use super::landing_file::EVERY_LANDING_REVIEW;
use super::light_rules::change_row;
use super::update_first::{finish, status};
use super::*;
use temper_engine_domain_forge_change::{Delegate, State, Status, Way};
use temper_engine_domain_world::forge_routes::{
    ChangeOwner, change_method_with, host_change_owner, start_change_owner,
};

const WATCHER: Token = Token::new(990);
const TURN_FILE: &[u8] = br"
[landing]
by = 'turn'
[[rules]]
pattern = { segments = ['forge', 'forge.example', 'org', 'repo', 'branch'], last = 'exact', value = 'main' }
enforce = true
ci = true
up_to_date = true
approvals = [{ role = 0, people = 1, freshness = 'clean' }]
";

#[derive(Clone, Copy)]
enum Landing {
    Stock,
    Reviewed,
    Turn,
}

fn story() -> (World, engine::Assignment) {
    story_options(false, Landing::Stock)
}

fn story_options(part: bool, landing: Landing) -> (World, engine::Assignment) {
    let turn = matches!(landing, Landing::Turn);
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        if part { Gate { approval: Some(engine::Freshness::Clean), ..Gate::default() } } else { Gate::default() },
        None,
        StoryLimits { kinds: true, turn, ..StoryLimits::default() },
    );
    if !turn {
        forge_with_only_temper(&mut world);
    }
    if part {
        seed_signers(&mut world);
    }
    if turn {
        return turn_with_home_rule(world);
    }
    let (role, people) = if part { (people::Role::Member.number(), 2) } else { (people::Role::Owner.number(), 1) };
    let ways = format!(
        r"offer = ['coordinate']
[[defaults.sets]]
name = 'protocol'
patterns = ['include/vsr.h', 'src/protocol.*']
[[defaults.rules]]
sets = ['protocol']
ci = true
up_to_date = true
approvals = [{{ role = {role}, people = {people}, freshness = 'clean' }}]
"
    );
    let mut files = vec![(b".temper/ways.toml".as_slice(), ways.as_bytes())];
    if matches!(landing, Landing::Reviewed) {
        files.push((temper_protocol_temper_dir::LANDING_TOML, EVERY_LANDING_REVIEW));
    }
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method_with(world, ChangeOwner::Untracked, false, bound, &files);
    host_change_owner(&mut world);
    let requester = start_change_owner(&mut world, 92, b"Make the fix", tasks::TemplateBudget::AsAllowed { cap: None });
    let change = super::questions::make_change(&mut world, &requester, 93);
    let producer = super::questions::next_producer(&mut world, change);
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Write);
    (world, producer)
}

fn turn_with_home_rule(mut world: World) -> (World, engine::Assignment) {
    use temper_engine_domain_world::starting;
    starting::put_files(&mut world, &[(temper_protocol_temper_dir::LANDING_TOML, TURN_FILE)]);
    let (world, _, producer, _) = change_world_in(world, Change::default());
    let row = change_row(&world, change_of(&world, &producer));
    let forge = world.root.forge();
    let repository = forge.repository(row.repository).expect("member's repository");
    let project = repository.project;
    let revision = world.root.project_temper_revision(project).expect("adopted home revision");
    let tip = translate::commit(world.main_tip());
    assert_eq!(forge.landing_file_in_force(project), Some((revision.number, tip)));
    assert_eq!(revision.landing_file(), Some(TURN_FILE));
    assert_eq!(forge.landing_way(project), Way::Turn);
    assert_eq!(row.change.way, Way::Turn);
    let (rules, commit) = forge.file_landing_rules(project).expect("home branch rule");
    assert_eq!(commit, tip);
    let [held] = rules else { panic!("one home branch rule: {rules:?}") };
    assert_eq!((held.scope, held.number), (project, 1));
    // The branch rule has no path table. The queue stories exercise the way's path sets.
    assert!(held.rule.sets.is_empty());
    assert!(held.rule.enforce && held.rule.ci && held.rule.up_to_date);
    assert_eq!(row.base.as_ref(), b"main");
    assert!(forge_top::covers_branch(&held.rule.pattern, repository, &row.base));
    assert!(!forge_top::covers_branch(&held.rule.pattern, repository, b"main-next"));
    (world, producer)
}

fn change_of(world: &World, producer: &engine::Assignment) -> u64 {
    let tasks::Party::Task(change) = live_task(world, producer.task).requester else { panic!("change producer") };
    change
}

fn next_change(world: &mut World) -> engine::Assignment {
    let before = world.assigned.len();
    let chat = world.assigned[0].clone();
    let engine::CallAnswer::Delegated(_) = change_tool::change(world, &chat, 94, None, b"Independent change") else {
        panic!("change delegated: {:?}", world.answers);
    };
    reviews::next_assignment(world, before)
}

// None makes an empty commit: a change whose own diff touches no path.
fn begin_publish(world: &mut World, producer: &engine::Assignment, path: Option<&[u8]>, pending: bool) -> u64 {
    let change = change_of(world, producer);
    let branch = change_row(world, change).branch.clone();
    let base = world.fake.branch(b"org/repo", b"main").expect("main tip");
    let head = if let Some(path) = path {
        world.worker_commit(base, path, b"added")
    } else {
        let files = world.files_with(base, &[]);
        fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(base), None, files, b"Empty change")
            .expect("empty commit on the main tree")
    };
    world.run_push(producer, &branch, head, 2);
    if pending {
        // Let the fake's automatic build finish before replacing its verdict with pending.
        settle(world);
        status(world, head, raw::Check::Pending);
    }
    finish(world, producer);
    head
}

fn publish(world: &mut World, producer: &engine::Assignment, path: Option<&[u8]>, pending: bool) -> u64 {
    let change = change_of(world, producer);
    let head = begin_publish(world, producer, path, pending);
    if pending {
        for _ in 0..200 {
            world.tick();
            if matches!(change_row(world, change).change.state, State::Checking { .. }) {
                break;
            }
        }
    } else {
        settle(world);
    }
    assert_no_agent_review(world, change);
    head
}

fn assert_no_agent_review(world: &World, change: u64) {
    let row = change_row(world, change);
    assert!(!matches!(row.delegate, Some((_, Delegate::Gate { .. }))), "unexpected gate for change {change}");
    // Check assignment history too: the delegate slot may have cleared by the time the change lands.
    assert!(
        !world.assigned.iter().any(|run| task_row(world, run.task).is_some_and(|task| {
            task.requester == tasks::Party::Task(change) && matches!(task.contract, tasks::Contract::Verdict { .. })
        })),
        "an agent reviewed change {change} without a review rule"
    );
}

fn publish_reviewed(world: &mut World, producer: &engine::Assignment, path: &[u8]) -> u64 {
    let change = change_of(world, producer);
    let head = begin_publish(world, producer, Some(path), false);
    approve_agent_review(world, change, head);
    settle(world);
    let row = change_row(world, change);
    let [verdict] = row.verdicts.as_ref() else { panic!("one agent verdict: {:?}", row.verdicts) };
    assert_eq!((verdict.number, verdict.head, verdict.status), (1, translate::commit(head), Status::Passed));
    head
}

// The home rule's agent verdict and the way rule's forge sign-off are separate requirements.
fn approve_agent_review(world: &mut World, change: u64, head: u64) {
    for _ in 0..200 {
        if let Some((reviewer, Delegate::Gate { number, head: judged })) = change_row(world, change).delegate {
            assert_eq!(number, 1, "the independent agent gate");
            assert_eq!(judged, translate::commit(head), "review of the judged head");
            let run = temper_engine_domain_world::starting::assigned(world, reviewer);
            reviews::assert_review_head(world, &run, judged);
            super::ways::approve(world, &run);
            return;
        }
        world.tick();
    }
    panic!("agent review for {change} not reached: {:?}", change_row(world, change).change);
}

fn approvals(world: &mut World) -> engine::Approvals {
    // The world's short sessions expire while a sign-off waits; each read authenticates afresh.
    world.sign_in();
    world.approvals.clear();
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: WATCHER,
        sign_in: world.signed_in.expect("approval watcher session"),
        subject: jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Own,
            connector: 0,
            subject: Token::new(engine::APPROVALS_SUBJECT),
        },
        window: jig_domain_core::documents::Window { rows: world.env.limits.documents.rows, after: None },
    }));
    for _ in 0..200 {
        if !world.approvals.is_empty() {
            break;
        }
        world.tick();
    }
    let document = approvals_of(world, WATCHER);
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: WATCHER }));
    document
}

fn assert_wait(world: &mut World, change: u64, head: u64) {
    let row = change_row(world, change);
    assert!(matches!(row.change.state, State::Queued { .. }), "{:?}", row.change);
    assert!(!row.change.owns_turn, "the sign-off does not own the queue");
    assert_eq!(row.change.last_head, Some(translate::commit(head)));
    let document = approvals(world);
    assert_eq!(document.rows.len(), 1, "{document:?}");
    let approval = &document.rows[0];
    assert_eq!(approval.task, change);
    assert_eq!(
        (approval.required, approval.counted, approval.yours, approval.whole),
        (1, 0, engine::YourReview::Counts, true)
    );
    assert!(approval.sets.is_empty(), "the way rule keeps its patterns, not legacy set numbers");
    assert!(pull_of(world, change).merged.is_none(), "the fake forge has not merged the waiting change");
}

fn pull_of(world: &mut World, change: u64) -> raw::Pull {
    let number = change_row(world, change).pull.expect("opened pull");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("fake forge pull")
    };
    pull
}

fn assert_landed(world: &mut World, change: u64) {
    for _ in 0..200 {
        if matches!(change_row(world, change).change.state, State::Landed { .. }) {
            break;
        }
        world.tick();
    }
    assert!(matches!(change_row(world, change).change.state, State::Landed { .. }), "{:?}", change_row(world, change));
    let pull = change_row(world, change).pull.expect("opened pull");
    assert!(
        world
            .writes
            .iter()
            .any(|write| matches!(write, skein_forge::api::Write::Merge { number, .. } if *number == pull))
    );
    assert!(pull_of(world, change).merged.is_some(), "the fake forge merged it");
}

#[test]
fn a_protocol_signoff_waits_outside_the_queue_while_docs_land_without_approval() {
    let (mut world, producer) = story();
    let protocol = change_of(&world, &producer);
    let head = publish(&mut world, &producer, Some(b"src/protocol.c"), false);
    assert_wait(&mut world, protocol, head);
    assert_eq!(world.merges, 0);
    let since = change_row(&world, protocol).change.ready_since;

    world.advance_to(world.env.now.saturating_add(Duration::from_secs(1)));
    let docs_producer = next_change(&mut world);
    let docs = change_of(&world, &docs_producer);
    assert_eq!(change_row(&world, docs).base, change_row(&world, protocol).base);
    publish(&mut world, &docs_producer, Some(b"docs/a.md"), false);
    assert_landed(&mut world, docs);
    assert!(pull_of(&mut world, docs).reviews.is_empty(), "the docs-only change landed without a forge review");
    assert_eq!(world.merges, 1, "a docs-only change needs no approval and never waits behind the protocol edit");
    assert_wait(&mut world, protocol, head);
    assert_eq!(change_row(&world, protocol).change.ready_since, since);

    post_approval(&mut world, protocol, 7);
    assert_landed(&mut world, protocol);
    assert_no_agent_review(&world, protocol);
    assert_eq!(world.merges, 2);
    assert!(approvals(&mut world).rows.is_empty());
    world.close();
}

#[test]
fn a_new_head_touching_the_header_waits_for_approval() {
    let (mut world, producer) = story();
    let change = change_of(&world, &producer);
    let earlier = publish(&mut world, &producer, Some(b"docs/a.md"), true);
    assert!(
        matches!(change_row(&world, change).change.state, State::Checking { .. }),
        "{:?}",
        change_row(&world, change)
    );
    assert!(approvals(&mut world).rows.is_empty());
    assert_eq!(world.merges, 0, "CI, not the path rule, keeps the docs head");

    let branch = change_row(&world, change).branch.clone();
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"include/vsr.h", b"header", 2)
        .expect("new pushed head");
    assert_ne!(head, earlier);
    status(&mut world, head, raw::Check::Passed);
    let pull = change_row(&world, change).pull.expect("opened pull");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Item(pull),
            key: None,
        },
    })));
    settle(&mut world);
    assert!(matches!(
        change_row(&world, change).change.state,
        State::Held {
            hold: temper_engine_domain_forge_change::Hold {
                cause: temper_engine_domain_forge_change::Cause::BranchMoved,
                ..
            },
            ..
        }
    ));
    // A person's push is drift until the owner accepts that new head.
    world.sign_in();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release {
                    task: change,
                    revision: live_task(&world, change).revisions.hold,
                    again: None,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(97)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [97; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    settle(&mut world);
    assert_no_agent_review(&world, change);
    assert_wait(&mut world, change, head);
    assert_eq!(world.merges, 0);
    post_approval(&mut world, change, 7);
    assert_landed(&mut world, change);
    assert_eq!(world.merges, 1);
    assert!(approvals(&mut world).rows.is_empty());
    world.close();
}

#[test]
fn taking_mains_protocol_edit_in_an_update_touches_nothing() {
    let (mut world, producer) = story();
    let protocol = change_of(&world, &producer);
    let protocol_head = publish(&mut world, &producer, Some(b"src/protocol.c"), false);
    assert_wait(&mut world, protocol, protocol_head);
    let empty_producer = next_change(&mut world);
    let empty = change_of(&world, &empty_producer);
    let head = publish(&mut world, &empty_producer, None, true);
    assert!(
        matches!(change_row(&world, empty).change.state, State::Checking { .. }),
        "{:?}",
        change_row(&world, empty)
    );

    post_approval_read(&mut world, protocol, 7);
    // Complete the old head's CI as soon as the protocol change lands. A
    // later check of the still-pending head could take the base before CI.
    assert_landed(&mut world, protocol);
    assert_eq!(world.merges, 1);
    let main = world.fake.branch(b"org/repo", b"main").expect("protocol landing");
    status(&mut world, head, raw::Check::Passed);
    settle(&mut world);
    assert_no_agent_review(&world, empty);
    assert_landed(&mut world, empty);
    assert_eq!(world.merges, 2, "an update brings main's edit, not a new approval requirement");
    let row = change_row(&world, empty);
    assert_eq!(row.change.updates, 1);
    let updated = fake::commit_count(&row.change.last_head.expect("updated head")).expect("fake commit");
    assert_ne!(updated, head);
    assert_eq!(
        world.fake.object(updated).expect("updated tree").tree.get(b"src/protocol.c".as_slice()).map(AsRef::as_ref),
        Some(b"added".as_slice())
    );
    let raw::Answer::Comparison { files, .. } =
        world.external(1, raw::Op::Read(raw::Read::Compare { base: main, head: updated, page: 1, limit: 10 }))
    else {
        panic!("updated diff")
    };
    assert!(files.is_empty(), "only main's protocol edit was brought in");
    assert!(approvals(&mut world).rows.is_empty());
    world.close();
}

#[test]
fn untouching_changes_land_with_no_comparisons_but_wait_with_no_trees() {
    for trees in [true, false] {
        let (mut world, producer) = story();
        world.reject_comparisons();
        let change = change_of(&world, &producer);
        let head = if trees {
            publish(&mut world, &producer, None, false)
        } else {
            // Refuse the tree reads for this head from the outset; a successful
            // walk during opening would already establish that the diff is empty.
            world.refuse_tree_reads(true);
            let head = begin_publish(&mut world, &producer, None, false);
            settle(&mut world);
            head
        };
        if trees {
            assert_landed(&mut world, change);
            assert_eq!(world.merges, 1);
            assert!(approvals(&mut world).rows.is_empty());
        } else {
            let row = change_row(&world, change);
            let forge = world.root.forge();
            let project = forge.repository(row.repository).expect("writable repository").project;
            let panel = forge
                .panel(change, people::ApplicationScope::Project(project), world.env.wall, &world.env.limits.forge)
                .expect("change panel");
            assert_eq!(panel.approvals.len(), 1, "an unread tree conservatively touches every set");
            assert_eq!(panel.approvals[0].required, 1);
            assert_eq!(row.change.last_head, Some(translate::commit(head)));
            assert!(!row.change.owns_turn);
            assert_eq!(world.merges, 0);
            assert!(matches!(row.change.state, State::Opening { .. }), "unread trees stop opening: {row:?}");
            world.refuse_tree_reads(false);
            settle(&mut world);
            assert_no_agent_review(&world, change);
            assert_landed(&mut world, change);
            assert!(approvals(&mut world).rows.is_empty());
        }
        world.close();
    }
}

pub(super) fn seed_signers(world: &mut World) {
    let mut holdings = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::People(people::Stored::Roles { project: 1, holdings })) => {
                Some(holdings.to_vec())
            }
            _ => None,
        })
        .expect("project roster");
    let mut records = Vec::new();
    for (number, user, name) in [(90, 3, b"Sam".as_slice()), (91, 4, b"Ann".as_slice())] {
        holdings.push(people::Holding { person: number, role: people::Role::Member });
        records.push(Record::Core(jig_domain_core::Record::People(people::Stored::Person {
            number,
            identity: people::Identity { key: forge_top::user_key(1, user), login: name.into(), name: name.into() },
        })));
        fake::grant(&mut world.fake, b"org/repo", user, raw::Permission::Write);
    }
    records.push(Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
        project: 1,
        holdings: holdings.into_boxed_slice(),
    })));
    world.store.seed(records.into_boxed_slice(), Box::new([]));
}

#[test]
fn a_members_partial_signoff_names_the_signer_and_the_next_member() {
    let (mut world, producer) = story_options(true, Landing::Stock);
    let change = change_of(&world, &producer);
    publish(&mut world, &producer, Some(b"src/protocol.c"), false);
    post_approval(&mut world, change, 3);
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(991)),
        identity: people::Identity {
            key: forge_top::user_key(1, 4),
            login: b"ann".as_slice().into(),
            name: b"Ann".as_slice().into(),
        },
    }));
    settle(&mut world);
    world.approvals.clear();
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: WATCHER,
        sign_in: world.signed_in.expect("member session"),
        subject: jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Own,
            connector: 0,
            subject: Token::new(engine::APPROVALS_SUBJECT),
        },
        window: jig_domain_core::documents::Window { rows: world.env.limits.documents.rows, after: None },
    }));
    settle(&mut world);
    let document = approvals_of(&world, WATCHER);
    let row = document.rows.first().expect("member's approval wait");
    assert_eq!((row.task, row.required, row.counted, row.yours), (change, 2, 1, engine::YourReview::Counts));
    assert_eq!(row.signed.as_ref(), &[engine::ApprovalPerson { person: 90, name: b"Sam".as_slice().into() }]);
    assert_eq!(row.can_sign.first(), Some(&engine::ApprovalPerson { person: 91, name: b"Ann".as_slice().into() }));
    world.close();
}

fn changes_document(world: &mut World) -> forge_top::ChangesView {
    world.sign_in();
    let sign_in = world.signed_in.expect("changes watcher session");
    let Some(forge_top::Document::Changes(view)) = world.oracle_document(sign_in, 1, forge_top::changes_subject(1))
    else {
        panic!("project changes document")
    };
    view
}

#[test]
fn landed_sign_offs_keep_the_counted_review_and_survive_restart() {
    let (mut world, producer) = story_options(false, Landing::Reviewed);
    let protocol = change_of(&world, &producer);
    let head = publish_reviewed(&mut world, &producer, b"src/protocol.c");
    assert_wait(&mut world, protocol, head);
    post_approval_read(&mut world, protocol, 7);
    let review = pull_of(&mut world, protocol).reviews.into_vec().pop().expect("the person's review");
    let expected = forge_top::SignOff {
        person: world
            .store
            .rows
            .values()
            .find_map(|record| match record {
                Record::Core(jig_domain_core::Record::People(people::Stored::Person { number, identity }))
                    if identity.key == forge_top::user_key(1, 7) =>
                {
                    Some(*number)
                }
                _ => None,
            })
            .expect("seeded collaborator"),
        head: translate::commit(head),
        at: skein_lib::Wall::from_nanos(review.at.as_nanos()),
    };
    world.advance_to(world.env.now.saturating_add(world.env.limits.forge.queue_window));
    settle(&mut world);
    assert_landed(&mut world, protocol);
    let docs_producer = next_change(&mut world);
    let docs = change_of(&world, &docs_producer);
    publish_reviewed(&mut world, &docs_producer, b"docs/a.md");
    assert_landed(&mut world, docs);
    for restarted in [false, true] {
        if restarted {
            world.restart_same();
            settle(&mut world);
        }
        let view = changes_document(&mut world);
        for rows in [&view.landed, &view.landed_default] {
            let signed = rows.iter().find(|row| row.task == protocol).expect("protocol landing");
            assert_eq!(signed.signed.len(), 1, "restart {restarted}");
            let signed = &signed.signed[0];
            assert_eq!(
                (signed.person, signed.head, signed.at),
                (expected.person, expected.head, expected.at),
                "restart {restarted}"
            );
            assert!(rows.iter().find(|row| row.task == docs).expect("docs landing").signed.is_empty());
        }
    }
    world.close();
}

#[test]
fn a_turn_keeps_sign_offs_on_the_member_changes_landed_row() {
    let (mut world, producer) = story_options(false, Landing::Turn);
    let change = change_of(&world, &producer);
    let head = publish(&mut world, &producer, Some(b"src/protocol.c"), false);
    let row = change_row(&world, change);
    assert_eq!(row.change.last_head, Some(translate::commit(head)));
    let panel = world
        .root
        .forge()
        .panel(change, people::ApplicationScope::Project(1), world.env.wall, &world.env.limits.forge)
        .expect("turn member's panel");
    let [approval] = panel.approvals.as_ref() else { panic!("one short owner approval: {:?}", panel.approvals) };
    assert_eq!((approval.scope, approval.rule), (1, 1), "the home rule asks for the review");
    assert_eq!(
        (approval.role, approval.required, approval.freshness),
        (people::Role::Owner.number(), 1, forge_top::JudgeFreshness::Clean)
    );
    assert!(approval.counted.is_empty());
    assert_eq!(world.merges, 0, "turn waits for its member's approval");
    post_approval_read(&mut world, change, 7);
    let review = pull_of(&mut world, change).reviews.into_vec().pop().expect("member review");
    assert_eq!(review.commit, head);
    // Drive the forge reads during the queue window; a clock jump can cross the landing's read stall.
    let until = world.env.now.saturating_add(world.env.limits.forge.queue_window);
    while world.env.now < until {
        world.tick();
    }
    for _ in 0..600 {
        world.tick();
        if world.merges == 1 {
            break;
        }
    }
    settle(&mut world);
    assert_eq!(world.merges, 1, "member merged under the turn");
    assert!(super::landing::landing_rows(&world).iter().any(|row| {
        row.landing.phase == forge_top::LandingPhase::Landed
            && row.landing.members.iter().any(|member| member.change == change && member.landed.is_some())
    }));
    assert!(world.writes.iter().any(|write| {
        matches!(write, skein_forge::api::Write::Merge { how: skein_forge::api::MergeHow::FastForwardOnly, .. })
    }));
    let view = changes_document(&mut world);
    let row = view.landed.iter().find(|row| row.task == change).expect("member change, not its landing task");
    assert_eq!(row.signed.len(), 1);
    assert_eq!(row.signed[0].head, translate::commit(review.commit));
    assert_eq!(row.signed[0].at.as_nanos(), review.at.as_nanos());
    world.close();
}
