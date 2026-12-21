//! The stock's source directory and startup room.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "the test lists stock source files and compares whole assembled texts"
)]
use super::{engine, generated};
use jig_domain_tasks::Reasons;
use temper_charter_set::File;
const CHAT_FILE: &str = "chat.md";

#[test]
fn the_stock_directory_holds_seven_files_and_supplies_three_charters() {
    let directory = skein_scratch::paths::package().join("charters");
    let mut names = alloc::collections::BTreeSet::new();
    for entry in std::fs::read_dir(&directory).unwrap() {
        let entry = entry.unwrap();
        assert!(entry.file_type().unwrap().is_file());
        let name = entry.file_name().into_string().unwrap();
        if name == CHAT_FILE {
            // The chat is embedded directly, not part of the six-file overlay assembly.
            assert_eq!(
                temper_charter_set::file(&name),
                Err(temper_charter_set::Refusal::UnknownFile { name: CHAT_FILE.into() })
            );
        } else {
            assert!(temper_charter_set::file(&name).unwrap().is_some(), "{name}");
        }
        let text = std::fs::read_to_string(entry.path()).unwrap();
        assert!(text.ends_with('\n') && !text.ends_with("\n\n"));
        assert!(!text.contains("claude-") && !text.contains("gpt-"), "{name}");
        assert_no_repository_path(&name, &text);
        assert!(names.insert(name));
    }
    assert_eq!(
        names,
        [File::Common, File::Goal, File::Design, File::Designer, File::Coordinator, File::Implementer]
            .into_iter()
            .map(File::name)
            .chain([CHAT_FILE])
            .map(str::to_owned)
            .collect()
    );
    let common = std::fs::read_to_string(directory.join("common.md")).unwrap();
    let goal_text = std::fs::read_to_string(directory.join("goal.md")).unwrap();
    let design = std::fs::read_to_string(directory.join("design.md")).unwrap();
    let designer = std::fs::read_to_string(directory.join("designer.md")).unwrap();
    let coordinator = std::fs::read_to_string(directory.join("coordinator.md")).unwrap();
    let implementer = std::fs::read_to_string(directory.join("implementer.md")).unwrap();
    let set = temper_charter_set::Set {
        common: Some(&common),
        goal: Some(&goal_text),
        design: Some(&design),
        designer: Some(&designer),
        coordinator: Some(&coordinator),
        implementer: Some(&implementer),
    };
    let assembled = temper_charter_set::goal_agent(&set, |name| Reasons::named(name.as_bytes())).unwrap();
    let engine = engine(&generated());
    let goal = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    assert_eq!(goal.policy.instructions, assembled.instructions);
    assert_eq!(
        goal.policy.instructions.as_ref(),
        format!("{}\n\n{}\n\n{}", common.trim_matches('\n'), goal_text.trim_matches('\n'), design.trim_matches('\n'))
            .as_bytes()
    );
    assert_eq!(goal.parts.len(), 4);
    assert_eq!(goal.parts[0].on, Reasons::FIRST);
    assert_eq!(goal.parts[0].instructions.as_ref(), designer.trim_matches('\n').as_bytes());
    let sections: Box<[_]> =
        coordinator.split("## part, on:").skip(1).map(|section| section.split_once('\n').unwrap()).collect();
    assert_eq!(sections.len(), 3);
    for (part, (names, text)) in goal.parts[1..].iter().zip(sections) {
        let on = names
            .split(',')
            .fold(Reasons::EMPTY, |all, name| all.union(Reasons::named(name.trim().as_bytes()).unwrap()));
        assert_eq!(part.on, on);
        assert_eq!(part.instructions.as_ref(), text.trim_matches('\n').as_bytes());
    }
    let coder = engine.charters.iter().find(|charter| charter.number == 2).unwrap();
    assert_eq!(coder.policy.instructions, temper_charter_set::implementer(&set));
    assert_eq!(
        coder.policy.instructions.as_ref(),
        format!("{}\n\n{}", common.trim_matches('\n'), implementer.trim_matches('\n')).as_bytes()
    );
    assert!(coder.parts.is_empty());
    let chat = engine.charters.iter().find(|charter| charter.number == 17).unwrap();
    assert_eq!(chat.policy.instructions.as_ref(), std::fs::read(directory.join(CHAT_FILE)).unwrap());
    let instructions = ::core::str::from_utf8(&chat.policy.instructions).unwrap();
    assert!(instructions.contains("where the project's guide keeps drafts"));
    assert!(instructions.contains("keep the draft in your documents, in the\ndirectory your brief names"));
    assert!(!instructions.contains("put the draft in your replies"));
    assert!(chat.parts.is_empty());
}

#[test]
fn the_stock_chat_charter_says_to_read_without_starting_work() {
    let engine = engine(&generated());
    let chat = engine.charters.iter().find(|charter| charter.number == 17).expect("stock chat");
    let instructions = core::str::from_utf8(&chat.policy.instructions).expect("chat charter is text");
    for (rule, words) in [
        ("read before replying", "Read the checkout and\nits project guide"),
        ("do not initiate work", "You start nothing yourself."),
    ] {
        assert!(instructions.contains(words), "{rule}: {words}");
    }
}

#[test]
fn the_stock_chat_charter_says_where_offers_are_seen_and_how_to_name_them() {
    let instructions = include_str!("../../charters/chat.md").split_whitespace().collect::<Box<[_]>>().join(" ");
    assert!(
        instructions.contains(
            "Your person sees your offers in this chat, under the box in the terminal, \
             and on Needs you once they've left it, and accepts one there: send them there, never to a command."
        ),
        "send the person to their offers in the client, not to a command"
    );
    assert!(
        instructions
            .contains("Tell your person of an offer only as the delivery's answer names it, by its number and way."),
        "name only the receipted offer, by number and way"
    );
    assert!(
        instructions.contains("An answer of `nothing` made no offer: its words name the offer that already stands."),
        "distinguish an offer that already stands from a new one"
    );
    assert!(instructions.contains("Call an offer an offer, never a proposal,"));
    assert_eq!(instructions.matches("proposal").count(), 1);
    for command in ["inbox", "task accept", "temper ctl"] {
        assert!(!instructions.contains(command), "the charter names the command {command}");
    }
}

#[test]
fn the_stock_chat_explains_when_to_deliver_and_request_wake() {
    let engine = engine(&generated());
    let chat = engine.charters.iter().find(|charter| charter.number == 17).expect("stock chat");
    let instructions = core::str::from_utf8(&chat.policy.instructions).expect("chat charter is text");
    let paragraph = instructions.split("\n\n").find(|part| part.starts_with("Use the `Exits`"));
    assert_eq!(
        paragraph.map(|part| part.split_whitespace().collect::<Box<[_]>>().join(" ")).as_deref(),
        Some(concat!(
            "Use the `Exits` in your brief. For a plain exit, such as landing a finished small change, ",
            "you may offer without asking first. Otherwise, suggest the exit and wait for your person to agree. ",
            "Before offering, wait for the edits and checks the offer depends on to succeed, and verify the intended ",
            "change. Then call `deliver` with a title and description in a separate assistant message, never in the same ",
            "message as a workspace mutation. Where your turn ends with a next step that needs your offer to land, ",
            "such as offering the milestone once it has landed, deliver with `wake` `yes`. ",
            "This wakes you when it lands or when it won't. Then say in your closing words that you will carry on once ",
            "it lands, never asking your person to tell you when it has."
        ))
    );
}

#[test]
fn the_stock_chat_charter_answers_its_works_questions() {
    let instructions = include_str!("../../charters/chat.md");
    let paragraph = instructions
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("A question from your work "))
        .expect("a paragraph on questions from the chat's work");
    let words = paragraph.split_whitespace().collect::<Box<[_]>>().join(" ");
    assert!(words.starts_with("A question from your work is yours to answer."));
    assert!(words.contains(
        "`under` where an item listed for that question under “What may be decided for your person” in your brief covers it"
    ));
    assert!(!words.contains(".temper/ways.toml"));
    assert!(words.ends_with("If your person overturns your answer, tell the asker in your own words."));
    let words = instructions.split_whitespace().collect::<Box<[_]>>().join(" ");
    assert!(!words.contains("never answer it by `message`"));
    assert!(!words.contains("suggestion"));
}

#[test]
fn the_stock_chat_charter_says_how_to_write_a_way() {
    let paragraph = include_str!("../../charters/chat.md")
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("How work runs here"))
        .expect("a paragraph of its own on how work runs");
    let words = paragraph.split_whitespace().collect::<Box<[_]>>().join(" ");
    for instruction in [
        "files in the project's `.temper/`",
        "`read_ways` with `ways` says how it runs now",
        "read `way-file` and `way-gallery` with `read_docs`",
        "Write the files in your copy",
        "Save before each `copy` call",
        "mend what it finds",
        "`take` gives a stock way's or charter's file the copy needs",
        "Show your person each way you add or change as a `view` block: `way NAME tN`, where N is your task number",
        "beside `way NAME` for how it runs now, where the project offers a way of that name",
        "Then suggest the project's landing exit",
    ] {
        assert!(words.contains(instruction), "missing instruction: {instruction}");
    }
    let order = words.find("`save`").zip(words.find("`read_ways` with `copy`"));
    assert!(order.is_some_and(|(save, read)| save < read), "save before judging the copy");
}

fn assert_no_repository_path(name: &str, text: &str) {
    let path = repository_path(text);
    assert_eq!(path, None, "{name}: repository path or Markdown file");
}

fn repository_path(text: &str) -> Option<&str> {
    for word in text.split(|ch: char| !ch.is_alphanumeric() && !"._-/".contains(ch)) {
        let path = word.trim_end_matches('.');
        // The way files' directory and offer path are the same in every project's home.
        if path == "contracts.md" || path == "AGENTS.md" || path == ".temper/" || path == ".temper/ways.toml" {
            continue;
        }
        for forbidden in
            [".goal/", "docs/", "skein/", "smith/", "jig/", "temper/", "hearth/", "tools/", "examples/", ".config/"]
        {
            if path.contains(forbidden) {
                return Some(forbidden);
            }
        }
        for file in path.split('/') {
            let file = file.trim_end_matches('.');
            let markdown = file.rsplit_once('.').is_some_and(|(_, extension)| extension == "md");
            if markdown {
                return Some(path);
            }
        }
    }
    None
}

#[test]
fn stock_paths_allow_bare_contracts_but_not_the_plans_directory() {
    assert_eq!(repository_path("the plan's `contracts.md`"), None);
    assert_eq!(repository_path("Read `AGENTS.md`."), None);
    assert_eq!(repository_path("Read `.temper/`."), None);
    assert_eq!(repository_path("Read `some/.temper/`."), Some("temper/"));
    assert_eq!(repository_path("Read `.temper/ways.toml`."), None);
    assert_eq!(repository_path("Read `temper/ways.toml`."), Some("temper/"));
    assert_eq!(repository_path("Read `some/.temper/ways.toml`."), Some("temper/"));
    assert_eq!(repository_path("Keep it in `.goal/`."), Some(".goal/"));
    assert_eq!(repository_path("Read `.goal/contracts.md`."), Some(".goal/"));
    assert_eq!(repository_path("Read `docs/design/x.md`."), Some("docs/"));
    assert_eq!(repository_path("Read `notes.md`."), Some("notes.md"));
    assert_eq!(repository_path("Read `some/contracts.md`."), Some("some/contracts.md"));
    assert_eq!(repository_path("Read `some/AGENTS.md`."), Some("some/AGENTS.md"));
}

fn assembled_goal() -> temper_charter_set::GoalAgent<Reasons> {
    temper_charter_set::goal_agent(&crate::stock::charter_set(), |name| Reasons::named(name.as_bytes())).unwrap()
}

#[test]
fn the_stock_uses_the_projects_convention_or_the_goals_plan() {
    let set = crate::stock::charter_set();
    for (file, text) in [
        (File::Common, set.common),
        (File::Goal, set.goal),
        (File::Design, set.design),
        (File::Designer, set.designer),
        (File::Coordinator, set.coordinator),
        (File::Implementer, set.implementer),
    ] {
        let text = text.expect("stock charter file");
        for phrase in [
            "contracts document",
            "**Not yet**",
            "in flight",
            "**Design departs**",
            "outlast the goal",
            "world or file",
            "test kits'",
            "Never edit the draft's text",
            "**Not yours:** the project's design documents",
        ] {
            assert!(!text.contains(phrase), "{}: project-specific rule {phrase:?}", file.name());
        }
    }
    let engine = engine(&generated());
    let charter = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let design = concat!(
        "# How this project keeps design\n\n",
        "- **The project's convention first:** where the repository's guide says where design lives and how it is kept (decision records, a design tree, a page per feature), keep the goal's design that way, in its place and form, with its rules for drafts and status.\n",
        "- **Where it says nothing,** the design is the goal's own plan: write it at the path your brief names for the goal's plan, and deliver it before the specs that cite it; your changes' checkouts read it there. Code leaves the plan out of what lands and keeps it on the goal's record. Where your brief names no plan of the goal's own, keep the plan in your specs and your report note. Write nothing else the request doesn't ask for.\n",
        "- **Shapes your changes share,** the types, fields and signatures no lasting document needs, go in the plan's `contracts.md` whatever the convention, or in the specs that share them where the goal holds no plan: binding while the goal runs, gone when it lands.\n",
        "- **A request the convention lets go without design** (a fix, a small change, where it allows one) needs none: its words and your specs are the contract.\n",
        "- **Where what is built differs** from a design the project keeps, record it as its convention says; otherwise in your report note.",
    );
    assert!(charter.policy.instructions.ends_with(design.as_bytes()), "charter 5's design instructions");
}

#[test]
fn the_goal_hears_its_projects_checks_through_delivery() {
    let assembled = assembled_goal();
    let instructions = core::str::from_utf8(&assembled.instructions).unwrap();
    let writes = instructions.split("\n\n").find(|paragraph| paragraph.starts_with("**What you write:**")).unwrap();
    assert!(writes.contains(concat!(
        "Deliver at any point, even while g lands: the closer lands the new head. ",
        "Run nothing: your `deliver` runs the project's `deliver` check where it has one; fix what it refuses and deliver again. ",
        "A check the project's guide asks for that no hook runs is left to the landing's CI. ",
        "Only the closer lands g and ends the goal.",
    )));
    assert!(!writes.contains("Run no build or test."));
}

#[test]
fn the_goal_claims_or_returns_its_routed_findings() {
    let assembled = assembled_goal();
    let findings = core::str::from_utf8(&assembled.instructions)
        .unwrap()
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("**Findings you fix:**"))
        .expect("routed findings guidance shared by designer and coordinator");
    assert!(findings.contains("findings routed to your goal"));
    assert!(findings.contains("Fix each with a change that claims it (`Fixes-finding: N`"));
    assert!(findings.contains("`Finding-test: N TEST` where its proof is `test`"));
    assert!(findings.contains("or return it with the `finding` tool's `return` act and why in a line"));
    assert!(findings.contains("Your closer lands only once each is claimed or returned"));
}

#[test]
fn the_goal_specs_keep_only_steps_at_the_boundary() {
    let assembled = assembled_goal();
    let instructions = core::str::from_utf8(&assembled.instructions).unwrap();
    assert!(instructions.contains("- `## Steps`: exactly what crosses the change's boundary (the public names, types and signatures other changes or the design rely on, cited by the design's section) and the order where order matters. No sketch of the code's shape and no example until a change's question or report shows it needs one. The rest is the implementer's. No estimate and no test commands: the implementer runs only its new tests and repairs, and delivery runs the checks."));
    assert!(!instructions.contains("sketch the code's place"));
    assert!(instructions.contains("- **Joined where changes meet:** where two changes meet at a line, wire or file format, a test runs one's output through the other, in the spec of the one whose `after` names the other."));
    let report = instructions.split("\n\n").find(|paragraph| paragraph.starts_with("**Your report note:**")).unwrap();
    assert!(report.contains("What the request asks for in its result goes in the body too."));
    let change = instructions.split("\n\n").find(|paragraph| paragraph.starts_with("**A change** for code")).unwrap();
    assert!(!change.contains("While the change deleting the goal's contracts document is live"));
    assert!(instructions.contains("Sketch the tests (place in the project's test layout, setup, checks);"));
}

#[test]
fn the_goal_specs_ask_only_what_the_checkout_can_show() {
    let assembled = assembled_goal();
    let mut lines = core::str::from_utf8(&assembled.instructions).unwrap().lines();
    lines.find(|line| line.starts_with("- **Within bounds:**")).expect("within bounds bullet");
    assert_eq!(
        lines.next(),
        Some(
            "- **Answerable from its checkout:** it asks only for what the change's checkout can show, never a bisect, a build or run of main or of an older commit, or a figure taken at main. A fact about history or main it needs is given in its words, from what the goal's records hold, or asked of your requester."
        )
    );
}

#[test]
fn the_designer_keeps_a_lean_design_and_temporary_contracts() {
    let assembled = assembled_goal();
    let part = assembled.parts.first().unwrap();
    assert_eq!(part.reasons.as_ref(), &[Reasons::FIRST]);
    let designer = core::str::from_utf8(&part.text).unwrap();
    assert!(designer.contains("1. **A lean design, eventually.** Design every requested part, as **How this project keeps design** says: concepts and rules, invariants and transitions, stored and wire forms, failures and their order, order and time, trust, edges between areas, and why. Leave types, fields and steps no other area reads to the code."));
    assert!(!designer.contains("A complete design, eventually"));
    assert!(designer.contains("- **A wave's design:** the requested sections, with wire and stored forms, and binding shared shapes as **How this project keeps design** says. Lasting documents never cite the plan's `contracts.md`. `deliver` before cutting changes that cite the design and contracts by path and section."));
    assert!(!designer.contains("and the shapes that cross changes (types, fields, signatures, wire forms)"));
    assert!(designer.contains(
        "- **Fewer concepts:** list added and removed concepts and every added or removed public type in your note."
    ));
    assert!(!designer.contains("**The contracts document goes:**"));
}

#[test]
fn a_goal_names_live_changes_by_number_and_its_designer_delivers_design_before_cutting_changes() {
    let assembled = assembled_goal();
    let shared = core::str::from_utf8(&assembled.instructions).unwrap();
    assert!(shared.contains("live changes by task number"), "the goal's recipe names live dependencies");
    let designer = core::str::from_utf8(&assembled.parts.first().unwrap().text).unwrap();
    assert!(designer.contains("deliver design before cutting its changes"), "the designer delivers design first");
}

#[test]
fn the_designer_needs_no_wake_mark_for_a_raised_result() {
    let assembled = assembled_goal();
    let designer = core::str::from_utf8(&assembled.parts.first().unwrap().text).unwrap();
    let park = designer.lines().find(|line| line.starts_with("- **When you park,**")).unwrap();
    assert!(park.contains("Only a question, answer, failure, change marked `wake` or raising lines, escalation, words or red wakes it: a change with something to report wakes it by itself, so mark none `wake` just for that."));
}

#[test]
fn the_coordinator_prefers_fewer_concepts_and_corrects_the_design_on_results() {
    let assembled = assembled_goal();
    let questions = assembled.parts.iter().find(|part| part.reasons.contains(&Reasons::QUESTION)).unwrap();
    let questions = core::str::from_utf8(&questions.text).unwrap();
    assert!(questions.contains("- **Decide** by the design and spec. Prefer the design's shape, then fewer concepts. Accept simplifications that preserve behaviour and lasting design. Correct errors and missing shared shapes before answering: revise and `deliver`, putting shared shapes in the plan's `contracts.md` (or specs without a plan). Record deviations as **How this project keeps design** says."));
    assert!(!questions.contains("preferring the design's shape. If wrong or missing a shared shape"));
    let results = assembled.parts.iter().find(|part| part.reasons.contains(&Reasons::RESULT)).unwrap();
    let mut lines = core::str::from_utf8(&results.text).unwrap().lines();
    let ended = lines.find(|line| line.starts_with("- **A change ended**")).unwrap();
    assert!(ended.starts_with("- **A change ended** (your last live one while you design, one marked `wake`, or one whose result raises lines):"));
    assert!(ended.ends_with("With nothing left to cut, park: the closer lands the goal."));
    let detail = lines.next().unwrap();
    assert!(detail.starts_with("- **Detail on demand:**"));
    assert_eq!(
        detail,
        "- **Detail on demand:** if a finished change's report (including `## Left` and `## Simpler`) or its raised lines show gaps or errors in design or spec, correct them before parking: design in design, shared shapes in the plan's `contracts.md` (or specs without a plan), the rest by `amend` to pending specs. Never dismiss this as outside acceptance: correct the design or record the mismatch as **How this project keeps design** says. Each correction goes in your note: what was missing or wrong, what showed it, and where it went."
    );
    assert_eq!(
        lines.next(),
        Some(
            "- **Raised lines:** read every result that raises lines, under `Raised:` after its words. For each line, fix the design, record the departure as **How this project keeps design** says, or amend what follows, and note it in your report note as handled."
        )
    );
    assert!(!core::str::from_utf8(&results.text).unwrap().contains("have its status say Not yet or Design departs"));
}

#[test]
fn the_implementer_follows_the_projects_document_rules_and_raises_departures() {
    let engine = engine(&generated());
    let coder = engine.charters.iter().find(|charter| charter.number == 2).unwrap();
    let instructions = core::str::from_utf8(&coder.policy.instructions).unwrap();
    assert!(instructions.lines().any(|line| line == concat!(
        "- **Documents follow the project's convention;** the design's decisions stay its designer's. ",
        "Edit a document where your spec or the project's guide has you do so. ",
        "In `finish`'s `raised`, one line each naming the document and section, give each place where what you built departs from the design or your spec, and each sentence you found false in a document you read; leave `raised` out when there is none.",
    )));
}

#[test]
fn the_implementer_reports_simplifications() {
    let engine = engine(&generated());
    let coder = engine.charters.iter().find(|charter| charter.number == 2).unwrap();
    let instructions = core::str::from_utf8(&coder.policy.instructions).unwrap();
    assert!(instructions.contains("- **Say where it repeats:** where the design or your spec makes you write the same thing twice, or a type with no behaviour of its own, say so: as a question when the simpler form crosses your change's edge, otherwise under `## Simpler` in your report, naming the place and the simpler form."));
}

#[test]
fn the_implementer_collects_yielded_check_exits() {
    const SENTENCE: &str = "Run checks in the foreground unless you have other work; if `shell` yields, collect its exit with `job`, not `wait`.";
    let engine = engine(&generated());
    let coder = engine.charters.iter().find(|charter| charter.number == 2).unwrap();
    let instructions = core::str::from_utf8(&coder.policy.instructions).unwrap();
    let rule = instructions
        .lines()
        .find(|line| line.starts_with("- **Run only what your change needs,**"))
        .expect("stock implementer test rule");
    assert!(rule.contains(SENTENCE), "missing check exit guidance in {rule}");
    assert_eq!(instructions.matches(SENTENCE).count(), 1);
}

#[test]
fn the_implementer_works_without_reading_history() {
    let engine = engine(&generated());
    let coder = engine.charters.iter().find(|charter| charter.number == 2).unwrap();
    let mut lines = core::str::from_utf8(&coder.policy.instructions).unwrap().lines();
    lines.find(|line| line.starts_with("- **Your checkout is detached:**")).expect("detached checkout bullet");
    assert_eq!(
        lines.next(),
        Some(
            "- **No history:** work from your checkout's current files, a conflict's three versions in the index (`:1:`, `:2:` and `:3:`, read with `git show :2:PATH`) and the records your request gives. Your checkout keeps no old file contents, so ask your requester for any fact about history rather than reading an old commit."
        )
    );
    let repairs = lines.find(|line| line.starts_with("- **In repairs and resolutions,**")).expect("repairs bullet");
    assert!(repairs.contains("and you ask your requester why it went before you restore it"));

    let temper_charter_set::Set { common, goal, design, designer, coordinator, implementer } =
        crate::stock::charter_set();
    for (file, text) in [
        (File::Common, common),
        (File::Goal, goal),
        (File::Design, design),
        (File::Designer, designer),
        (File::Coordinator, coordinator),
        (File::Implementer, implementer),
    ] {
        let name = file.name();
        assert!(!text.expect(name).contains("read the commit that deleted it"), "{name}: asks to read history");
    }
}

#[test]
fn the_goals_report_headline_says_whats_done_and_left_for_a_person() {
    let assembled = assembled_goal();
    let instructions = core::str::from_utf8(&assembled.instructions).unwrap();
    let report = instructions
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("**Your report note:**"))
        .expect("goal report note");
    assert!(report.contains("a one-line headline for a person of what the work does for the project, what's done and left, not which suite or tier failed, with no task, change or pull numbers, codes (P1), branch (g) or words of how goals run (change, cut, wave, delivery, landing, repair, spec): \"Sign-in works; the page is next.\""));
    assert!(!report.contains("5 of its 7 changes"));
    assert!(instructions.contains("plain words saying what it does, at most 30 characters, no Markdown, codes or internal names (\"Cancel a landed change's runs\")"));
    let designer = core::str::from_utf8(&assembled.parts.first().unwrap().text).unwrap();
    assert!(!designer.contains("Your note's headline says the tree"));
}

#[test]
fn the_goals_report_left_line_names_uncut_and_undone_work() {
    let assembled = assembled_goal();
    let report = core::str::from_utf8(&assembled.instructions)
        .unwrap()
        .split("\n\n")
        .find(|paragraph| paragraph.starts_with("**Your report note:**"))
        .expect("goal report note");
    assert!(report.contains(
        "A `Left: ` line names what you planned and haven't cut or leave undone, and why; none if nothing: the closer holds on it."
    ));
}

#[test]
fn the_goals_report_note_answers_what_its_request_asks_for_in_its_result() {
    let assembled = assembled_goal();
    let mut paragraphs = core::str::from_utf8(&assembled.instructions).unwrap().split("\n\n");
    paragraphs.find(|paragraph| paragraph.starts_with("**Your report note:**")).expect("goal report note");
    let asked = paragraphs.next().expect("paragraph after the goal report note");
    assert!(
        asked.starts_with("**What your request asks for in its result**"),
        "expected the Asked block instructions after the goal report note, got: {asked}"
    );
    assert!(asked.contains(" an `Asked: ` line"));
    assert!(asked.contains("couldn't be had"));
    assert!(asked.contains("no blank line inside"));
    assert!(asked.contains("The goal's end report carries the block to your requester"));
}

#[test]
fn the_designer_parks_when_only_undone_work_is_left() {
    let assembled = assembled_goal();
    let designer = core::str::from_utf8(&assembled.parts.first().unwrap().text).unwrap();
    assert!(!designer.contains("designed and cut into changes. Then park."));
    assert!(designer.contains(
        "You are done when every part of the request is designed and cut into changes, or on your `Left:` line with why. Then park."
    ));
}

#[test]
fn the_coordinator_settles_left_work_before_releasing_the_closer() {
    let assembled = assembled_goal();
    let part = assembled
        .parts
        .iter()
        .find(|part| part.reasons.contains(&Reasons::RESULT) && part.reasons.contains(&Reasons::ESCALATION))
        .expect("goal results part");
    let words = core::str::from_utf8(&part.text).unwrap();
    let closer = words
        .lines()
        .find(|line| line.starts_with("- **Your closer's escalation**"))
        .expect("closer escalation bullet");
    assert!(closer.contains(
        "Held on `Left:`: cut the work or record it as not built as **How this project keeps design** says, with why on the line; then release once."
    ));
    assert!(!closer.contains("have the status mark a dropped part not built"));
    let ended = words.lines().find(|line| line.starts_with("- **A change ended**")).expect("change ended bullet");
    assert!(ended.ends_with("With nothing left to cut, park: the closer lands the goal."));
}

#[test]
fn the_coding_agents_charter_keeps_its_commits_and_writes_for_the_history() {
    let engine = engine(&generated());
    let charter = engine.charters.iter().find(|charter| charter.number == 2).unwrap();
    let text = core::str::from_utf8(&charter.policy.instructions).unwrap();
    assert!(text.contains(
        "Your branch's commits are yours, as many as you like and worded as you like, work in progress included"
    ));
    assert!(text.contains("none of them reaches your base but through your change's tree"));
    assert!(text.contains("Never push to your base or main, nor rewrite them."));
    assert!(text.contains(
        "Your `title` and your body's first paragraph, headings aside, become the commit your change lands as"
    ));
    assert!(text.contains("that paragraph, before the rest of the report, says what changed and why"));
}

#[test]
fn the_designers_charter_writes_deliveries_for_history_and_catches_up_only_for_a_change() {
    let engine = engine(&generated());
    let charter = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let part = charter.parts.first().unwrap();
    assert_eq!(part.on, Reasons::FIRST);
    let bytes = [charter.policy.instructions.as_ref(), b"\n\n", part.instructions.as_ref()].concat();
    let text = core::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("Each delivery stays on g as its own commit, never squashed or rewritten"));
    assert!(text.contains("write its title and body for the history"));
    assert!(text.contains("Deliver at any point, even while g lands: the closer lands the new head."));
    assert!(text.contains("**Main into g** only for a change that needs what main gained since g was made"));
    assert!(text.contains("`\"merge\"` naming main's tip (read it with `read_forge what=branch`), its words saying what it brings and for which change, named in that change's `after`"));
    assert!(text.contains("The merge job makes it, with no implementer"));
    assert!(text.contains("a conflict going to a resolution; with no merge job the call is refused: ask your person"));
    assert!(text.contains("Never take main to keep g current"));
    assert!(text.contains("cut no implementer's change whose only work is a catch-up"));
    assert!(text.contains("A change needing what main gained since g was made waits on its catch-up"));
    assert!(text.contains("waits on its catch-up (the rules' **Main into g**)"));
}

#[test]
fn the_coordinators_charter_writes_deliveries_for_history_and_catches_up_only_for_a_change() {
    let engine = engine(&generated());
    let charter = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let part = charter.parts.iter().find(|part| part.on.contains(Reasons::QUESTION)).unwrap();
    let bytes = [charter.policy.instructions.as_ref(), b"\n\n", part.instructions.as_ref()].concat();
    let text = core::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("Each delivery stays on g as its own commit, never squashed or rewritten"));
    assert!(text.contains("write its title and body for the history"));
    assert!(text.contains("Deliver at any point, even while g lands: the closer lands the new head."));
    assert!(text.contains("**Main into g** only for a change that needs what main gained since g was made"));
    assert!(text.contains("`\"merge\"` naming main's tip (read it with `read_forge what=branch`), its words saying what it brings and for which change, named in that change's `after`"));
    assert!(text.contains("The merge job makes it, with no implementer"));
    assert!(text.contains("a conflict going to a resolution; with no merge job the call is refused: ask your person"));
    assert!(text.contains("Never take main to keep g current"));
    assert!(text.contains("cut no implementer's change whose only work is a catch-up"));
    assert!(!core::str::from_utf8(&charter.policy.instructions).unwrap().contains("Make no catch-up of g"));
    for part in &charter.parts {
        assert!(!core::str::from_utf8(&part.instructions).unwrap().contains("Make no catch-up of g"));
    }
}

#[test]
fn the_goal_parts_cover_every_choosing_kind_its_policy_wakes() {
    use jig_domain_tasks::{ResultsWake, WakeRule};
    let engine = engine(&generated());
    let charter = engine.charters.iter().find(|charter| charter.number == 5).unwrap();
    let mut needed =
        Reasons::ESCALATION.union(Reasons::PROPOSAL).union(Reasons::PERSON_STALLED).union(Reasons::NOTHING_AWAITED);
    for (rule, reason) in [
        (charter.wake.words, Reasons::WORDS),
        (charter.wake.notices, Reasons::NOTICE),
        (charter.wake.news, Reasons::NEWS),
    ] {
        match rule {
            WakeRule::Never => {}
            WakeRule::Immediate | WakeRule::Batch { .. } | WakeRule::Paced { .. } => needed = needed.union(reason),
        }
    }
    match charter.wake.results {
        ResultsWake::Never => {}
        ResultsWake::Each | ResultsWake::LastOrFailure => needed = needed.union(Reasons::RESULT),
    }
    if charter.wake.questions {
        needed = needed
            .union(Reasons::QUESTION)
            .union(Reasons::QUESTION_ANSWERED)
            .union(Reasons::QUESTION_ENDED)
            .union(Reasons::QUESTION_OWED);
    }
    // No agent holds a timer, so the parts need not cover TIMER.
    let covered = charter.parts.iter().fold(Reasons::EMPTY, |all, part| all.union(part.on));
    assert!(covered.contains(needed), "missing wake kinds: {:?}", Reasons(needed.0 & !covered.0));
}
