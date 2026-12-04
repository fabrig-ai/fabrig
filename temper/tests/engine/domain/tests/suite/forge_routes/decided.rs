//! A task's named decision is live and durable (temper/docs/design/domain/forge/attention.md, 5).
use super::*;
use temper_protocol_reaches::{Class, Kind, Reach, Reason};

#[path = "decided/work.rs"]
mod work;

const CHANNEL: Token = Token::new(7);
const CALL: u64 = 96;
const STEPS: u32 = 200; // A root call's durable round trip, without forge IO.

fn start(tracked: bool, words: &[u8]) -> (World, engine::Assignment) {
    start_as(tracked, !tracked, people::EndedBy::Result, words)
}

fn start_as(tracked: bool, conversation: bool, ended_by: people::EndedBy, words: &[u8]) -> (World, engine::Assignment) {
    start_with_classes(tracked, conversation, ended_by, words, None)
}

fn start_with_classes(
    tracked: bool,
    conversation: bool,
    ended_by: people::EndedBy,
    words: &[u8],
    classes_before_work: Option<&[u8]>,
) -> (World, engine::Assignment) {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate::default(),
        None,
        StoryLimits { slots: Some(3), kinds: true, ..StoryLimits::default() },
    );
    if tracked {
        return tracked_world_with_classes(world, words, classes_before_work);
    }
    if conversation || ended_by == people::EndedBy::Standing {
        world.adopt();
    } else {
        // A writable home would give a raw agent a branch, making it work.
        world.sign_in();
    }
    world.send(protocol::hello_slots(CHANNEL, 3, Box::new([])));
    let intent = world.chat(1, words);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat template")
    };
    batch[0].flags.conversation = conversation;
    batch[0].flags.ended_by = ended_by;
    batch[0].budget = people::Budget::AsAllowed { cap: Some(400) };
    batch[0].authority.tools = 1 | 2 | 4 | 512;
    if conversation || ended_by == people::EndedBy::Standing {
        batch[0].authority.delegation.tasks = 11;
        batch[0].authority.delegation.depth = 3;
    } else {
        batch[0].authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        batch[0].authority.grants = Box::new([]);
    }
    let run = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    world.until(Until::Ready);
    (world, run)
}

fn tracked_world(world: World, words: &[u8]) -> (World, engine::Assignment) {
    tracked_world_with_classes(world, words, None)
}

fn tracked_world_with_classes(
    world: World,
    words: &[u8],
    classes_before_work: Option<&[u8]>,
) -> (World, engine::Assignment) {
    use temper_engine_domain_world::forge_routes::{
        ChangeOwner, change_method_with, host_change_owner, start_change_owner,
    };
    let custom = classes_before_work.map(|body| (b".temper/ways.toml".as_slice(), body));
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method_with(world, ChangeOwner::GoalWithReport, false, bound, custom.as_slice());
    host_change_owner(&mut world);
    let run = start_change_owner(&mut world, 92, words, tasks::TemplateBudget::AsAllowed { cap: Some(400) });
    world.until(Until::Ready);
    (world, run)
}

pub(super) fn set_dial(world: &mut World, position: forge_top::DialPosition) {
    world.send(engine::Event::Forge(Box::new(forge_top::Event::SetDial {
        request: Token::new(301),
        token: Token::new(302),
        party: 1,
        project: 1,
        position,
    })));
    world.until(Until::Ready);
}

pub(super) fn tool(kind: temper_protocol_reaches::Kind) -> engine::Tool {
    engine::Tool::Decided(forge_top::DecidedCall {
        question: Box::from(b"Which implementation?".as_slice()),
        options: Box::new([Box::from(b"Small".as_slice()), Box::from(b"Broad".as_slice())]),
        took: 0,
        why: Box::from(b"Fits the design".as_slice()),
        kind,
        paths: Box::new([]),
        under: 0,
        answers: None,
    })
}

pub(super) fn question_tool(question: u64) -> engine::Tool {
    let engine::Tool::Decided(mut call) = tool(Kind::Implementation) else { unreachable!("decided call") };
    call.answers = Some(question);
    engine::Tool::Decided(call)
}

pub(super) fn assert_feedback(answer: &engine::CallAnswer, words: &str, error: bool) {
    let answer = temper_engine_smith::answer_for_decided(answer, engine::AskHow::None);
    assert_eq!(String::from_utf8_lossy(answer.text()), words);
    assert_eq!(answer.error(), error);
}

#[test]
fn a_goal_and_an_ordinary_chat_cannot_name_questions_with_decided() {
    for tracked in [true, false] {
        let (mut world, run) = start(tracked, b"Make a small fix");
        let answer = world.scripted_call(&run, CALL, question_tool(1));
        assert_feedback(&answer, "answers: only a chat answers its work's questions", true);
        assert_eq!(rows(&world), []);
        world.close();
    }
}

pub(super) fn rows(world: &World) -> Vec<forge_top::Decided> {
    world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Decided(row) => Some(row.clone()),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect()
}

pub(super) fn reach(
    kind: temper_protocol_reaches::Kind,
    class: temper_protocol_reaches::Class,
    away: bool,
) -> temper_protocol_reaches::Reach {
    temper_protocol_reaches::Reach {
        kind,
        class,
        reason: temper_protocol_reaches::Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: if away { temper_protocol_reaches::Dial::HandsOff } else { temper_protocol_reaches::Dial::AsSet },
        words: None,
    }
}

#[derive(Clone, Copy, Debug)]
enum Caller {
    Goal,
    Chat,
    PersonTask,
    Standing,
    ServedGoal,
    GoalsChild,
}

#[derive(Clone, Copy)]
enum After {
    Nothing,
    ChangeClasses,
    Overturn,
}

struct Case {
    name: &'static str,
    caller: Caller,
    kind: Kind,
    away: bool,
    words: &'static [u8],
    custom: bool,
    paths: &'static [&'static [u8]],
    under: u8,
    reach: Option<Reach>,
    reason: &'static str,
    after: After,
}

fn case(name: &'static str, caller: Caller, kind: Kind, class: Class, away: bool, reason: &'static str) -> Case {
    Case {
        name,
        caller,
        kind,
        away,
        words: b"Make a small fix",
        custom: false,
        paths: &[],
        under: 0,
        reach: Some(reach(kind, class, away)),
        reason,
        after: After::Nothing,
    }
}

fn caller(case: &Case) -> (World, engine::Assignment) {
    let (mut world, parent) = match case.caller {
        Caller::Goal | Caller::GoalsChild => {
            start_with_classes(true, false, people::EndedBy::Result, case.words, case.custom.then_some(CUSTOM_CLASSES))
        }
        Caller::Chat => start(false, case.words),
        Caller::ServedGoal => {
            let (world, chat, run) = super::work::accepted_goal();
            assert_eq!(live_task(&world, run.task).requester, tasks::Party::Task(chat));
            return (world, run);
        }
        Caller::PersonTask => start_as(false, false, people::EndedBy::Result, case.words),
        Caller::Standing => start_as(false, false, people::EndedBy::Standing, case.words),
    };
    if !matches!(case.caller, Caller::GoalsChild) {
        return (world, parent);
    }
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let work = core.work(parent.task).expect("goal recipes");
    let recipe = work.named(b"report").expect("report recipe");
    let mut child = temper_engine_domain_world::fixtures::report_delegate(case.words, Box::new([]));
    child.authority.tools = parent.run.authority.tools;
    child.recipe = Some(recipe.name.clone());
    child.charter = recipe.charter_ref(&work.name);
    child.contract = recipe.template.contract.clone();
    child.flags = recipe.template.flags;
    child.label = recipe.template.label;
    child.wake = recipe.template.wake;
    let tool = engine::Tool::Delegate { batch: Box::new([child]) };
    let answer = world.scripted_call(&parent, 93, tool);
    let engine::CallAnswer::Delegated(made) = answer else { panic!("child made: {answer:?}") };
    world.until(Until::SecondAssignment);
    let run = world.assigned.iter().find(|run| run.task == made[0].task).expect("child assignment").clone();
    (world, run)
}

const CUSTOM_CLASSES: &[u8] = br"offer = ['coordinate']
[defaults.reaches]
implementation = 'decide'
[[defaults.reaches.narrow]]
kind = 'implementation'
words = 'Fixes that keep the wire format'
class = 'decide'
[[defaults.sets]]
name = 'core'
patterns = ['src/core/**']
reaches = 'must-ask'
";

pub(super) fn set_project_reaches(world: &mut World, project: u32, text: &[u8], repair_ways: bool) {
    const WAYS: &[u8] = b".temper/ways.toml";
    let home = super::ways::until(world, "the home revision", |world| {
        world.root.project_temper_revision(project).filter(|row| row.number > 0).cloned()
    });
    let previous = home.files.iter().find(|file| file.path.as_ref() == WAYS).map(|file| file.bytes.as_ref());
    let tip = translate::commit(write_project_reaches(world, previous, text, repair_ways));
    // Reopen the home through the real reader; the edited file is not a setting.
    world.drain_cut();
    world.restart_same();
    for _ in 0..STEPS {
        if world.root.project_temper_revision(project).is_some_and(|row| row.commit == Some(tip)) {
            return;
        }
        world.tick();
    }
    panic!("the edited home was not read: {:?}", world.root.project_temper_revision(project));
}

pub(super) fn write_project_reaches(world: &mut World, previous: Option<&[u8]>, text: &[u8], repair_ways: bool) -> u64 {
    const WAYS: &[u8] = b".temper/ways.toml";
    let offer = if repair_ways { b"offer = ['goal', 'change']\n".as_slice() } else { b"offer = ['classes-test']\n" };
    let old = core::str::from_utf8(previous.unwrap_or(offer)).expect("fixture way text");
    let (old, _) = old.split_once("\n[defaults.reaches]\n").unwrap_or((old, ""));
    let edited = [old.as_bytes(), b"\n", text].concat();
    let mut edits = vec![(WAYS.to_vec(), edited.as_slice())];
    if previous.is_none() && repair_ways {
        // Turning the stock catalogue into a written one must still offer the repair ways.
        for stock in temper_protocol_temper_dir::stock_ways() {
            if [b"goal".as_slice(), b"change"].contains(&stock.name) {
                edits.push(([b".temper/ways/", stock.name, b".toml"].concat(), stock.text));
            }
        }
        for (path, body) in [
            (b".temper/charters/goal.md".as_slice(), b"+++\nsettings = 'goal'\n+++\nBuild the goal.\n".as_slice()),
            (
                b".temper/charters/implementer.md".as_slice(),
                b"+++\nsettings = 'implementer'\n+++\nBuild the change.\n".as_slice(),
            ),
            (
                b".temper/charters/reviewer.md".as_slice(),
                b"+++\nsettings = 'reviewer'\n+++\nReview the change.\n".as_slice(),
            ),
        ] {
            edits.push((path.to_vec(), body));
        }
    }
    if previous.is_none() && !repair_ways {
        edits.push((
            b".temper/ways/classes-test.toml".to_vec(),
            b"headline = 'A test way'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n",
        ));
    }
    world.fake_env.limits.limits.files = world.fake_env.limits.limits.files.max(16);
    let largest = edits.iter().map(|(_, text)| text.len()).max().expect("ways file");
    world.fake_env.limits.limits.content_bytes =
        world.fake_env.limits.limits.content_bytes.max(u32::try_from(largest).expect("bounded fixture file"));
    let at_tip: Vec<_> = edits.iter().map(|(path, text)| (path.as_slice(), *text)).collect();
    temper_engine_domain_world::starting::put_files(world, &at_tip)
}

fn last_how(world: &World) -> engine::AskHow {
    let (name, _) = world.protocol.answers.last().expect("rendered answer");
    *world.protocol.asks.get(name).expect("root supplied HOW beside the decision")
}

fn assert_answer(world: &World, answer: &engine::CallAnswer, expected: Option<Reach>, reason: &str) {
    let took = expected.filter(Reach::decided).map(|_| Box::from(b"Small".as_slice()));
    let words = if took.is_some() {
        "Decided: carry on with Small.".to_owned()
    } else {
        match last_how(world) {
            engine::AskHow::Message => format!("Ask: {reason}. Ask your requester with message, as a question."),
            engine::AskHow::Person(person) => {
                format!("Ask: {reason}. Ask person {person} with delegate, a person task addressed to them.")
            }
            engine::AskHow::None => format!(
                "Not decided: {reason}. Nothing you hold asks anyone: decide within your brief, or leave the choice and your recommendation in your result."
            ),
        }
    };
    assert_eq!(*answer, engine::CallAnswer::Decided { took, reach: expected, feedback: None });
    let event = temper_engine_service_vocabulary::tools::render_for_task_page(
        ReplyTo::new(Token::new(1)),
        answer,
        b"decided",
        1024,
        1,
        1024,
        temper_engine_smith::ForgeReadBounds::STOCK,
        None,
        None,
        last_how(world),
    );
    let engine::Event::Worker(engine::WorkerInput::RenderedHostCall { answer, .. }) = event else { panic!("rendered") };
    let jig_domain_core::SettledAnswer::Host { body, error } = answer else { panic!("host text") };
    assert_eq!(body.as_ref(), words.as_bytes());
    assert!(!error);
}

fn assert_row(world: &World, run: &engine::Assignment, expected: Option<Reach>) {
    let rows = rows(world);
    let Some(reach) = expected else {
        assert!(rows.is_empty(), "no person's question means no forge row");
        return;
    };
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!((row.project, row.party, row.task, row.number), (1, 1, run.task, 1));
    assert_eq!(row.reach, reach);
    assert_eq!(row.question.as_ref(), b"Which implementation?");
    assert_eq!(row.took, reach.decided().then_some(0));
    if reach.decided() {
        assert_eq!(row.options.as_ref(), &[Box::from(b"Small".as_slice()), Box::from(b"Broad".as_slice())]);
        assert_eq!(row.why.as_ref(), b"Fits the design");
    } else {
        assert!(row.options.is_empty());
        assert!(row.why.is_empty());
    }
    assert!(!row.overturned);
}

fn change_classes(world: &mut World, run: &engine::Assignment, first: &engine::CallAnswer, completion: u32) {
    set_project_reaches(world, 1, b"[defaults.reaches]\nimplementation = 'decide'\n", false);
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        CALL + 1,
        engine::Call { completion, position: 2, tool: tool(Kind::Implementation) },
    );
    world.send(event);
    world.until(Until::Ready);
    let answer = world.answers.last().expect("next call answered").clone();
    assert_answer(world, &answer, Some(self::reach(Kind::Implementation, Class::Decide, false)), "");
    assert_eq!(rows(world).len(), 2);
    assert_eq!(rows(world)[1].task, run.task);
    assert_eq!(rows(world)[1].party, 1);
    assert_eq!(rows(world)[1].took, Some(0));
    assert_eq!(rows(world)[1].reach, self::reach(Kind::Implementation, Class::Decide, false));
    let before = rows(world);
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        CALL + 2,
        engine::Call { completion, position: 1, tool: tool(Kind::Implementation) },
    );
    world.send(event);
    world.until(Until::Ready);
    assert_eq!(world.answers.last(), Some(first), "the new classes change only later calls");
    assert_eq!(rows(world), before, "replay writes no row");
}

fn overturn(world: &mut World, run: &engine::Assignment) {
    world.scripted_read_inbox(run);
    let turns = live_task(world, run.task).turn();
    park_after_turn(world, run, None, turns);
    world.until(Until::Ready);
    let attempts = world.assigned.len();
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Overturn {
        request: Token::new(80),
        token: Token::new(80),
        party: 1,
        project: 1,
        number: 1,
    })));
    world.until(Until::Ready);
    assert!(rows(world)[0].overturned);
    assert_eq!(world.assigned.len(), attempts, "Overturn alone sends no message");
    let words = b"I overturn your decision. Ask me again with message, as a question, and wait for my answer.";
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task: run.task,
                    words: words.as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(81)),
                    sign_in: world.signed_in.expect("owner"),
                    key: [81; 16],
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
    for _ in 0..STEPS {
        world.tick();
        if world.assigned.len() > attempts {
            break;
        }
    }
    let message = world
        .web_replies
        .iter()
        .find_map(|reply| match reply {
            people::Reply::Outcome(people::Outcome::Said { task, message }) if *task == run.task => Some(*message),
            _ => None,
        })
        .expect("message accepted");
    let woke = world.assigned.last().expect("woken task").clone();
    assert_eq!(woke.task, run.task);
    assert!(woke.attempt > run.attempt, "overturned task wakes");
    world.until(Until::Ready);
    assert!(
        woke.messages.iter().any(|word| word.number == message)
            || world
                .delivered_messages
                .get(&(woke.task, woke.attempt))
                .is_some_and(|messages| messages.contains(&message)),
        "the woken task hears the client's message"
    );
}

#[test]
fn decided_reads_the_dial_with_the_stock_table() {
    use forge_top::DialPosition;
    for (dial, implementation, wording) in [
        (DialPosition::AsSet, false, true),
        (DialPosition::HandsOn, false, false),
        (DialPosition::HandsOff, true, true),
    ] {
        let (mut world, run) = start(true, b"Make a small fix");
        if dial != DialPosition::AsSet {
            set_dial(&mut world, dial);
        }
        for (number, kind, class, decides) in [
            (CALL, Kind::Implementation, Class::Ask, implementation),
            (CALL + 1, Kind::Wording, Class::Decide, wording),
            (CALL + 2, Kind::Money, Class::Wait, false),
        ] {
            let answer = world.scripted_call(&run, number, tool(kind));
            let engine::CallAnswer::Decided { took, reach: Some(reach), feedback: None } = answer else {
                panic!("{dial:?} on {kind:?}: {answer:?}");
            };
            assert_eq!(reach, Reach { dial, ..self::reach(kind, class, false) });
            assert_eq!(took.as_deref(), decides.then_some(b"Small".as_slice()), "{dial:?} on {kind:?}");
        }
        world.close();
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table holds each caller and reach story without another world test")]
fn each_callers_person_and_reach_are_kept() {
    let set_reach = Reach {
        reason: Reason::Set { number: 1, name: set_name(b"core") },
        sets: 1,
        matched: 1,
        ..reach(Kind::Implementation, Class::MustAsk, true)
    };
    let worded = Reach {
        under: 8,
        words: skein_lib::Name::from_checked(b"Fixes that keep the wire format"),
        ..reach(Kind::Implementation, Class::Decide, true)
    };
    let always = Some(Reach { reason: Reason::Always, ..reach(Kind::Wording, Class::MustAsk, true) });
    for case in [
        case(
            "goal here",
            Caller::Goal,
            Kind::Implementation,
            Class::Ask,
            false,
            "implementation asks your person unless their dial is hands-off",
        ),
        case(
            "findings here",
            Caller::Goal,
            Kind::Findings,
            Class::Ask,
            false,
            "findings asks your person unless their dial is hands-off",
        ),
        case("findings away", Caller::Goal, Kind::Findings, Class::Ask, true, ""),
        Case {
            custom: true,
            ..case(
                "old classes without findings",
                Caller::Goal,
                Kind::Findings,
                Class::MustAsk,
                true,
                "findings asks your person, whatever their dial",
            )
        },
        case("goal away", Caller::Goal, Kind::Implementation, Class::Ask, true, ""),
        case("chat", Caller::Chat, Kind::Wording, Class::Decide, false, ""),
        case("person-made untracked task", Caller::PersonTask, Kind::Wording, Class::Decide, false, ""),
        case("standing role", Caller::Standing, Kind::Wording, Class::Decide, false, ""),
        case("served goal", Caller::ServedGoal, Kind::Wording, Class::Decide, false, ""),
        Case {
            reach: None,
            ..case(
                "Goals child",
                Caller::GoalsChild,
                Kind::Wording,
                Class::Decide,
                false,
                "no person is asked through you",
            )
        },
        Case {
            words: b"Asks: always",
            reach: always,
            ..case("always whole", Caller::Goal, Kind::Wording, Class::MustAsk, true, "your words say Asks: always")
        },
        Case {
            words: b"Asks: always\nMake a small fix",
            reach: always,
            ..case("always first", Caller::Goal, Kind::Wording, Class::MustAsk, true, "your words say Asks: always")
        },
        Case {
            words: b"Make a small fix\nAsks: always",
            reach: always,
            ..case("always last", Caller::Goal, Kind::Wording, Class::MustAsk, true, "your words say Asks: always")
        },
        Case {
            words: b"Make a small fix\nAsks: always\nKeep it small",
            reach: always,
            ..case("always middle", Caller::Goal, Kind::Wording, Class::MustAsk, true, "your words say Asks: always")
        },
        case("money", Caller::Goal, Kind::Money, Class::Wait, true, "money always waits for your person"),
        case("other", Caller::Goal, Kind::Other, Class::Wait, true, "other always waits for your person"),
        Case {
            words: b"Make a small fix\nAsks: always later",
            ..case("not an always line", Caller::Goal, Kind::Wording, Class::Decide, false, "")
        },
        Case { custom: true, ..case("custom kind", Caller::Goal, Kind::Implementation, Class::Decide, false, "") },
        Case {
            custom: true,
            paths: &[b"src/core/a.rs"],
            reach: Some(set_reach),
            ..case(
                "custom path",
                Caller::Goal,
                Kind::Implementation,
                Class::MustAsk,
                true,
                "changes to core ask your person, whatever their dial",
            )
        },
        Case {
            custom: true,
            paths: &[b"src/lib.rs"],
            under: 8,
            reach: Some(worded),
            ..case("custom worded item", Caller::Goal, Kind::Implementation, Class::Decide, true, "")
        },
        Case {
            custom: true,
            ..case(
                "missing kind",
                Caller::Goal,
                Kind::Dependency,
                Class::MustAsk,
                true,
                "dependency asks your person, whatever their dial",
            )
        },
        Case {
            after: After::ChangeClasses,
            ..case(
                "new classes in a chat without recipes",
                Caller::Chat,
                Kind::Implementation,
                Class::Ask,
                false,
                "implementation asks your person unless their dial is hands-off",
            )
        },
        Case { after: After::Overturn, ..case("overturn chat", Caller::Chat, Kind::Wording, Class::Decide, false, "") },
        Case {
            after: After::Overturn,
            ..case("overturn standing role", Caller::Standing, Kind::Wording, Class::Decide, false, "")
        },
        Case {
            after: After::Overturn,
            ..case("overturn untracked task", Caller::PersonTask, Kind::Wording, Class::Decide, false, "")
        },
    ] {
        let (mut world, run) = caller(&case);
        if case.away {
            set_dial(&mut world, forge_top::DialPosition::HandsOff);
        }
        let engine::Tool::Decided(mut call) = tool(case.kind) else { panic!("decided") };
        call.paths = case.paths.iter().map(|path| Box::from(*path)).collect();
        call.under = case.under;
        world.scripted_read_inbox(&run);
        eprintln!("{}", case.name);
        let answer = world.scripted_call(&run, CALL, engine::Tool::Decided(call));
        let completion = live_task(&world, run.task).turn();
        let how = match case.caller {
            Caller::Goal | Caller::Chat | Caller::PersonTask | Caller::Standing => engine::AskHow::Person(1),
            Caller::ServedGoal | Caller::GoalsChild => engine::AskHow::Message,
        };
        assert_eq!(last_how(&world), how);
        assert_answer(&world, &answer, case.reach, case.reason);
        assert_row(&world, &run, case.reach);
        match case.after {
            After::Nothing => {}
            After::ChangeClasses => change_classes(&mut world, &run, &answer, completion),
            After::Overturn => overturn(&mut world, &run),
        }
        world.close();
    }
}

fn set_name(name: &[u8]) -> Option<skein_lib::Name<32>> {
    skein_lib::Name::new(name, skein_lib::Grammar::LowercaseDigitsHyphen)
}

#[test]
fn a_dot_temper_path_set_beats_its_ways_decide() {
    use temper_client_protocol_wire::v1 as w;
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method_with, host_change_owner};
    const DEFAULTS: &[u8] = br"offer = ['coordinate']
[defaults.reaches]
tests = 'ask'
[[defaults.sets]]
name = 'budgets'
patterns = ['tools/tiers/budgets.toml']
reaches = 'must-ask'
";
    const WAY: &[u8] = br"headline = 'Build a fix'
start = 'change'
[reaches]
tests = 'decide'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'fixture-build' }
contract = 'change'
";
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { slots: Some(3), ..StoryLimits::default() },
    );
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method_with(
        world,
        ChangeOwner::GoalWithReport,
        false,
        bound,
        &[(b".temper/ways.toml", DEFAULTS), (b".temper/ways/coordinate.toml", WAY)],
    );
    host_change_owner(&mut world);
    let mut request = super::ways::start_request(400, b"Update the tests");
    request.way = Some(b"coordinate".as_slice().into());
    let outcome = super::ways::application(&mut world, 105, w::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, .. } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(live_task(&world, task).requester, tasks::Party::Person(1));
    let builder = super::questions::next_producer(&mut world, task);
    for (number, path, expected, reason) in [
        (
            CALL,
            b"tools/tiers/budgets.toml".as_slice(),
            Reach {
                reason: Reason::Set { number: 1, name: set_name(b"budgets") },
                sets: 1,
                matched: 1,
                ..reach(Kind::Tests, Class::MustAsk, false)
            },
            "changes to budgets ask your person, whatever their dial",
        ),
        (CALL + 1, b"src/lib.rs".as_slice(), reach(Kind::Tests, Class::Decide, false), ""),
    ] {
        let engine::Tool::Decided(mut call) = tool(Kind::Tests) else { unreachable!("decided call") };
        call.paths = Box::new([path.into()]);
        let answer = world.scripted_call(&builder, number, engine::Tool::Decided(call));
        assert_answer(&world, &answer, Some(expected), reason);
    }
    world.close();
}

fn asking_change_world(agent: bool) -> (World, engine::Assignment) {
    let world = World::configured_limits(
        true,
        true,
        false,
        if agent { 1000 } else { 0 },
        Gate { agent, ..Gate::default() },
        None,
        StoryLimits { slots: Some(3), ..StoryLimits::default() },
    );
    tracked_world(world, b"Make the agreed fix")
}

#[test]
fn a_changes_producer_and_repair_ask_their_requester() {
    let (mut world, requester) = asking_change_world(false);
    let change = super::questions::make_change(&mut world, &requester, CALL, engine::ChangeQuestions::Up);
    let producer = super::questions::next_producer(&mut world, change);
    let answer = world.scripted_call(&producer, CALL + 1, tool(Kind::Implementation));
    assert_eq!(last_how(&world), engine::AskHow::Message);
    assert_answer(&world, &answer, None, "no person is asked through you");
    assert_eq!(rows(&world).len(), 0);
    let branch = super::questions::row(&world, change).branch.clone();
    let assigned = world.assigned.len();
    failed_ci_repair(&mut world, &producer, &branch, &[b"build"]);
    let repair = super::reviews::next_assignment(&mut world, assigned);
    assert!(live_task(&world, repair.task).spec.words.starts_with(b"Repair"));
    let answer = world.scripted_call(&repair, CALL + 2, tool(Kind::Implementation));
    assert_eq!(last_how(&world), engine::AskHow::Message);
    assert_answer(&world, &answer, None, "no person is asked through you");
    assert_eq!(rows(&world).len(), 0);
    world.close();
}

#[test]
fn a_changes_review_is_not_told_to_ask_with_a_tool_it_lacks() {
    let (mut world, requester) = asking_change_world(true);
    let change = super::questions::make_change(&mut world, &requester, CALL, engine::ChangeQuestions::Up);
    let producer = super::questions::next_producer(&mut world, change);
    let assigned = world.assigned.len();
    let branch = super::questions::row(&world, change).branch.clone();
    super::reviews::produce(&mut world, &producer, &branch);
    let review = super::reviews::next_assignment(&mut world, assigned);
    let row = live_task(&world, review.task);
    let revision = row.revisions.spec;
    let read = jig_domain_core::ToolFamilies::JIG.read.0;
    let control = jig_domain_core::ToolFamilies::JIG.control.0;
    // The requester grants Control so the review can call decided, but no Message.
    let mut authority = row.authority.clone();
    authority.tools.0 |= control;
    let amendment = temper_engine_domain_world::fixtures::task_amendment(
        None,
        Some(authority),
        b"Judge this choice within the review",
    );
    world.scripted_call(
        &requester,
        CALL + 1,
        engine::Tool::Amend { target: review.task, revision, amendment, keep_parameters: false },
    );
    assert_eq!(live_task(&world, review.task).authority.tools.0, read | control, "{:?}", world.answers);
    let answer = world.scripted_call(&review, CALL + 2, tool(Kind::Implementation));
    assert_eq!(last_how(&world), engine::AskHow::None);
    assert_answer(&world, &answer, None, "no person is asked through you");
    world.close();
}

#[test]
fn a_replayed_decision_reads_how_from_the_caller_now() {
    let (mut world, requester) = asking_change_world(false);
    let change = super::questions::make_change(&mut world, &requester, CALL, engine::ChangeQuestions::Up);
    let producer = super::questions::next_producer(&mut world, change);
    world.scripted_read_inbox(&producer);
    let completion = live_task(&world, producer.task).turn() + 1;
    let call = engine::Call { completion, position: 1, tool: tool(Kind::Implementation) };
    // Keep the decision durable but unrendered. A settled call replays its saved bytes.
    let answer = unrendered_decision(&mut world, &producer, CALL + 1, call.clone());
    assert_eq!(last_how(&world), engine::AskHow::Message);
    world.protocol.pending_renders.clear();
    // Restore the saved decision with a caller that no longer holds Message.
    let mut caller = live_task(&world, producer.task).clone();
    caller.authority.tools.0 &= !jig_domain_core::ToolFamilies::JIG.message.0;
    world.store.seed(
        Box::new([Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(caller))))]),
        Box::new([]),
    );
    world.restart_same();
    world.oracle_settle();
    let before = world.store.rows.clone();
    let replay = unrendered_decision(&mut world, &producer, CALL + 3, call);
    assert_eq!(replay, answer);
    assert_eq!(last_how(&world), engine::AskHow::None);
    assert_answer(&world, &answer, None, "no person is asked through you");
    assert_eq!(world.store.rows, before, "supplying HOW writes no new decision or settled record");
    world.protocol.defer_render = false;
    let (to, name) = world.protocol.pending_renders.pop().expect("the replay's render right");
    world.send(engine::Event::Worker(engine::WorkerInput::RenderedHostCall {
        to,
        answer: jig_domain_core::SettledAnswer::Host { error: false, body: name },
    }));
    world.until(Until::Ready);
    assert_eq!(world.answers.last(), Some(&answer));
    world.close();
}

fn unrendered_decision(
    world: &mut World,
    run: &engine::Assignment,
    name: u64,
    call: engine::Call,
) -> engine::CallAnswer {
    world.protocol.defer_render = true;
    let event = world.protocol.call(CHANNEL, run.task, run.attempt, name, call);
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if !world.protocol.pending_renders.is_empty() {
            world.drain_cut();
            return world.protocol.answers.last().expect("decision to render").1.clone();
        }
    }
    panic!("the named decision reaches the renderer");
}

#[test]
fn a_replay_answers_the_same_after_the_dial_moved() {
    for first in [false, true] {
        let (mut world, run) = start(true, b"Make a small fix");
        set_dial(&mut world, if first { forge_top::DialPosition::HandsOff } else { forge_top::DialPosition::AsSet });
        let call =
            engine::Call { completion: 1, position: 1, tool: tool(temper_protocol_reaches::Kind::Implementation) };
        let event = world.protocol.call(CHANNEL, run.task, run.attempt, CALL, call.clone());
        world.send(event);
        world.until(Until::Ready);
        let original = world.answers.last().unwrap().clone();
        let before = rows(&world);
        set_dial(&mut world, if first { forge_top::DialPosition::AsSet } else { forge_top::DialPosition::HandsOff });
        let answers = world.answers.len();
        let event = world.protocol.call(CHANNEL, run.task, run.attempt, CALL + 1, call);
        world.send(event);
        world.until(Until::Ready);
        assert_eq!(world.answers.len(), answers + 1);
        assert_eq!(world.answers.last(), Some(&original));
        assert_eq!(rows(&world), before, "replay writes no second decision");
        world.close();
    }
}

#[test]
fn a_milestones_goal_judges_for_its_maker_or_no_person() {
    for (requester, away_on, kind, expected) in [
        (tasks::Party::Person(1), false, Kind::Implementation, Some(reach(Kind::Implementation, Class::Ask, false))),
        (tasks::Party::Person(1), true, Kind::Implementation, Some(reach(Kind::Implementation, Class::Ask, true))),
        (tasks::Party::Deployment { project: 1 }, true, Kind::Implementation, None),
    ] {
        let mut world = super::milestones::world();
        let parent = super::milestones::milestone(&mut world, b"Decide what the milestone needs");
        let run = super::milestones::goal_with_words(&mut world, parent, false, b"Judge the implementation");
        assert_eq!(live_task(&world, run.task).requester, tasks::Party::Task(parent));
        world.drain_cut();
        // The gathering is made normally; only its served party varies on restoration.
        let mut milestone = live_task(&world, parent).clone();
        milestone.requester = requester;
        world.store.seed(
            Box::new([Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(milestone))))]),
            Box::new([]),
        );
        world.restart_same();
        world.until(Until::Ready);
        if away_on {
            set_dial(&mut world, forge_top::DialPosition::HandsOff);
        }
        let answer = world.scripted_call(&run, CALL, tool(kind));
        assert_eq!(last_how(&world), engine::AskHow::Message);
        let reason = if expected.is_none() {
            "no person is asked through you"
        } else {
            "implementation asks your person unless their dial is hands-off"
        };
        assert_answer(&world, &answer, expected, reason);
        assert_row(&world, &run, expected);
        world.close();
    }
}

#[test]
fn an_advisor_is_beyond_authority() {
    let (mut world, goal) = start(true, b"Make a small fix");
    let engine::CallAnswer::Delegated(made) = world.scripted_call(
        &goal,
        93,
        engine::Tool::Goal {
            work: engine::RoleWork::default(),
            recipe: None,
            words: Box::from(b"Survey".as_slice()),
            advisor: true,
            agree: false,
        },
    ) else {
        panic!("advisor delegated")
    };
    world.until(Until::SecondAssignment);
    let run = world.assigned.iter().find(|run| run.task == made[0].task).expect("child assignment").clone();
    set_dial(&mut world, forge_top::DialPosition::HandsOff);
    let answer = world.scripted_call(&run, CALL, tool(temper_protocol_reaches::Kind::Implementation));
    assert!(matches!(answer, engine::CallAnswer::ToolDenied { .. }), "{answer:?}");
    let rendered =
        temper_engine_smith::answer_for_tool(&answer, b"decided", 1024, temper_engine_smith::ForgeReadBounds::STOCK);
    assert!(String::from_utf8_lossy(rendered.text()).contains("control"));
    assert_eq!(rows(&world).len(), 0);
    world.close();
}

#[test]
fn decided_answers_in_its_decision() {
    let (mut world, run) = start(true, b"Make a small fix");
    set_dial(&mut world, forge_top::DialPosition::HandsOff);
    world.scripted_read_inbox(&run);
    world.until(Until::Ready);
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        CALL,
        engine::Call { completion: 1, position: 1, tool: tool(temper_protocol_reaches::Kind::Implementation) },
    );
    world.send(event);
    let mut found = false;
    for _ in 0..STEPS {
        for (_, writes) in &world.store.pending {
            if writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge_top::Stored::Decided(_)))) {
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge_top::Stored::Call { answer: forge_top::CallPayload::Decided { took: Some(_), .. }, .. }))), "decision row and named answer share a commit");
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Call(_)))))), "core call shares the decision");
                found = true;
            }
        }
        if found {
            break;
        }
        if let Some(event) = world.events.pop_front() {
            world.send(event);
        } else {
            world.tick();
        }
    }
    assert!(found, "the decoded call answers in its decision");
    world.until(Until::Ready);
    world.close();
}
