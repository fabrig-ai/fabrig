//! Standing tasks follow selected project sets without rebinding their executor.
use super::*;

const FOLLOWER: u64 = CHILD;
const NON_STANDING: u64 = 3;
const OTHER_ROLE: u64 = 4;
const IN_WORK: u64 = 5;

fn offer(core: &mut Core, env: &Env<Limits>, set: ProjectCharters, followers: &[&[u8]]) -> Queue<Output> {
    let mut names = List::with_capacity(u32::try_from(followers.len()).expect("fixture followers fit"));
    for &name in followers {
        names.push(Box::from(name)).expect("one slot per given name");
    }
    step(core, env, CoreEvent::Application(application::In::Charters { set, followers: names.into_boxed() }))
}

fn input(revision: u64, settings: &[u8], instructions: &[u8]) -> ProjectCharters {
    let mut set = set(revision);
    set.project = PROJECT;
    set.charters[0].settings = settings.into();
    set.charters[0].instructions = instructions.into();
    set.charters[0].parts = Box::new([]);
    set
}

fn task(core: &mut Core, env: &Env<Limits>, number: u64, charter: u32, standing: bool, work: bool) {
    let mut new = fixtures::member(b"role or other agent", 10);
    new.executor = people::TaskExecutor::Agent { charter };
    if standing {
        new.flags.ended_by = people::EndedBy::Standing;
    }
    if work {
        let report = tasks::Contract::Report { words: 16 };
        let mut start = recipe(b"start", charter, report.clone());
        start.template.flags.ended_by = tasks::EndedBy::Standing;
        new.recipe = Some(start.name.clone());
        new.recipes = Some(Box::new(work_recipes(start, recipe(b"child", charter, report))));
    }
    core.reclaim();
    let key = u8::try_from(number.checked_add(100).unwrap()).unwrap();
    let intent = jig_domain_people::PartyIntent::one(
        contract::requests::ApplicationScope::Project(PROJECT),
        ops::Op::Create { batch: ops::Batch::People(Box::new([new])) },
    );
    let out = if work { application_create(core, env, key, intent) } else { party(core, env, key, intent) };
    let Some(row) = core.tasks.task(number) else { panic!("task {number} was refused: {out:?}") };
    assert_eq!(row.work, if work { number } else { 0 });
    assert_eq!(row.flags.ended_by == tasks::EndedBy::Standing, standing);
}

fn application_create(
    core: &mut Core,
    env: &Env<Limits>,
    key: u8,
    intent: jig_domain_people::PartyIntent,
) -> Queue<Output> {
    let out = step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in: 10, key: [key; 16] },
                intent.scope,
                ops::Op::Application { connector: 1, digest: [5; 32] },
            )),
            carrying: Some(Carrying::Application { owner: Token::new(106), carried: None, named_tasks: Box::new([]) }),
            models: Box::new([]),
        },
    );
    for row in &out {
        if let Output::Port(Request::Ask(_, contract::Ask::Requests(contract::requests::Ask::Decide { request, .. }))) =
            row
        {
            return connector_step(
                core,
                env,
                1,
                contract::Up::Requests(contract::requests::Up::Part { request: *request, intent }),
            );
        }
    }
    panic!("work request was not admitted: {out:?}");
}

fn row(core: &Core, number: u64) -> &tasks::TaskRecord {
    core.tasks.task(number).expect("fixture task is live")
}

fn follows(core: &Core, env: &Env<Limits>, revision: u64, scope: Option<&[u8]>, settings: u32, instructions: &[u8]) {
    let row = row(core, FOLLOWER);
    let binding = match scope {
        Some(name) => Some(CharterRef::Project(name.into())),
        None => None,
    };
    assert_eq!((row.charters, row.scope().cloned()), (revision, binding));
    let chip = chip_from_row_with_core(core, &env.limits, row).unwrap();
    assert_eq!((chip.details.executor, chip.details.scope.as_deref()), (REQUESTED, scope));
    assert_eq!((row.executor(), row.settings.task), (REQUESTED, settings));
    assert_eq!(words(core, Reasons::FIRST).as_ref(), instructions);
}

#[test]
fn only_named_standing_agents_outside_works_follow_and_release_their_old_sets() {
    let (mut core, env) = fixture_with_room(&[], &[0, 1, PROJECT], 4);
    let old = b"Original overlay.";
    let settings = setting(&mut core, &env, s::Value::Overlay(Box::new(overlay(old, Box::new([])))), s::Running::Stays);
    task(&mut core, &env, FOLLOWER, 2, true, false);
    setting(&mut core, &env, s::Value::Overlay(Box::new(overlay(b"New overlay.", Box::new([])))), s::Running::Stays);
    follows(&core, &env, 0, None, settings, b"Deployment instructions.\n\nOriginal overlay.");

    // The file can advertise a different (even unavailable) settings charter;
    // the standing follower has already been admitted under charter 2.
    let first = input(1, b"unoffered", b"First words.");
    let followers: [&[u8]; 3] = [NAME, b"one", b"two"];
    assert_eq!(u32::try_from(followers.len()).unwrap(), env.limits.tasks.charters);
    assert!(saved(&offer(&mut core, &env, first.clone(), &followers), &first));
    follows(&core, &env, 1, Some(NAME), settings, b"First words.\n\nOriginal overlay.");

    let second = input(2, NAME, b"Second words.");
    let out = offer(&mut core, &env, second.clone(), &[NAME]);
    assert!(saved(&out, &second));
    assert!(erased_for_project(&out, 1));
    follows(&core, &env, 2, Some(NAME), settings, b"Second words.\n\nOriginal overlay.");
    task(&mut core, &env, NON_STANDING, 2, false, false);
    task(&mut core, &env, OTHER_ROLE, 33, true, false);
    task(&mut core, &env, IN_WORK, 2, true, true);
    let keep = [NON_STANDING, OTHER_ROLE, IN_WORK].map(|number| row(&core, number).clone());
    for row in &keep {
        assert_eq!(row.charters, 2);
    }

    let mut empty = input(3, NAME, b"");
    empty.charters = Box::new([]);
    let out = offer(&mut core, &env, empty.clone(), &[NAME]);
    assert!(saved(&out, &empty));
    assert!(!erased_for_project(&out, 2));
    follows(&core, &env, 3, None, settings, b"Deployment instructions.\n\nOriginal overlay.");

    let back = input(4, b"careful", b"Back again.");
    let out = offer(&mut core, &env, back.clone(), &[NAME]);
    assert!(saved(&out, &back));
    assert!(erased_for_project(&out, 3));
    follows(&core, &env, 4, Some(NAME), settings, b"Back again.\n\nOriginal overlay.");
    for want in &keep {
        assert_eq!(row(&core, want.number), want);
    }
    for (revision, expected) in [(1, None), (2, Some(&second)), (3, None), (4, Some(&back))] {
        assert_eq!(core.project_charter_set(PROJECT, revision), expected);
    }
}

fn erased_for_project(out: &Queue<Output>, revision: u64) -> bool {
    let key = Key::Core(CoreKey::Settings(s::Key::ProjectCharters { project: PROJECT, revision }));
    for request in out {
        if let Output::Port(Request::Write(Write::Erase(found))) = request
            && *found == key
        {
            return true;
        }
    }
    false
}

#[test]
fn an_oversized_composition_keeps_the_followers_held_set_and_settings() {
    const NUMBER: u32 = 33;
    let (mut core, env) = fixture(&[]);
    let settings = change_charter(
        &mut core,
        &env,
        NUMBER,
        s::Value::Overlay(Box::new(overlay(b"", Box::new([part(Reasons::FIRST, b"Original overlay part.")])))),
        s::Running::Stays,
    );
    let first = input(1, b"careful", b"First words.");
    assert!(saved(&offer(&mut core, &env, first.clone(), &[]), &first));
    task(&mut core, &env, FOLLOWER, 2, true, false);
    let before = row(&core, FOLLOWER).clone();
    assert_eq!((before.executor(), before.scope()), (CAREFUL, Some(&CharterRef::Project(NAME.into()))));
    change_charter(
        &mut core,
        &env,
        NUMBER,
        s::Value::Overlay(Box::new(overlay(b"Other overlay.", Box::new([])))),
        s::Running::Stays,
    );
    let mut env = env;
    env.limits.tasks.charter_parts = 1;
    let mut second = input(2, NAME, b"Too many parts.");
    second.charters[0].parts = Box::new([part(Reasons::FIRST, b"Project part.")]);
    let out = offer(&mut core, &env, second.clone(), &[NAME]);
    assert!(saved(&out, &second), "the set fits on its own");
    assert_eq!(core.project_charters(PROJECT), 2);
    assert!(!erased_for_project(&out, 1));
    assert_eq!(row(&core, FOLLOWER), &before);
    assert_eq!(core.project_charter_set(PROJECT, 1), Some(&first));

    let out = offer(&mut core, &env, input(3, b"unoffered", b"Third words."), &[NAME]);
    assert!(erased_for_project(&out, 1));
    assert!(erased_for_project(&out, 2));
    let row = row(&core, FOLLOWER);
    assert_eq!((row.charters, row.scope()), (3, Some(&CharterRef::Project(NAME.into()))));
    assert_eq!((row.executor(), row.settings.task), (CAREFUL, settings));
    assert_eq!(words(&core, Reasons::FIRST).as_ref(), b"Third words.\n\nOriginal overlay part.");
}

#[test]
fn refused_sets_do_not_move_followers_or_write_anything() {
    use ProjectChartersFault as Fault;
    let (mut core, mut env) = fixture(&[]);
    env.limits.tasks.charter_parts = 1;
    let first = input(1, NAME, b"First words.");
    assert!(saved(&offer(&mut core, &env, first.clone(), &[]), &first));
    task(&mut core, &env, FOLLOWER, 2, true, false);
    let before = row(&core, FOLLOWER).clone();
    let next = input(2, NAME, b"Next words.");
    let mut excessive_parts = next.clone();
    excessive_parts.charters[0].parts =
        Box::new([part(Reasons::FIRST, b"First part."), part(Reasons::WORDS, b"Second part.")]);
    let excessive: [&[u8]; 4] = [NAME, b"one", b"two", b"three"];
    let bound = env.limits.tasks.charters;
    let bad_name = b"bad name".as_slice();
    let unknown = ProjectCharters { project: 99, ..next.clone() };
    for (set, followers, fault) in [
        (first.clone(), &[NAME][..], Fault::Stale),
        (unknown, &[NAME][..], Fault::Unknown),
        (excessive_parts, &[NAME][..], Fault::Parts { charter: NAME.into(), bound: 1 }),
        (next.clone(), &excessive[..], Fault::FollowerCount { follower: b"three".as_slice().into(), bound }),
        (next.clone(), &[NAME, NAME][..], Fault::DuplicateFollower { follower: NAME.into() }),
        (
            next,
            &[NAME, bad_name][..],
            Fault::FollowerName { follower: bad_name.into(), bound: jig_domain_people::settings::NAME_BYTES },
        ),
    ] {
        let key = (set.project, set.revision);
        let mut out = offer(&mut core, &env, set, followers);
        let Some(Output::Port(Request::Now(Peer::Application(application::Out::ChartersRefused {
            project,
            revision,
            fault: found,
        })))) = out.pop()
        else {
            panic!("expected a refusal naming {fault:?}; remaining: {out:?}");
        };
        assert_eq!(((project, revision), found), (key, fault));
        assert!(out.is_empty());
        assert_eq!(row(&core, FOLLOWER), &before);
        assert_eq!(core.project_charters(PROJECT), 1);
        assert_eq!(core.project_charter_set(PROJECT, 1), Some(&first));
    }
}
