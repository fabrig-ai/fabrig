//! Ordered host sections through main/child sessions and native restore.
//! Expected system bodies are handwritten outside literals; concrete history,
//! child results, usage and lower settlement come from the composed routes.
//! Contract: smith/docs/design/domain/run-start.md, sections 1.1 and 1.3, and smith/docs/design/domain/run.md, section 5.3, and smith/docs/design/domain/run-messages.md, section 1, and smith/docs/design/domain/run.md, section 12;
//! skein/docs/foundation/testing-strategy.md, sections 2.3, 6 and 7.

use skein_fake_checkout::Checkout;
use skein_fake_llm_domain::api::{Line, Part, Query, Script, Turn};
use skein_lib::Token;
use skein_world::domain::Span;
use smith_agent_world::{Boundary, Job, Settings, World};
use smith_domain::{run, session::llm, tools};

const MAIN_INSTRUCTIONS: &str = "@brief-main PARENT-INSTRUCTIONS: coordinate this task.\nSeparate role line.";
const CHILD_INPUT: &[u8] = br#"{"brief":"@brief-child CHILD-TASK-ONLY: inspect both mounts.","tools":["inspect"]}"#;
const CHILD_RESULT: &[u8] = b"CHILD-RESULT: parent-change in work; unchanged in archive.";
const FINISH_INPUT: &[u8] = br#"{"report":"The child inspected the changed workspace.","source":"workspace"}"#;

// These literals do not call the production renderer or reproduce its algorithm.
// Duplicate Zulu titles and the intervening Alpha title must stay in host order.
const SECTIONS: &str = "## Zulu PARENT-TITLE-Z\n\nPARENT-BODY-ONE: café\nline one\n\n\
## Alpha PARENT-TITLE-A\n\nPARENT-BODY-TWO: λ ends with LF\n\n\
## Zulu PARENT-TITLE-Z\n\nPARENT-BODY-THREE: 東京\nthird line\n\n";
const GUIDES: &str = "## AGENTS.md in `work`\n\nWORK-GUIDE: inspect data.txt.\n\n\
## AGENTS.md in `archive`\n\nARCHIVE-GUIDE: keep every byte.\n\n";
const MAIN_MECHANICS: &str = "## Tools\n\n\
You can read, list and search the files in the checkout.\n\
You can write and edit files in its writable repositories.\n\n\
## Checkout\n\n\
Your working directory is `work`. Relative paths start there; reach the other directories as `/name/...`. Use `list /` to list their names.\n\
- `work`, which you may change, a git working tree, with checks (hooks `deliver` and `finish` in `.temper/hooks`)\n\
- `archive`, which you may only read, a plain directory\n\n\
## Sub-agents\n\n\
You can ask for a sub-agent: an LLM of its own, working on a brief you write, with tools no wider than \
yours and a share of the ordinary budget above the reserve. Its last message comes back with usage.\n\
A child starts cold: give it a focused brief naming paths, decisions and scope. Inspect-only children may work side by side; a writing child works alone.\n\
It runs on the \
run's main LLM, or pick from: `fake-2`.\n\n\
Call `wait` when you need another message; its result is withheld until messages arrive and returns with them in one request.\n\n\
## Finishing\n\n\
When the work is done, call `finish` with its result. A result outside the host's contract returns \
typed feedback; fix it and call `finish` again. Stopping without `finish` does not finish the run.\n\n\
Report: text up to 1024 bytes, with these host-required fields:\n\
- `source`: nonempty, at most 128 bytes\n\
Extra fields are allowed within the aggregate result byte limit; no field name may repeat.\n";
const MORE_OFFER: &[u8] = b"It may also run on any other model the deployment offers; read_models lists them.";
const MAIN_BUDGET: &str = "\n## Budget\n\nAt open, you have 64 turns and 3599 seconds of wall time. Spend is bounded too.\nKeep 0 turns and 0 seconds to finish. When the ordinary budget is spent, live children close and you finish on that reserve.\nSub-agents share only what is above the reserve. Ask for focused turn or time shares; leaving a part unasked gives the child all of that part left.\n";
const CHILD_MECHANICS: &str = "## Tools\n\n\
You can read, list and search the files in the checkout.\n\n\
## Checkout\n\n\
Your working directory is `work`. Relative paths start there; reach the other directories as `/name/...`. Use `list /` to list their names.\n\
- `work`, which you may change, a git working tree, with checks (hooks `deliver` and `finish` in `.temper/hooks`)\n\
- `archive`, which you may only read, a plain directory\n\n\
## Answering\n\n\
When you are done, end your turn with your answer. The run adds your usage to the result.\n\n\
## Your share\n\n\
At open, your share is 60 turns and 120 seconds. Your answer may hold at most 1024 bytes; anything past it is cut with a marker. Your last turn has no tools: answer with what you have.\n";

fn charter(settings: &Settings, instructions: &str) -> run::Charter {
    use run::charter::{Brief, Endpoint, Grants, Llm, Section, Tools};
    use run::outcome::{FieldRule, OutcomeSpec, TextSpec};
    let llm = Llm {
        context_reference: None,
        effort: None,
        speed: None,
        prices: run::Prices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1_000_000 },
        dialect: 1,
        account: Some(0),
        endpoint: Endpoint(0),
        model: b"fake-1".as_slice().into(),
        window: 65_536,
        output: 4096,
    };
    run::Charter {
        check_timeout: None,
        more: None,
        mode: run::Mode::Finite,
        conversation: false,
        reserve: run::charter::Reserve { turns: 0, time: skein_lib::Duration::ZERO },
        instructions: instructions.as_bytes().into(),
        brief: Brief {
            sections: Box::new([
                Section {
                    title: b"Zulu PARENT-TITLE-Z".as_slice().into(),
                    text: "PARENT-BODY-ONE: café\nline one".as_bytes().into(),
                },
                Section {
                    title: b"Alpha PARENT-TITLE-A".as_slice().into(),
                    text: "PARENT-BODY-TWO: λ ends with LF\n".as_bytes().into(),
                },
                Section {
                    title: b"Zulu PARENT-TITLE-Z".as_slice().into(),
                    text: "PARENT-BODY-THREE: 東京\nthird line".as_bytes().into(),
                },
            ]),
        },
        grants: Grants {
            contract: 1,
            wait: true,
            deliver: None,
            save: false,
            tools: Tools { inspect: true, modify: true, shell: false },
            agents: true,
            host_tools: Box::new([]),
        },
        outcome: OutcomeSpec {
            change: None,
            verdicts: Box::new([]),
            report: Some(TextSpec {
                max: 1024,
                fields: Box::new([FieldRule {
                    optional: false,
                    name: b"source".as_slice().into(),
                    max: 128,
                    line: None,
                }]),
            }),
            failure: None,
        },
        budget: settings.budget,
        models: Box::new([Llm { effort: None, model: b"fake-2".as_slice().into(), ..llm.clone() }]),
        llm,
        conventions: Some(run::Conventions {
            guide: b"AGENTS.md".as_slice().into(),
            hooks: Some(b".temper/hooks".as_slice().into()),
        }),
        resume: settings.resume,
        waiting: settings.waiting,
    }
}

fn workspace() -> (Checkout, run::Workspace) {
    let mut disk = Checkout::new();
    disk.mkdir(b"work");
    disk.mkdir(b"archive");
    disk.write(b"work/AGENTS.md", b"WORK-GUIDE: inspect data.txt.\n");
    disk.write(b"archive/AGENTS.md", b"ARCHIVE-GUIDE: keep every byte.");
    disk.write(b"work/.temper/hooks/deliver", b"#!checks");
    disk.link(b"work/.temper/hooks/finish", b"deliver");
    disk.write(b"archive/.temper/hooks/deliver", b"#!readonly-check-must-not-run");
    disk.link(b"archive/.temper/hooks/finish", b"deliver");
    disk.write(b"work/.git/HEAD", b"host-owned-git-metadata");
    disk.write(b"work/data.txt", b"old");
    disk.write(b"archive/data.txt", b"unchanged");
    let mounted = run::Workspace {
        directories: Box::new([
            run::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                name: b"work".as_slice().into(),
                root: Token::new(disk.root(b"work")),
                writable: true,
                git: true,
                conflicts: Box::new([]),
            },
            run::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                name: b"archive".as_slice().into(),
                root: Token::new(disk.root(b"archive")),
                writable: false,
                git: false,
                conflicts: Box::new([]),
            },
        ]),
    };
    (disk, mounted)
}

fn call(name: &[u8], arguments: &[u8]) -> Line {
    Line::Call { name: name.into(), arguments: arguments.into() }
}

fn calls(lines: Vec<Line>, tokens: u64) -> Turn {
    smith_agent_world::fixture::calls(lines.into(), tokens)
}

fn says(text: &[u8], tokens: u64) -> Turn {
    smith_agent_world::fixture::says(Box::new([Line::Text { text: text.into() }]), tokens)
}

fn typed_scripts() -> Box<[Script]> {
    Box::new([
        Script {
            pace: None,
            cue: b"@brief-main".as_slice().into(),
            turns: Box::new([
                calls(vec![call(b"read", br#"{"path":"data.txt"}"#)], 2),
                calls(vec![call(b"edit", br#"{"path":"data.txt","edits":[{"old":"old","new":"parent-change"}]}"#)], 3),
                calls(vec![call(b"write", br#"{"path":"../archive/data.txt","content":"forbidden-main"}"#)], 5),
                calls(vec![call(b"sub_agent", CHILD_INPUT)], 7),
                calls(vec![call(b"finish", FINISH_INPUT)], 11),
            ]),
        },
        Script {
            pace: None,
            cue: b"@brief-child".as_slice().into(),
            turns: Box::new([
                calls(
                    vec![call(b"read", br#"{"path":"data.txt"}"#), call(b"read", br#"{"path":"../archive/data.txt"}"#)],
                    13,
                ),
                calls(
                    vec![call(
                        b"edit",
                        br#"{"path":"data.txt","edits":[{"old":"parent-change","new":"forbidden-child"}]}"#,
                    )],
                    17,
                ),
                says(CHILD_RESULT, 19),
            ]),
        },
    ])
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    skein_lib::bytes::find(bytes, part).is_some()
}

fn feedback_has(query: &Query, part: &[u8]) -> bool {
    query
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|item| matches!(item, Part::ToolOutput { output, is_error: true, .. } if contains(output, part)))
}

fn expected_main(instructions_literal: &str) -> Vec<u8> {
    [instructions_literal, SECTIONS, GUIDES, MAIN_MECHANICS, MAIN_BUDGET].concat().into_bytes()
}

fn typed_openings(world: &World) {
    let main_system = expected_main("@brief-main PARENT-INSTRUCTIONS: coordinate this task.\nSeparate role line.\n\n");
    let child_system =
        ["@brief-child CHILD-TASK-ONLY: inspect both mounts.\n\n", GUIDES, CHILD_MECHANICS].concat().into_bytes();
    let main = world.prompts().iter().filter(|query| query.system.starts_with(b"@brief-main")).collect::<Vec<_>>();
    let child = world.prompts().iter().filter(|query| query.system.starts_with(b"@brief-child")).collect::<Vec<_>>();
    assert_eq!(main.len(), 5, "seen main turns, including child result and accepted finish");
    assert_eq!(child.len(), 3, "seen child reads, denied edit and terminal answer");
    assert_eq!(main.len() + child.len(), world.prompts().len());
    for query in &main {
        assert_eq!(query.system.as_ref(), main_system, "literal complete ordered main system");
        assert_eq!(query.model.as_ref(), b"fake-1");
    }
    for query in &child {
        assert_eq!(query.system.as_ref(), child_system, "literal task, seen guides and narrowed mechanics");
        for sentinel in [
            b"PARENT-INSTRUCTIONS".as_slice(),
            b"PARENT-TITLE-Z",
            b"PARENT-TITLE-A",
            b"PARENT-BODY-ONE",
            b"PARENT-BODY-TWO",
            b"PARENT-BODY-THREE",
        ] {
            assert!(!contains(&query.system, sentinel), "parent payload must not implicitly reach child: {sentinel:?}");
        }
        assert_eq!(
            query.tools.iter().map(|tool| tool.name.as_ref()).collect::<Vec<_>>(),
            [b"read".as_slice(), b"list", b"search"]
        );
    }
    assert!(main.iter().any(|query| feedback_has(query, b"ReadOnly")));
    assert!(child.iter().any(|query| feedback_has(query, b"UnknownTool")));
    assert!(main[4].messages.iter().flat_map(|message| &message.parts).any(|part| {
        matches!(part, Part::ToolOutput { output, is_error: false, .. } if output.starts_with(CHILD_RESULT) && contains(output, b"\n\nChild usage: used 3 turns"))
    }));
}

#[test]
fn more_follows_main_sub_agent_offer_with_or_without_listed_models() {
    for (listed, expected) in [
        (
            true,
            b"It runs on the run's main LLM, or pick from: `fake-2`.\n\
It may also run on any other model the deployment offers; read_models lists them.\n\nCall `wait`"
                .as_slice(),
        ),
        (
            false,
            b"It runs on the run's main LLM.\n\
It may also run on any other model the deployment offers; read_models lists them.\n\nCall `wait`",
        ),
    ] {
        let settings = Settings { job: Job::Reporting, network: Span::millis(1, 1), ..Settings::calm(1101) };
        let (disk, mounted) = workspace();
        let mut policy = charter(&settings, MAIN_INSTRUCTIONS);
        if !listed {
            policy.models = Box::new([]);
        }
        policy.more = Some(MORE_OFFER.into());
        let scripts = Box::new([Script {
            pace: None,
            cue: b"@brief-main".as_slice().into(),
            turns: Box::new([calls(vec![call(b"finish", FINISH_INPUT)], 2)]),
        }]);
        let mut world = World::with_workspace_scripts_charter(settings, None, Some(mounted), disk, scripts, policy);
        world.run(10_000);
        let [main] = world.prompts() else { panic!("expected one main prompt: {:?}", world.trace()) };
        assert!(contains(&main.system, expected), "{}", String::from_utf8_lossy(&main.system));
    }
}

#[test]
fn a_confined_agent_describes_command_reach_in_its_whole_main_system_text() {
    let settings =
        Settings { job: Job::Reporting, host_reach: true, network: Span::millis(1, 1), ..Settings::calm(1101) };
    let (disk, mounted) = workspace();
    let mut charter = charter(&settings, MAIN_INSTRUCTIONS);
    charter.grants.tools.shell = true;
    let mut world =
        World::with_workspace_scripts_charter(settings, None, Some(mounted), disk, typed_scripts(), charter);
    world.run(10_000);
    let mechanics = MAIN_MECHANICS.replace(
        "You can write and edit files in its writable repositories.\n",
        "You can write and edit files in its writable repositories.\nYou can run shell commands.\nCommands reach only the checkout, the machine's programs, read-only, and a scratch directory of their own, `$HOME` and `$TMPDIR`; any other path fails with *permission denied*.\n",
    );
    let expected = [MAIN_INSTRUCTIONS, "\n\n", SECTIONS, GUIDES, &mechanics, MAIN_BUDGET].concat();
    assert_eq!(world.prompts().first().expect("main opened").system.as_ref(), expected.as_bytes());
}

#[test]
fn ordered_sections_and_instructions_reach_main_but_child_receives_only_its_own_task() {
    let settings = Settings { job: Job::Reporting, network: Span::millis(1, 1), ..Settings::calm(1101) };
    let (disk, mounted) = workspace();
    let readonly = disk.tree(b"archive");
    let roots = mounted.directories.iter().map(|directory| directory.root).collect::<Vec<_>>();
    let mut world = World::with_workspace_scripts_charter(
        settings,
        None,
        Some(mounted),
        disk,
        typed_scripts(),
        charter(&settings, MAIN_INSTRUCTIONS),
    );
    world.run(10_000);
    typed_openings(&world);
    assert_eq!(world.disk().content(b"work/data.txt"), Some(b"parent-change".as_slice()));
    assert_eq!(world.disk().content(b"work/.git/HEAD"), Some(b"host-owned-git-metadata".as_slice()));
    assert_eq!(world.disk().tree(b"archive"), readonly);
    let stores = world
        .boundaries()
        .iter()
        .filter_map(|(_, boundary)| {
            if let Boundary::Io { op: tools::Op::Store { at, content, .. } } = boundary {
                Some((at.root, at.path.as_ref(), content.as_ref()))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(stores, [(roots[0], b"data.txt".as_slice(), b"parent-change".as_slice())]);
    let loads = world
        .boundaries()
        .iter()
        .filter_map(|(_, boundary)| {
            if let Boundary::Io { op: tools::Op::Load { at, .. } } = boundary {
                Some((at.root, at.path.as_ref()))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        loads.iter().filter(|(root, path)| *root == roots[0] && *path == b"data.txt").count(),
        3,
        "main's read and edit reload, then child's read"
    );
    assert_eq!(loads.iter().filter(|(root, path)| *root == roots[1] && *path == b"data.txt").count(), 1);
    assert_eq!(world.turns().len(), 5);
    assert_eq!(world.turns().iter().map(|turn| turn.sequence).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
    let delegated = &world.turns()[3];
    let child_call = delegated
        .messages
        .iter()
        .flat_map(|message| &message.content)
        .find_map(|block| match block {
            llm::Block::ToolCall(llm::ToolCall { id, name, input, call: llm::Decoded::Historical, .. })
                if name.as_ref() == b"sub_agent" && input.as_ref() == CHILD_INPUT =>
            {
                Some(id)
            }
            llm::Block::Opaque { .. }
            | llm::Block::Refusal { .. }
            | llm::Block::Text { .. }
            | llm::Block::ToolCall { .. }
            | llm::Block::ToolResult { .. } => None,
        })
        .expect("persisted raw child-task call");
    assert_eq!(
        delegated
            .messages
            .iter()
            .flat_map(|message| &message.content)
            .filter(|block| {
                matches!(block, llm::Block::ToolResult { id, result: llm::Returned::Text {
                text, error: false, replay: None
            }} if id == child_call && text.starts_with(CHILD_RESULT) && contains(text, b"\n\nChild usage: used 3 turns"))
            })
            .count(),
        1,
        "seen child result is paired once with its caller's concrete Turn"
    );
    assert!(matches!(world.answer(), run::Answer::Accepted {
        outcome: run::outcome::Declared::Report(report), turns: 5, ..
    } if report.text.as_ref() == b"The child inspected the changed workspace."
        && report.fields.as_ref() == [run::outcome::Field {
            name: b"source".as_slice().into(), value: b"workspace".as_slice().into()
        }]));
    assert!(world.checked().is_empty() && world.pushes().is_empty() && world.host_submissions().is_empty());
    assert!(world.judged().0 > 0 && world.judged().1 > 0);
}

#[test]
fn the_first_provider_request_contains_the_carried_messages_with_the_briefs_instruction() {
    let settings = Settings { job: Job::Reporting, network: Span::millis(1, 1), ..Settings::calm(1191) };
    for has_brief in [true, false] {
        let mut charter = charter(&settings, "@carried-opening");
        if !has_brief {
            charter.brief.sections = Box::new([]);
        }
        let (disk, mounted) = workspace();
        let start = smith_domain::Event::Start(smith_domain::Start {
            messages: Box::new([
                run::Message {
                    finish_requested: false,
                    name: Token::new(99),
                    label: b"person".as_slice().into(),
                    text: b"first".as_slice().into(),
                },
                run::Message {
                    finish_requested: false,
                    name: Token::new(0),
                    label: b"person".as_slice().into(),
                    text: b"second".as_slice().into(),
                },
            ]),
            window: smith_domain::Window { turns: 100, bytes: u64::MAX },
            workspace: Some(mounted),
            grants: Box::new([smith_domain::Grant {
                renewable: true,
                name: smith_domain::GrantName { account: 0, generation: 1 },
                valid: skein_lib::Duration::from_secs(7200),
            }]),
            ..smith_domain_fixtures::start(Token::new(1), charter)
        });
        let scripts = Box::new([Script {
            pace: None,
            cue: b"@carried-opening".as_slice().into(),
            turns: Box::new([calls(vec![call(b"finish", FINISH_INPUT)], 1)]),
        }]);
        let mut world = World::with_workspace_scripts_start(settings, disk, scripts, start);
        world.run(10_000);
        assert_eq!(world.prompts().len(), 1, "an immediate finish takes one seen request; answer={:?}", world.answer());
        let expected: &[u8] = if has_brief {
            b"Begin the work your brief describes.\n\nperson: first\n\nperson: second"
        } else {
            b"person: first\n\nperson: second"
        };
        let messages: Vec<_> = world.prompts()[0]
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .filter_map(|part| match part {
                Part::Text { text } => Some(text.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(messages, [expected]);
        let mut referee =
            skein_world::domain::Referee::new(smith_agent_world::messages_referee::Meeting::new(0, settings.waiting));
        for (at, seen) in world.messages_seen() {
            referee.observe(*at, seen.clone(), &mut Vec::new());
        }
        assert_eq!(
            referee.verdict(),
            skein_world::domain::Verdict::Passed,
            "seen carried opening and finish satisfy the message oracle"
        );
        assert_eq!(world.turns().len(), 1);
        assert!(world.messages_seen().iter().any(|(_, seen)| matches!(seen, smith_agent_world::messages_referee::Seen::Turn { read: Some(name), .. } if *name == Token::new(0))));
    }
}

#[test]
fn the_request_after_a_crossed_finish_contains_the_call_answer_and_queued_messages_together() {
    use skein_lib::{Duration, Time};
    use skein_world::domain::{Referee, Verdict};
    use smith_agent_world::messages_referee::{Meeting, Seen};
    for wait in [true, false] {
        let settings = Settings {
            job: Job::Reporting,
            network: Span::millis(0, 0),
            provider: skein_fake_llm_domain::Config {
                latency_min: Duration::from_millis(100),
                latency_max: Duration::from_millis(100),
                ..Settings::calm(1192).provider
            },
            ..Settings::calm(1192)
        };
        let mut charter = charter(&settings, "@finish-crossing");
        charter.grants.wait = wait;
        let scripts = Box::new([Script {
            pace: None,
            cue: b"@finish-crossing".as_slice().into(),
            turns: Box::new([
                calls(vec![call(b"finish", FINISH_INPUT)], 1),
                calls(vec![call(b"finish", FINISH_INPUT)], 1),
            ]),
        }]);
        let mut world = World::with_workspace_scripts_charter(settings, None, None, Checkout::new(), scripts, charter);
        world.message_at(
            Time::ZERO.saturating_add(Duration::from_millis(50)),
            Token::new(0),
            b"person".as_slice().into(),
            b"late work".as_slice().into(),
        );
        world.run(10_000);
        assert_eq!(world.prompts().len(), if wait { 2 } else { 1 });
        assert!(matches!(world.answer(), run::Answer::Accepted { .. }));
        if wait {
            let query = &world.prompts()[1];
            assert!(query.messages.iter().flat_map(|message| &message.parts).any(|part| matches!(part,
                Part::ToolOutput { output, is_error: false, .. } if output.as_ref() == b"Finish was not accepted because messages arrived. Read them before finishing.")));
            assert!(matches!(query.messages.last().expect("queued work").parts.as_ref(),
                [Part::Text { text }] if text.as_ref() == b"person: late work"));
            let mut referee = Referee::new(Meeting::new(0, settings.waiting));
            for (at, seen) in world.messages_seen() {
                referee.observe(*at, seen.clone(), &mut Vec::new());
            }
            assert_eq!(referee.verdict(), Verdict::Passed);
            assert!(world.messages_seen().iter().any(
                |(_, seen)| matches!(seen, Seen::Turn { number: 2, read: Some(name), .. } if *name == Token::new(0))
            ));
            assert!(
                world.messages_seen().iter().any(|(_, seen)| matches!(seen, Seen::Turn { number: 1, read: None, .. }))
            );
        } else {
            assert!(world.facts().iter().any(|fact| matches!(fact, smith_domain::Fact::Run {
                fact: run::facts::Fact { kind: run::facts::FactKind::MessageUnread { name, .. }, .. }, opening: _
            } if *name == Token::new(0))));
        }
    }
}

#[test]
fn a_wait_is_answered_with_its_message_in_one_request() {
    use skein_lib::{Duration, Time};
    for queued in [true, false] {
        let settings = Settings {
            job: Job::Reporting,
            network: Span::millis(0, 0),
            provider: skein_fake_llm_domain::Config {
                latency_min: Duration::from_millis(100),
                latency_max: Duration::from_millis(100),
                ..Settings::calm(1193).provider
            },
            ..Settings::calm(1193)
        };
        let scripts = Box::new([Script {
            pace: None,
            cue: b"@deferred-wait".as_slice().into(),
            turns: Box::new([calls(vec![call(b"wait", b"{}")], 1), calls(vec![call(b"finish", FINISH_INPUT)], 1)]),
        }]);
        let mut world = World::with_workspace_scripts_charter(
            settings,
            None,
            None,
            Checkout::new(),
            scripts,
            charter(&settings, "@deferred-wait"),
        );
        world.message_at(
            Time::ZERO.saturating_add(Duration::from_millis(if queued { 50 } else { 250 })),
            Token::new(0),
            b"person".as_slice().into(),
            b"follow up".as_slice().into(),
        );
        world.run(10_000);
        assert!(matches!(world.answer(), run::Answer::Accepted { turns: 2, .. }));
        assert_eq!(world.prompts().len(), 2, "the wait adds no provider completion before the waking exchange");
        let request = &world.prompts()[1];
        assert!(request.messages.iter().flat_map(|message| &message.parts).any(|part| matches!(part,
            Part::ToolOutput { output, is_error: false, .. } if output.as_ref() == b"Messages arrived. Read them before continuing.")));
        assert!(matches!(request.messages.last().expect("waking offer").parts.as_ref(),
            [Part::Text { text }] if text.as_ref() == b"person: follow up"));
        assert_eq!(world.waiting().len(), usize::from(!queued));
        assert_eq!(
            world.turn_metadata().iter().map(|(_, read, _)| *read).collect::<Vec<_>>(),
            [None, Some(Token::new(0))]
        );
    }
}

fn parked_wait(settings: &Settings, scripts: Box<[Script]>, charter: run::Charter) -> World {
    let mut first = World::with_workspace_scripts_charter(*settings, None, None, Checkout::new(), scripts, charter);
    first.run(10_000);
    first
}

fn saved_wait(first: &World) -> (smith_domain::Transcript, Box<[u8]>) {
    let saved = smith_domain::Transcript {
        version: smith_domain::session::record::VERSION,
        endpoint: Some(llm::Endpoint(0)),
        dialect: 1,
        turns: first.turns().to_vec().into(),
    };
    let call = first.turns()[0]
        .messages
        .iter()
        .flat_map(|message| &message.content)
        .find_map(|block| match block {
            llm::Block::ToolCall(llm::ToolCall { id, name, .. }) if name.as_ref() == b"wait" => Some(id.clone()),
            llm::Block::ToolCall { .. }
            | llm::Block::Text { .. }
            | llm::Block::Opaque { .. }
            | llm::Block::Refusal { .. }
            | llm::Block::ToolResult { .. } => None,
        })
        .expect("seen wait identity");
    (saved, call)
}

fn resume_on_message(
    settings: &Settings,
    scripts: Box<[Script]>,
    charter: run::Charter,
    saved: smith_domain::Transcript,
    message: run::Message,
) -> World {
    use skein_lib::Duration;
    let start = smith_domain::Event::Start(smith_domain::Start {
        activation: 2,
        window: smith_domain::Window { turns: u32::MAX, bytes: u64::MAX },
        transcript: Some(saved),
        grants: Box::new([smith_domain::Grant {
            renewable: true,
            name: smith_domain::GrantName { account: 0, generation: 1 },
            valid: Duration::from_secs(7200),
        }]),
        messages: Box::new([message]),
        ..smith_domain_fixtures::start(Token::new(1), charter)
    });
    World::with_workspace_scripts_start(*settings, Checkout::new(), scripts, start)
}

#[test]
fn a_wait_withheld_through_a_park_is_supplied_on_resuming() {
    use skein_lib::Duration;
    let settings = Settings {
        job: Job::Reporting,
        waiting: Duration::from_secs(1),
        network: Span::millis(0, 0),
        ..Settings::calm(1194)
    };
    let scripts = Box::new([Script {
        pace: None,
        cue: b"@parked-wait".as_slice().into(),
        turns: Box::new([calls(vec![call(b"wait", b"{}")], 1), calls(vec![call(b"finish", FINISH_INPUT)], 1)]),
    }]);
    let first = parked_wait(&settings, scripts.clone(), charter(&settings, "@parked-wait"));
    assert!(matches!(first.answer(), run::Answer::Parked { turns: 1, .. }));
    assert_eq!(first.prompts().len(), 1);
    let (saved, call) = saved_wait(&first);
    assert!(
        !first.turns()[0]
            .messages
            .iter()
            .flat_map(|message| &message.content)
            .any(|block| matches!(block, llm::Block::ToolResult { id, .. } if *id == call))
    );
    let resumed = Settings { resume: true, ..settings };
    let mut next = resume_on_message(
        &resumed,
        scripts,
        charter(&resumed, "@parked-wait"),
        saved,
        run::Message {
            finish_requested: false,
            name: Token::new(0),
            label: b"person".as_slice().into(),
            text: b"waking line".as_slice().into(),
        },
    );
    next.run(10_000);
    assert!(matches!(next.answer(), run::Answer::Accepted { turns: 1, .. }));
    assert_eq!(next.prompts().len(), 1);
    assert!(matches!(next.prompts()[0].messages.last().expect("waking result").parts.as_ref(),
        [Part::ToolOutput { id, output, is_error: false }] if *id == call && output.ends_with(b"person: waking line")));
    assert_eq!(next.turns()[0].sequence, 2);
    assert_eq!(next.turn_metadata()[0].1, Some(Token::new(0)));
    let mut referee =
        skein_world::domain::Referee::new(smith_agent_world::messages_referee::Meeting::new(1, settings.waiting));
    for (at, seen) in next.messages_seen() {
        referee.observe(*at, seen.clone(), &mut Vec::new());
    }
    assert_eq!(
        referee.verdict(),
        skein_world::domain::Verdict::Passed,
        "seen restored wait output crosses the offered-person fence"
    );
}

const CHAT_ORDINARY: u32 = 4;
const CHAT_RESERVE: u32 = 1;
const CHAT_BOUND: u32 = CHAT_ORDINARY + CHAT_RESERVE;
const CHAT_CUE: &str = "@bounded-chat";
const CHAT_REPLY: &[u8] = b"Task 2 landed.";
const DELEGATE_RESULT: Token = Token::new(73);
const DELEGATE_WORDS: &[u8] = b"Result from task 2: landed.";

fn bounded_chat(settings: &Settings) -> run::Charter {
    let mut charter = charter(settings, CHAT_CUE);
    charter.mode = run::Mode::Open;
    charter.budget.turns = CHAT_BOUND;
    charter.reserve = run::charter::Reserve { turns: CHAT_RESERVE, time: skein_lib::Duration::from_secs(300) };
    charter.grants.host_tools = Box::new([run::HostTool {
        reserve: false,
        name: b"recall".as_slice().into(),
        description: b"Read a note from the host".as_slice().into(),
        schema: br#"{"type":"object"}"#.as_slice().into(),
        effect: run::HostEffect::Read,
        timeout: skein_lib::Duration::from_secs(1),
    }]);
    charter
}

fn wake_bounded_chat(seed: u64, after_wait: Vec<Turn>, message: run::Message) -> (World, World) {
    let settings = Settings {
        job: Job::Reporting,
        waiting: skein_lib::Duration::from_secs(1),
        network: Span::millis(0, 0),
        ..Settings::calm(seed)
    };
    let scripts = Box::new([Script {
        pace: None,
        cue: CHAT_CUE.as_bytes().into(),
        turns: std::iter::once(calls(vec![call(b"wait", b"{}")], 1)).chain(after_wait).collect(),
    }]);
    let first = parked_wait(&settings, scripts.clone(), bounded_chat(&settings));
    let (saved, _) = saved_wait(&first);
    let resumed = Settings { resume: true, ..settings };
    let mut next = resume_on_message(&resumed, scripts, bounded_chat(&resumed), saved, message);
    next.run(10_000);
    (first, next)
}

fn assert_bounded_chat_reply(world: &World, completions: u32, fence: Token, note: &[u8], reply_text: &[u8]) {
    use skein_fake_llm_domain::api::ToolChoice;
    assert_eq!(world.completions().len(), completions as usize);
    assert_eq!(world.turns().len(), completions as usize);
    let (last, ordinary) = world.prompts().split_last().expect("the last reply was requested");
    assert_eq!(ordinary.len(), completions as usize - 1);
    assert!(ordinary.iter().all(|query| query.choice == ToolChoice::Auto));
    assert_eq!(last.choice, ToolChoice::None);
    assert!(
        last.messages
            .iter()
            .flat_map(|message| &message.parts)
            .any(|part| { matches!(part, Part::Text { text } if text.starts_with(note)) })
    );
    let reply = world.turns().last().expect("the last reply was committed");
    assert!(
        reply
            .messages
            .iter()
            .flat_map(|message| &message.content)
            .any(|block| { matches!(block, llm::Block::Text { text, .. } if text.as_ref() == reply_text) })
    );
    assert_eq!(world.turn_metadata().last().expect("last reply metadata").1, Some(fence));
    assert!(matches!(world.waiting(), [(_, read)] if *read == Some(fence)));
    assert!(
        matches!(world.answer(), run::Answer::Parked { turns, spent, .. }
        if *turns == completions && spent.turns == completions),
        "{:?}",
        world.answer()
    );
}

#[test]
fn a_delegate_result_wakes_open_with_a_fresh_turn_budget() {
    let ordinary =
        (0..CHAT_ORDINARY).map(|note| calls(vec![call(b"recall", format!(r#"{{"note":{note}}}"#).as_bytes())], 1));
    let after_wait = ordinary.chain([says(CHAT_REPLY, 1), says(b"Must not be requested", 1)]).collect();
    let (first, next) = wake_bounded_chat(
        1196,
        after_wait,
        run::Message {
            finish_requested: false,
            name: DELEGATE_RESULT,
            label: b"2".as_slice().into(),
            text: DELEGATE_WORDS.into(),
        },
    );

    assert_bounded_chat_reply(
        &next,
        CHAT_BOUND,
        DELEGATE_RESULT,
        b"The ordinary budget is spent. Reply now",
        CHAT_REPLY,
    );
    for (turn, query) in next.turns().iter().zip(next.prompts()).take(CHAT_ORDINARY as usize) {
        assert!(query.tools.iter().any(|tool| tool.name.as_ref() == b"recall"));
        assert!(
            turn.messages
                .iter()
                .flat_map(|message| &message.content)
                .any(|block| { matches!(block, llm::Block::ToolCall(call) if call.name.as_ref() == b"recall") })
        );
    }
    let (saved, _) = saved_wait(&first);
    let prefix = saved_prompt_messages(&saved);
    let opening = &next.prompts()[0];
    assert_eq!(&opening.messages[..prefix.len()], prefix.as_slice(), "saved turns stay an unchanged prefix");
    assert!(matches!(opening.messages.last().expect("waking result").parts.as_ref(),
        [Part::ToolOutput { output, .. }] if output.ends_with(DELEGATE_WORDS)));
    assert!(matches!(first.answer(), run::Answer::Parked { turns: 1, .. }));
    assert_eq!(next.turns()[0].sequence, saved.turns[0].sequence + 1);
}

#[test]
fn a_start_carried_finish_request_spends_only_the_open_reserve() {
    const CLOSE: Token = Token::new(74);
    const GOODBYE: &[u8] = b"Goodbye.";
    let (_, next) = wake_bounded_chat(
        1197,
        vec![says(GOODBYE, 1), says(b"Must not be requested", 1)],
        run::Message {
            finish_requested: true,
            name: CLOSE,
            label: b"person".as_slice().into(),
            text: b"Close the conversation".as_slice().into(),
        },
    );
    assert_bounded_chat_reply(&next, CHAT_RESERVE, CLOSE, b"The host requested wind-down. Reply now", GOODBYE);
}

#[test]
fn a_parked_open_run_resumes_on_the_delegate_result_without_a_new_begin() {
    use skein_fake_llm_domain::api::{Message, Role};
    use skein_lib::Duration;
    const RESULT_MESSAGE: Token = Token::new(73);
    const REPLY: &[u8] = b"Task 2 landed at 4acedd81.";
    const REPLYING: &[u8] = b"## Replying\n\nEnd your turn with text to reply; a reply does not end the conversation. The run then waits as for `wait`, but with no call to answer: the next messages come as a user message, at once if any came while you worked. To wait without replying, call `wait` with no text.\n";
    let settings = Settings {
        job: Job::Reporting,
        waiting: Duration::from_secs(1),
        network: Span::millis(0, 0),
        ..Settings::calm(1195)
    };
    let scripts = Box::new([Script {
        pace: None,
        cue: b"@parked-delegate-result".as_slice().into(),
        turns: Box::new([calls(vec![call(b"wait", b"{}")], 1), says(REPLY, 1)]),
    }]);
    let mut opening = charter(&settings, "@parked-delegate-result");
    opening.mode = run::Mode::Open;
    let first = parked_wait(&settings, scripts.clone(), opening);
    assert!(matches!(first.answer(), run::Answer::Parked { turns: 1, .. }));
    assert_eq!(first.prompts().len(), 1);
    assert!(matches!(first.prompts()[0].messages[0].parts.as_ref(),
        [Part::Text { text }] if text.as_ref() == SECTIONS.as_bytes()));
    let (saved, wait_id) = saved_wait(&first);
    let saved_messages = saved_prompt_messages(&saved);
    let resumed = Settings { resume: true, ..settings };
    let mut opening = charter(&resumed, "@parked-delegate-result");
    opening.mode = run::Mode::Open;
    let mut next = resume_on_message(
        &resumed,
        scripts,
        opening,
        saved,
        run::Message {
            finish_requested: false,
            name: RESULT_MESSAGE,
            label: b"2".as_slice().into(),
            text: b"Result from task 2:\n4acedd81".as_slice().into(),
        },
    );
    next.run(10_000);
    assert_eq!(next.prompts().len(), 1, "one new completion answers the waking result");
    let request = &next.prompts()[0];
    assert_eq!(
        &request.messages[..saved_messages.len()],
        saved_messages.as_slice(),
        "saved messages remain an unchanged ordered prefix"
    );
    assert!(
        matches!(&request.messages[saved_messages.len()..],
        [Message { role: Role::User, parts }] if matches!(parts.as_ref(),
            [Part::ToolOutput { id, output, is_error: false }]
            if *id == wait_id && output.strip_prefix(smith_agent_world::fixture::RESUME) == Some(b"\n\n2: Result from task 2:\n4acedd81".as_slice()))),
        "the waking instruction precedes the exact delegate result: {:?}",
        &request.messages[saved_messages.len()..]
    );
    assert!(contains(&request.system, REPLYING));
    assert!(request.tools.iter().any(|tool| tool.name.as_ref() == b"wait"));
    assert!(matches!(next.answer(), run::Answer::Parked { turns: 1, .. }));
    assert_eq!(next.turns().len(), 1);
    assert_eq!(next.turns()[0].sequence, 2);
    assert!(
        next.turns()[0]
            .messages
            .iter()
            .flat_map(|message| &message.content)
            .any(|block| matches!(block, llm::Block::Text { text, .. } if text.as_ref() == REPLY))
    );
    assert_eq!(
        next.turn_metadata().iter().map(|(_, read, _)| *read).collect::<Vec<_>>(),
        [Some(RESULT_MESSAGE)],
        "the seen told turn reads the result exactly once"
    );
}

fn saved_prompt_messages(saved: &smith_domain::Transcript) -> Vec<skein_fake_llm_domain::api::Message> {
    use skein_fake_llm_domain::api::{Message, Role};
    saved
        .turns
        .iter()
        .flat_map(|turn| &turn.messages)
        .map(|message| Message {
            role: match message.role {
                llm::Role::User => Role::User,
                llm::Role::Assistant => Role::Assistant,
            },
            parts: message
                .content
                .iter()
                .map(|block| match block {
                    llm::Block::Text { text, .. } => Part::Text { text: text.clone() },
                    llm::Block::ToolCall(llm::ToolCall { id, name, input, .. }) => {
                        Part::ToolCall { id: id.clone(), name: name.clone(), arguments: input.clone() }
                    }
                    llm::Block::Opaque { .. } | llm::Block::Refusal { .. } | llm::Block::ToolResult { .. } => {
                        panic!("the seen first turn contains only its opening and unanswered wait")
                    }
                })
                .collect(),
        })
        .collect()
}

#[test]
fn the_workspace_prompt_names_only_the_checks_found_for_each_moment() {
    use run::{Hook, HookProblem, Hooks};

    for (hooks, expected) in [
        (
            Some(Hooks { deliver: Hook::Executable, finish: Hook::Executable }),
            b"with checks (hooks `deliver` and `finish` in `.temper/hooks`)".as_slice(),
        ),
        (
            Some(Hooks { deliver: Hook::Executable, finish: Hook::Missing }),
            b"with checks (hook `deliver` in `.temper/hooks`)".as_slice(),
        ),
        (
            Some(Hooks { deliver: Hook::Missing, finish: Hook::Broken(HookProblem::NotExecutable) }),
            b"with checks (hook `finish` in `.temper/hooks`)".as_slice(),
        ),
        (None, b"".as_slice()),
    ] {
        let cue = "@prompt-with-hooks";
        let mut world = hooks_world(cue, hooks, Box::new([calls(vec![call(b"finish", FINISH_INPUT)], 2)]), false);
        world.run(20_000);
        let prompt = &world.prompts()[0].system;
        assert!(
            contains(
                prompt,
                &[
                    b"- `work`, which you may change, a git working tree".as_slice(),
                    if expected.is_empty() { b"" } else { b", " },
                    expected,
                    b"\n",
                    b"- `archive`, which you may only read, a plain directory\n",
                ]
                .concat()
            ),
            "{}",
            String::from_utf8_lossy(prompt)
        );
        let paths: Vec<_> = world
            .boundaries()
            .iter()
            .filter_map(|(_, request)| match request {
                Boundary::Probe { at } => Some(at.path.as_ref()),
                Boundary::Read { .. } | Boundary::Check { .. } | Boundary::Io { .. } => None,
            })
            .collect();
        assert_eq!(paths, [b".temper/hooks".as_slice()], "probe the writable mount, not the archive");
        assert!(world.checked().is_empty() && world.pushes().is_empty(), "a report does not deliver");
    }
}

#[test]
fn finish_hook_feedback_names_the_selected_path_and_explains_broken_entries() {
    use run::{Hook, HookProblem, Hooks};

    for (hook, reason, exit, checked) in [
        (Hook::Executable, b"a failing hook".as_slice(), "code:1", true),
        (
            Hook::Broken(HookProblem::BadLink),
            b"the hook does not link directly to an executable file beside it".as_slice(),
            "unstarted",
            false,
        ),
        (Hook::Broken(HookProblem::NotExecutable), b"the hook is not executable".as_slice(), "unstarted", false),
        (Hook::Broken(HookProblem::NotFile), b"the hook is not a regular file".as_slice(), "unstarted", false),
        (Hook::Broken(HookProblem::Unreadable), b"the hook could not be read".as_slice(), "unstarted", false),
    ] {
        let mut world = hooks_world(
            "@broken-finish-hook",
            Some(Hooks { deliver: Hook::Executable, finish: hook }),
            Box::new([
                calls(vec![call(b"finish", br#"{"title":"a change","body":"exercise the finish hook"}"#)], 2),
                calls(vec![call(b"finish", FINISH_INPUT)], 3),
            ]),
            true,
        );
        if checked {
            world.script_checks(vec![run::Ran {
                exit: run::Exit::Code { code: 1 },
                said_not_judged: false,
                output: reason.into(),
                cut: 0,
            }]);
        }
        world.run(20_000);
        let named = br#"checks-failed repository="work" check=".temper/hooks/finish""#;
        assert!(
            world.prompts().iter().any(|query| feedback_has(query, named)),
            "feedback names the selected path for {hook:?}"
        );
        let ending = if checked { b" cut=0 tail=\"".as_slice() } else { b" given_ms=0 cut=0 tail=\"".as_slice() };
        let expected = [ending, reason, b"\""].concat();
        assert!(world.prompts().iter().any(|query| feedback_has(query, &expected)), "feedback tail for {hook:?}");
        let end = [b"exit=".as_slice(), exit.as_bytes(), b" "].concat();
        assert!(world.prompts().iter().any(|query| feedback_has(query, &end)), "exit for {hook:?}");
        let checks: Vec<_> = world
            .boundaries()
            .iter()
            .filter_map(|(_, b)| match b {
                Boundary::Check { program } => Some(program.path.as_ref()),
                Boundary::Read { .. } | Boundary::Probe { .. } | Boundary::Io { .. } => None,
            })
            .collect();
        let paths: &[&[u8]] = if checked { &[b".temper/hooks/finish"] } else { &[] };
        assert_eq!(checks, paths);
        assert_eq!(world.pushes(), []);
        assert!(matches!(world.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Report(_), .. }));
    }
}

fn hooks_world(cue: &str, hooks: Option<run::Hooks>, turns: Box<[Turn]>, change: bool) -> World {
    let settings = Settings::calm(17);
    let mut charter = charter(&settings, cue);
    charter.conventions.as_mut().expect("workspace conventions").hooks = Some(b".temper/hooks".as_slice().into());
    if change {
        charter.reserve.time = settings.limits.run.check_timeout;
        charter.outcome.change = Some(run::outcome::ChangeSpec {
            checks_must_pass: true,
            fields: Box::new([run::outcome::FieldRule {
                optional: false,
                name: b"title".as_slice().into(),
                max: 128,
                line: None,
            }]),
        });
    }
    let (mut disk, mounted) = workspace();
    if hooks.is_none() {
        disk.remove(b"work/.temper/hooks");
        disk.write(b"work/.temper/pre-pr", b"#!checks");
    }
    if change {
        disk.write(b"work/src/lib.rs", b"pub fn answer() -> u32 { 43 }\n");
    }
    let mut world = World::with_workspace_scripts_charter(
        settings,
        None,
        Some(mounted),
        disk,
        Box::new([Script { pace: None, cue: cue.as_bytes().into(), turns }]),
        charter,
    );
    if hooks.is_some() {
        world.script_hooks(vec![hooks]);
    }
    world
}
