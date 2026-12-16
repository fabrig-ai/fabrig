//! Deliveries and accepts for independent exits (temper/docs/design/domain/copies/offers.md, 2 and 3.1).
use super::*;
use forge_top::{CopyOfferState as State, LandRefusal};

const LAND: &[u8] = b"land";
const HAND: &[u8] = b"change";
const MILE: &[u8] = b"milestone";
const EXITS: [&[u8]; 3] = [LAND, HAND, MILE];
const PROMPTS: [&[u8]; 3] = [
    b"It lands after CI, once up to date.",
    b"It lands after CI, once up to date, after its review.",
    b"First this lands after CI, once up to date; then the work starts. Its goals: shape; reads, after shape; pages, after shape and reads. Each goal lands after CI, once up to date. It may spend up to 60.",
];

pub(super) const GOALS: &[u8] = b"# Goals\n\n## shape: The store's new shape\nBudget: 20\n\nRewrite the store to the shape the draft names.\n\n## reads: Reads of the new shape\nAfter: shape\nBudget: 20\n\nThe reads the pages draw.\n\n## pages: Draw the pages\nAfter: shape, reads\nBudget: 20\n";
pub(super) const UNBUDGETED_GOALS: &[u8] = b"## reads: Reads\n\n## pages: Pages\nAfter: reads\n";

fn goals_on_wire(file: &[u8]) -> wire::DeliveryGoals {
    use engine::wire::goals;
    use skein_lib::List;
    match goals::read(file) {
        Ok(read) => wire::DeliveryGoals::Read(wire::Goals {
            goals: List::from_boxed(
                read.goals
                    .into_vec()
                    .into_iter()
                    .map(|g| wire::Goal {
                        name: g.name,
                        title: g.title,
                        after: List::from_boxed(g.after),
                        budget: g.budget,
                        budget_line: g.budget_line,
                        words: g.words,
                        line: g.line,
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            ),
        }),
        Err(fault) => wire::DeliveryGoals::Fault(wire::GoalsFault { line: fault.line, why: fault.why }),
    }
}

fn paths(run: &engine::Assignment) -> (Box<[u8]>, Box<[u8]>) {
    let item = &run.workspace.repositories[0];
    (item.push.clone().expect("copy branch"), item.copy.as_ref().expect("offer ref").offer.clone())
}

pub(super) fn deliver_exit(world: &mut World, run: &engine::Assignment, way: &[u8], edit: &[u8]) -> u64 {
    deliver_exit_with_body(world, run, way, edit, b"Checked changes")
}

pub(super) fn deliver_exit_with_body(
    world: &mut World,
    run: &engine::Assignment,
    way: &[u8],
    edit: &[u8],
    body: &[u8],
) -> u64 {
    let mut facts = offer_facts(wire::FinishHook::Same, Some(way), Some(HOOK));
    facts.body = body.into();
    facts.goals = if way == MILE { goals_on_wire(GOALS) } else { wire::DeliveryGoals::None };
    deliver_facts(world, run, edit, facts)
}

pub(super) fn deliver_milestone(world: &mut World, run: &engine::Assignment, file: &[u8]) -> u64 {
    let facts =
        wire::OfferFacts { goals: goals_on_wire(file), ..offer_facts(wire::FinishHook::Same, Some(MILE), Some(HOOK)) };
    deliver_facts(world, run, b"Milestone patch", facts)
}

pub(super) fn deliver_milestone_at_base(world: &mut World, run: &engine::Assignment, file: &[u8]) {
    let row = copy(world, run.task);
    assert_eq!(row.copy_head, row.base, "the chat has changed only its documents");
    let base = row.base;
    let number = row.next_offer;
    let facts =
        wire::OfferFacts { goals: goals_on_wire(file), ..offer_facts(wire::FinishHook::None, Some(MILE), None) };
    assert_eq!(deliver_as(world, run, raw_commit(base), facts), wire::Landing::Landed(wire::Commit { commit: base }));
    let offer = copy(world, run.task).offer(number).expect("milestone offered at the base");
    assert_eq!((offer.commit, offer.landing.as_ref()), (base, None));
}

fn deliver_facts(world: &mut World, run: &engine::Assignment, edit: &[u8], facts: wire::OfferFacts) -> u64 {
    let (branch, offer_ref) = paths(run);
    let commit = world.run_push_edit(run, &branch, b"chat.txt", edit, 1);
    assert_eq!(
        deliver_as(world, run, commit, facts),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
    );
    assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(commit));
    commit
}

#[test]
fn a_milestone_at_the_offer_head_keeps_its_number_and_documents() {
    use super::super::super::work_documents::{edit, save};
    for first_land in [false, true] {
        let (mut world, task) = start_watched_chat();
        let mut run = first_turn(&mut world, task);
        let (_, offer_ref) = paths(&run);
        let (commit, number) = if first_land {
            let commit = deliver_exit(&mut world, &run, LAND, b"First patch");
            run = say(&mut world, task, 191);
            (commit, 2)
        } else {
            (world.fake.branch(REPO_PATH, &offer_ref).expect("offer made at the base"), 1)
        };
        let head = translate::commit(commit);
        assert_eq!((copy(&world, task).copy_head, copy(&world, task).offer_head), (head, head));
        let docs = save(&mut world, &run, None, b"goals.md", GOALS, edit(b"goals.md", wire::DocumentEdit::Added));
        let mut facts = offer_facts(wire::FinishHook::None, Some(MILE), None);
        facts.goals = goals_on_wire(GOALS);
        let answer =
            |number, standing| Some(wire::Answer::Offered(wire::Offered { number, way: Some(MILE.into()), standing }));
        assert_eq!(ask_offer(&mut world, &run, commit, facts.clone()), answer(number, false));
        let row = copy(&world, task);
        assert_eq!(row.next_offer, number + 1);
        assert!(row.offer(number).is_none());
        push_admitted_offer(&mut world, &run, commit, number);
        assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(commit));
        let offer = copy(&world, task).offer(number).unwrap();
        assert_eq!(
            (offer.way.as_deref(), offer.documents, offer.state),
            (Some(MILE), Some(translate::commit(docs)), State::Standing)
        );
        if first_land {
            let land = copy(&world, task).offer(1).unwrap();
            assert_eq!((land.way.as_deref(), land.commit, land.state), (Some(LAND), head, State::Standing));
        } else {
            assert_eq!(offer.commit, copy(&world, task).base);
        }

        let run = say(&mut world, task, 192);
        let item = &run.workspace.repositories[0];
        let name = forge_top::Name {
            forge: item.provider.forge,
            repository: item.provider.repository,
            what: forge_top::routing::branch_what(&offer_ref, world.env.limits.forge.name_bytes).unwrap(),
        };
        let writes = Key::Forge(forge_top::Key::Writes(name.clone()));
        let before = world.store.rows.get(&writes).cloned().expect("write history");
        assert_eq!(ask_offer(&mut world, &run, commit, facts.clone()), answer(number, true));
        assert_eq!(world.store.rows.get(&writes), Some(&before), "the standing answer admits no new write");
        assert_eq!(copy(&world, task).next_offer, number + 1);
        assert!(!world.store.rows.keys().any(|key| {
            matches!(key, Key::Forge(forge_top::Key::PendingOfferDocuments { name: pending, .. }) if pending == &name)
        }), "a standing match leaves no pending documents row");

        let later_docs = save(
            &mut world,
            &run,
            Some(docs),
            b"draft.md",
            b"Checked draft\n",
            edit(b"draft.md", wire::DocumentEdit::Added),
        );
        assert_eq!(ask_offer(&mut world, &run, commit, facts), answer(number + 1, false));
        push_admitted_offer(&mut world, &run, commit, number + 1);
        let newer = copy(&world, task).offer(number + 1).unwrap();
        assert_eq!((newer.commit, newer.documents), (head, Some(translate::commit(later_docs))));
        assert!(copy(&world, task).offer(number).is_none(), "only the newer milestone stands");
        world.close();
    }
}

#[test]
fn three_exits_keep_independent_offers_and_land_the_pinned_commit() {
    use super::super::super::work_documents::{edit, save};
    let (mut world, task) = start_watched_chat_in(adopted(unadopted().with_budgets_on()));
    let first = first_turn(&mut world, task);
    let (branch, offer_ref) = paths(&first);
    let land = deliver_exit(&mut world, &first, LAND, b"First patch");
    let second = say(&mut world, task, 191);
    let draft =
        save(&mut world, &second, None, b"draft.md", b"Checked draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    let hand = deliver_exit(&mut world, &second, HAND, b"First handover");
    let third = say(&mut world, task, 192);
    let docs = save(&mut world, &third, Some(draft), b"goals.md", GOALS, edit(b"goals.md", wire::DocumentEdit::Added));
    let milestone = deliver_exit(&mut world, &third, MILE, b"First milestone");
    for (index, commit) in [land, hand, milestone].into_iter().enumerate() {
        let row = copy(&world, task);
        let offer = row.newest_for_way(EXITS[index]).expect("each exit still stands");
        assert_eq!(
            (offer.state, offer.commit, offer.prompt.as_ref()),
            (State::Standing, translate::commit(commit), PROMPTS[index])
        );
        assert_eq!(offer.recipe_digest.is_some(), index != 0);
    }
    let hand_before = copy(&world, task).offer(2).expect("first handover").clone();
    assert_eq!(hand_before.documents, Some(translate::commit(draft)));
    let fourth = say(&mut world, task, 193);
    let land = deliver_exit(&mut world, &fourth, LAND, b"Second patch");
    let save_turn = say(&mut world, task, 194);
    saved(&mut world, &save_turn, &branch, b"Unfinished edit");
    let fifth = say(&mut world, task, 195);
    let milestone = deliver_exit(&mut world, &fifth, MILE, b"Second milestone");
    let sixth = say(&mut world, task, 196);
    let hand = deliver_exit(&mut world, &sixth, HAND, b"Second handover");
    assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(hand));

    watch_copy(&mut world, task);
    let view = watched_copy(&mut world);
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: COPY_WATCH }));
    let offers: Vec<_> = view.offer.iter().chain(view.offers.iter()).collect();
    assert_eq!(offers.len(), 3);
    for (number, way, commit, saves, prompt) in
        [(4, LAND, land, 1, PROMPTS[0]), (6, HAND, hand, 0, PROMPTS[1]), (5, MILE, milestone, 0, PROMPTS[2])]
    {
        let offer = offers.iter().find(|offer| offer.number == number).expect("offer on the wire");
        assert_eq!(
            (offer.way.as_deref(), offer.commit, offer.documents, offer.saves_after),
            (Some(way), translate::commit(commit), Some(translate::commit(docs)), saves)
        );
        assert_eq!((offer.title.as_ref(), offer.prompt.as_deref()), (DELIVERY_TITLE, Some(prompt)));
        if way == MILE {
            assert_eq!(offer.goals.len(), 3);
            let reads = offer.goals.get(1).unwrap();
            assert_eq!(reads.name.as_ref(), b"reads");
            assert_eq!(reads.title.as_ref(), b"Reads of the new shape");
            assert_eq!(reads.after.as_slice(), [Box::from(b"shape".as_slice())]);
            assert_eq!((reads.budget, reads.budget_line), (2_000, Some(10)));
            assert_eq!(reads.words.as_ref(), b"The reads the pages draw.");
        } else {
            assert!(offer.goals.is_empty());
        }
        assert!(world.fake.is_ancestor(commit, hand));
    }
    assert_eq!(copy(&world, task).offer(6).expect("second handover").recipe_digest, hand_before.recipe_digest);
    let row = copy(&world, task).clone();
    for (key, number, reason) in [
        (197, 1, LandRefusal::Superseded { newest: 4 }),
        (198, 2, LandRefusal::Superseded { newest: 6 }),
        (199, 3, LandRefusal::Superseded { newest: 5 }),
        (200, 5, LandRefusal::Words { words: b"offer 5's goals need 60; --budget gives 40".as_slice().into() }),
    ] {
        let request =
            forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(4_000), ..accept_request(task, number) };
        assert_eq!(
            application(&mut world, key, u64::from(key), Application::AcceptOffer(request)),
            ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused { task, offer: number, reason })
        );
        let after = copy(&world, task);
        assert_eq!(after.next_offer, row.next_offer);
        assert_eq!(after.offer, row.offer);
        assert_eq!(after.offers, row.offers);
        assert_eq!(after.older_offers, row.older_offers);
        assert_eq!(after.change, None, "a refusal opened no change");
    }
    let request = accept_request(task, 4);
    let answer = application(&mut world, 201, 201, Application::AcceptOffer(request));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("land beside the delegate offers: {answer:?}");
    };
    assert_eq!(copy(&world, task).change.expect("linked change").commit, Some(translate::commit(land)));
    let change_branch = format!("temper/{change}/c{change}");
    for _ in 0..BOUND {
        if world.fake.branch(REPO_PATH, change_branch.as_bytes()).is_some() {
            break;
        }
        world.tick();
    }
    assert_eq!(world.fake.branch(REPO_PATH, change_branch.as_bytes()), Some(land));
    assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(hand));
    assert_eq!(copy(&world, task).offer(5).expect("second milestone").state, State::Standing);
    assert_eq!(copy(&world, task).offer(6).expect("second handover").state, State::Standing);
    cancel_task(&mut world, change);
    world.close();
}

#[test]
fn a_chat_can_repair_only_in_the_way_of_its_older_accepted_offer_after_restart() {
    const SHIP_WAY: &[u8] = b"ship";
    let mut world = method_world(
        unadopted().with_finish_job(),
        &[
            (WAY_FILE, b"offer = ['land', 'ship']"),
            (EXIT_FILE, method::STOCK_LAND.text),
            (b".temper/ways/ship.toml", SHIP),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
        ],
    );
    host_chat_and_finish(&mut world);
    let (holder, _, _) = started(begin_chat(&mut world, 180, chat_request()), b"chat");
    let run = first_turn(&mut world, holder);
    deliver_exit(&mut world, &run, SHIP_WAY, b"First checked patch");
    let run = say(&mut world, holder, 181);
    let red = deliver_exit(&mut world, &run, SHIP_WAY, b"Red patch");
    let run = say(&mut world, holder, 182);
    let newer = deliver_exit(&mut world, &run, LAND, b"Different exit");
    assert_eq!(copy(&world, holder).offer(3).unwrap().commit, translate::commit(newer));
    assert_eq!(
        application(&mut world, 183, 183, Application::AcceptOffer(accept_request(holder, 1))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: holder,
            offer: 1,
            reason: LandRefusal::Superseded { newest: 2 },
        })
    );
    let red_head = translate::commit(red);
    super::super::super::goal_landing::status(&mut world, red, raw::Check::Failed);
    let answer = application(&mut world, 184, 184, Application::AcceptOffer(accept_request(holder, 2)));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("the older, named offer should open: {answer:?}");
    };
    let row = world.store.change(change).expect("joined registration");
    assert_eq!(row.opening_way(), Some(SHIP_WAY));
    assert_eq!((row.kept, row.base.as_ref(), row.priority), (Some(red_head), b"main".as_slice(), 7));
    let [gate] = row.way_policy.as_ref().unwrap().gates.as_ref() else { panic!("ship keeps its review gate") };
    assert_eq!(gate.name.as_ref(), b"release-check");
    assert_eq!(gate.lens.as_deref(), Some(b"release notes".as_slice()));
    let work = test_access::core(world.root.test_engine()).work(change).expect("the handed work's retained recipes");
    assert_eq!(work.name.as_ref(), SHIP_WAY);
    assert_opened_offer(&world, holder, change, copy(&world, holder).offer(2).unwrap(), &paths(&run).1);
    let interval = world.tick_interval;
    wait_repair_hold(&mut world, holder, change, red);
    world.tick_interval = interval;
    world.crash_restart(holder);
    world.sign_in();
    host_chat_and_finish(&mut world);
    assert_eq!(application(&mut world, 184, 185, Application::AcceptOffer(accept_request(holder, 2))), answer);

    let run = say(&mut world, holder, 186);
    let (branch, _) = paths(&run);
    assert_eq!(run.workspace.repositories[0].start, engine::ForgeStart::Merge { branch, base: red_head });
    deliver_exit(&mut world, &run, LAND, b"Repair in the wrong way");
    assert_eq!(copy(&world, holder).offer(4).unwrap().repairs, Some(forge_top::CopyRepair { change, head: red_head }));
    let reserved = |world: &World| test_access::core(world.root.test_engine()).person_pool(PROJECT, 1).1.reserved;
    let before = reserved(&world);
    let count = world.root.deployment().tasks;
    let destination = row.branch;
    assert_eq!(world.fake.branch(REPO_PATH, &destination), Some(red));
    assert_eq!(
        application(&mut world, 187, 187, Application::AcceptOffer(accept_request(holder, 4))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: holder,
            offer: 4,
            reason: LandRefusal::Busy { change },
        })
    );
    assert_eq!(reserved(&world), before);
    assert_eq!(world.root.deployment().tasks, count);
    assert_eq!(world.fake.branch(REPO_PATH, &destination), Some(red));
    assert!(world.store.change(change).unwrap().copy_update.is_none());

    let run = say(&mut world, holder, 188);
    let repaired = deliver_exit(&mut world, &run, SHIP_WAY, b"Repair in the opening way");
    assert_eq!(application(&mut world, 189, 189, Application::AcceptOffer(accept_request(holder, 5))), answer);
    assert_eq!(reserved(&world), before, "accepting a repair reserves no second opening budget");
    for task in (count + 1)..=world.root.deployment().tasks {
        assert!(world.store.change(task).is_none(), "the repair may start a finish job, but not a second change");
    }
    assert_eq!(
        application(&mut world, 190, 190, Application::AcceptOffer(accept_request(holder, 5))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: holder,
            offer: 5,
            reason: LandRefusal::Busy { change },
        })
    );
    finish_repair(&mut world, red, repaired, false);
    for _ in 0..BOUND {
        if copy(&world, holder).due.is_none() {
            break;
        }
        world.tick();
    }
    let linked = copy(&world, holder).change.expect("the same change is linked");
    assert_eq!((linked.task, linked.offer, linked.commit), (change, 5, Some(translate::commit(repaired))));
    assert_eq!(world.store.change(change).unwrap().opening_way(), Some(SHIP_WAY));
    cancel_task(&mut world, change);
    world.close();
}

#[test]
fn only_a_gathering_refuses_bad_goals_and_overlong_titles_before_a_push() {
    let (mut world, task) = start_watched_chat_in(adopted(unadopted().with_budgets_on()));
    let first = first_turn(&mut world, task);
    let (branch, _) = paths(&first);
    let long = "é".repeat(72);
    let bad_wait = str::from_utf8(GOALS).unwrap().replacen("After: shape", "After: pages", 1);
    let fault = b"documents/goals.md:9: `After:` names `pages`, which no goal before this one is";
    let no_budget = b"# Goals\n\nIntro\n## reads: Reads\n\n## pages: Pages\nAfter: reads\nBudget: 20\n";
    let cases: [(wire::DeliveryGoals, &[u8], &[u8]); 4] = [
        (
            wire::DeliveryGoals::None,
            DELIVERY_TITLE,
            b"way `milestone` makes its goals from documents/goals.md, which you haven't written",
        ),
        (goals_on_wire(bad_wait.as_bytes()), DELIVERY_TITLE, fault),
        (
            goals_on_wire(no_budget),
            DELIVERY_TITLE,
            b"documents/goals.md:4: goal `reads` gives no `Budget:`, and way `milestone` sets none for its goals",
        ),
        (
            goals_on_wire(GOALS),
            long.as_bytes(),
            b"way `milestone` names its milestone by your title, at most 60 characters; yours has 72",
        ),
    ];
    let mut run = first;
    for (key, (goals, title, why)) in (211..).zip(cases) {
        let commit = world.run_push_edit(&run, &branch, b"chat.txt", why, 1);
        let facts =
            wire::OfferFacts { goals, title: title.into(), ..offer_facts(wire::FinishHook::Same, Some(MILE), None) };
        refuse_facts(&mut world, &run, commit, facts, why);
        run = say(&mut world, task, key);
    }
    let commit = world.run_push_edit(&run, &branch, b"chat.txt", b"Hand it over unchanged", 1);
    let facts = wire::OfferFacts {
        goals: goals_on_wire(bad_wait.as_bytes()),
        ..offer_facts(wire::FinishHook::Same, Some(HAND), None)
    };
    assert_eq!(
        deliver_as(&mut world, &run, commit, facts),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
    );
    let hand = copy(&world, task).offer(1).unwrap();
    assert!(hand.goals.is_empty());
    assert_eq!(hand.prompt.as_ref(), PROMPTS[1]);

    let run = say(&mut world, task, 215);
    deliver_milestone(&mut world, &run, GOALS);
    let pages = &copy(&world, task).offer(2).unwrap().goals[2];
    assert_eq!((pages.name.as_ref(), pages.budget, pages.budget_line), (b"pages".as_slice(), 2_000, Some(16)));

    budgets_off(&mut world, 216);
    let run = say(&mut world, task, 217);
    deliver_milestone(&mut world, &run, no_budget);
    let offer = copy(&world, task).offer(3).expect("the same goals are offered with budgets off");
    let [reads, pages] = offer.goals.as_ref() else { panic!("two offered goals") };
    assert_eq!((reads.name.as_ref(), reads.budget, reads.budget_line), (b"reads".as_slice(), 0, None));
    assert_eq!((pages.name.as_ref(), pages.budget, pages.budget_line), (b"pages".as_slice(), 2_000, Some(8)));
    world.close();
}

fn seeded_goals(seed: u64) -> String {
    let mut rng = skein_lib::Rng::new(seed);
    let count = if seed == 0 { 16 } else { rng.between(1, 16) };
    let mut file = String::from("# Goals\n\n");
    let mut names = Vec::new();
    for i in 0..count {
        let name = format!("goal-{i:027}");
        writeln!(file, "## {name}: The goal è {i}").expect("writing goals to a string");
        let waits = names.iter().filter(|_| seed == 0 || rng.below(2) == 0).cloned().collect::<Vec<_>>();
        if !waits.is_empty() {
            writeln!(file, "After: {}", waits.join(", ")).expect("writing goals to a string");
        }
        let amount = if seed == 0 {
            "184467440737095516.15".to_owned()
        } else {
            format!("{}.{:02}", rng.below(1_000), rng.below(100))
        };
        writeln!(file, "Budget: {amount}\n\nWords for {name}\n").expect("writing goals to a string");
        names.push(name);
    }
    file
}

fn assert_unnamed_delivery_refused(world: &mut World, run: &engine::Assignment) {
    const WORDS: &[u8] = b"deliver: name a way: land, change, goal, milestone";
    let row = copy(world, run.task).clone();
    assert_eq!(
        check_offer_way(world, run, None),
        Some(wire::Answer::Unadmitted(wire::Unadmitted { words: WORDS.into() }))
    );
    assert_offer_refused(world, run, raw_commit(row.copy_head), offer_facts(wire::FinishHook::Same, None, None), WORDS);
    assert_eq!(copy(world, run.task), &row);
}

pub(crate) fn seeded_multiple_exits(seed: u64) -> [bool; 7] {
    const REFUSAL: usize = 6;
    let mut covered = [false; 7];
    let mut rng = skein_lib::Rng::new(seed);
    let (mut world, task) = start_watched_chat();
    let run = first_turn(&mut world, task);
    let (branch, _) = paths(&run);
    reply(&mut world, &run, engine::Parts::none());
    let mut delivered = Vec::new();
    for key in 161..177 {
        let pick = usize::try_from(rng.below(6)).expect("one of six actions");
        let row = copy(&world, task);
        if pick == 5 {
            if let Some(forge_top::CopyDue::Replay { from, onto }) = row.due {
                replay(&mut world, task, key, &branch, from, onto);
                covered[pick] = true;
            }
        } else if row.due.is_none() {
            match pick {
                0..=2 => {
                    let run = seeded_turn(&mut world, task, key);
                    if !covered[REFUSAL] && !delivered.is_empty() {
                        assert_unnamed_delivery_refused(&mut world, &run);
                        covered[REFUSAL] = true;
                    }
                    let text = format!("seed {seed}, delivery {key}");
                    let commit = if EXITS[pick] == MILE {
                        let file = seeded_goals(seed.saturating_mul(u64::from(key)));
                        let expected = engine::wire::goals::read(file.as_bytes()).expect("the generated file is good");
                        let facts = wire::OfferFacts {
                            goals: goals_on_wire(file.as_bytes()),
                            ..offer_facts(wire::FinishHook::Same, Some(MILE), Some(HOOK))
                        };
                        let commit = world.run_push_edit(&run, &branch, b"chat.txt", text.as_bytes(), 1);
                        assert_eq!(
                            deliver_as(&mut world, &run, commit, facts),
                            wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
                        );
                        let offer = copy(&world, task).newest_for_way(MILE).expect("standing Milestone");
                        assert_eq!(offer.goals.len(), expected.goals.len());
                        for (kept, read) in offer.goals.iter().zip(&expected.goals) {
                            assert_eq!(
                                (&kept.name, &kept.title, &kept.after, &kept.words),
                                (&read.name, &read.title, &read.after, &read.words)
                            );
                            assert_eq!((Some(kept.budget), kept.budget_line), (read.budget, read.budget_line));
                        }
                        commit
                    } else {
                        deliver_exit(&mut world, &run, EXITS[pick], text.as_bytes())
                    };
                    delivered.push((copy(&world, task).next_offer - 1, EXITS[pick], commit));
                    covered[pick] = true;
                }
                3 => {
                    let run = seeded_turn(&mut world, task, key);
                    saved(&mut world, &run, &branch, format!("seed {seed}, save {key}").as_bytes());
                    covered[pick] = true;
                }
                4 => {
                    let latest = row
                        .offer
                        .iter()
                        .chain(row.offers.iter().map(|entry| &entry.offer))
                        .filter(|offer| offer.state == State::Standing)
                        // The maximum-value budget draw exercises delivery, not a funded start.
                        .filter(|offer| offer.goals.iter().all(|goal| goal.budget != u64::MAX))
                        .max_by_key(|offer| offer.number);
                    if let Some(offer) = latest.cloned() {
                        accept_seeded_offer(&mut world, task, key, &offer);
                        covered[pick] = true;
                    }
                }
                _ => unreachable!("six actions"),
            }
        }
        let row = copy(&world, task);
        let mut ways = std::collections::BTreeSet::new();
        for offer in row.offer.iter().chain(row.offers.iter().map(|entry| &entry.offer)) {
            if offer.state == State::Standing {
                let way = offer.way.as_deref().expect("a named exit");
                assert!(ways.insert(way), "one standing offer per way");
                let head = world.fake.branch(REPO_PATH, &branch).expect("the chat's copy");
                assert!(world.fake.is_ancestor(raw_commit(offer.commit), head));
                let expected =
                    delivered.iter().rev().find(|(_, exit, _)| *exit == way).expect("delivery for this exit");
                assert_eq!((offer.number, raw_commit(offer.commit)), (expected.0, expected.2));
            }
        }
        if let Some(change) = row.change {
            let (_, way, commit) =
                delivered.iter().find(|(number, _, _)| *number == change.offer).expect("the accepted delivery");
            let opening = world.store.change(change.task).expect("the copy's linked change");
            assert!([LAND, MILE].contains(way), "the change lands a landing or land-first offer");
            assert_eq!((opening.opening_way(), change.commit), (Some(LAND), Some(translate::commit(*commit))));
        }
    }
    world.close();
    covered
}

fn active_seeded_turn(world: &World, task: u64) -> Option<engine::Assignment> {
    let tasks::Phase::Active(tasks::Active::Claimed { attempt } | tasks::Active::Running { attempt }) =
        live_task(world, task).phase
    else {
        return None;
    };
    world.assigned.iter().find(|run| run.task == task && run.attempt == attempt).cloned()
}

fn seeded_turn(world: &mut World, task: u64, key: u8) -> engine::Assignment {
    // Read wakes from accepted work before asking for the drawn turn's checkout.
    for _ in 0..BOUND {
        if live_task(world, task).phase == tasks::Phase::Active(tasks::Active::Idle) {
            return say(world, task, key);
        }
        if let Some(run) = active_seeded_turn(world, task) {
            park_seeded_chat(world, &run);
        } else {
            world.tick();
        }
    }
    panic!("the chat did not park before action {key}");
}

fn accept_seeded_offer(world: &mut World, task: u64, key: u8, offer: &forge_top::CopyOffer) {
    let way = offer.way.as_deref().expect("a named exit");
    let call = accept_request(task, offer.number);
    let assigned = world.assigned.len();
    let answer = application(world, key, u64::from(key), Application::AcceptOffer(call));
    assert_eq!(application(world, key, u64::from(key) + 100, Application::AcceptOffer(call)), answer);
    let change = match &answer {
        ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) => {
            assert_eq!(way, LAND);
            Some(*change)
        }
        ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task: work, goals, after }) => {
            assert_ne!(way, LAND);
            assert_eq!(goals.len(), offer.goals.len());
            let kept = copy(world, task).offer(offer.number).expect("the accepted offer");
            assert_eq!(kept.state, State::Started { task: *work });
            assert_eq!(after.is_some(), offer.landing.is_some());
            if let Some(landing) = after {
                for &goal in goals {
                    assert!(live_task(world, goal).waiting_on.contains(landing));
                }
            } else if !goals.is_empty() {
                // Do not race cancellation against a goal branch being made.
                world.oracle_settle();
                assert!(goals.iter().all(|&goal| !temper_engine_domain_world::acts::goal_branch_making(world, goal)));
            }
            stop_seeded_work(world, task, *work, key - 100, assigned);
            *after
        }
        other => panic!("accept of offer {call:?} in {way:?}: {other:?}"),
    };
    if let Some(change) = change {
        let link = copy(world, task).change.expect("accepted landing is linked");
        assert_eq!((link.task, link.offer), (change, offer.number));
        wait_landed(world, CHANNEL, task, change, raw_commit(offer.commit));
    }
}

// This sweep drives the chat and its landings, not the work it starts.
fn stop_seeded_work(world: &mut World, chat: u64, work: u64, key: u8, mut assigned: usize) {
    super::super::super::request_cancel(world, work, key);
    for _ in 0..BOUND {
        world.tick();
        while let Some(run) = world.assigned.get(assigned).cloned() {
            assigned += 1;
            if run.task == chat {
                // The work's result can wake the chat before the next drawn action.
                park_seeded_chat(world, &run);
                continue;
            }
            assert_eq!(live_task(world, run.task).requester, tasks::Party::Task(work));
            let answer = world.protocol.answer(
                CHANNEL,
                run.task,
                run.attempt,
                0,
                tasks::End::Failed(tasks::Class::Run),
                engine::Parts::none(),
            );
            world.send(answer);
        }
        if super::super::super::goal_landing::ended(world, work).is_some() {
            world.drain_cut();
            if assigned == world.assigned.len() {
                return;
            }
        }
    }
    let phases: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| {
            let Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = record else { return None };
            Some((row.number, &row.phase, row.requester))
        })
        .collect();
    panic!("started work {work} did not close: {phases:?}; cancel reply: {:?}", world.web_replies.last());
}

fn park_seeded_chat(world: &mut World, run: &engine::Assignment) {
    world.scripted_read_inbox(run);
    let key = Key::Core(core::Key::Core(core::CoreKey::RunProof(run.task)));
    let Some(Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof)))) = world.store.rows.get(&key) else {
        panic!("the chat's run proof");
    };
    let read = proof.turn.as_ref().and_then(|turn| turn.read);
    super::super::super::park_after_turn(world, run, read, live_task(world, run.task).turn());
    world.drain_cut();
}

fn replay(
    world: &mut World,
    task: u64,
    key: u8,
    branch: &[u8],
    from: skein_forge::api::Commit,
    onto: skein_forge::api::Commit,
) {
    let run = seeded_turn(world, task, key);
    let item = &run.workspace.repositories[0];
    assert_eq!(item.start, engine::ForgeStart::Replay { branch: branch.into(), from, onto });
    assert_eq!(
        world.ask_admission(
            (CHANNEL, task, run.attempt),
            wire::Admit {
                merge_base: None,
                finish_hook: false,
                documents: None,
                documents_parent: None,
                claims: None,
                tag: item.tag,
                branch: branch.into(),
                expected: Some(copy(world, task).copy_head),
                commit: onto,
                offer: None,
                rewind: true,
            }
        ),
        Some(wire::Answer::Admitted)
    );
    fake::reset_branch(&mut world.fake, &world.fake_env, REPO_PATH, branch, raw_commit(onto), 1)
        .expect("the copy replay sets its new head");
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
