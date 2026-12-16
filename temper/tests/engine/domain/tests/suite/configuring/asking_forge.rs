//! Ask temper's forge reads (temper/docs/design/domain/agent/ask-temper.md, 1).
use super::*;
use serde_json::json;

#[test]
fn an_asking_chat_reads_the_home_landing_rule() {
    use temper_engine_domain_forge::{Role, Stored, settings};
    use temper_engine_domain_world::forge_stand::ForgeStand;
    use temper_protocol_temper_dir::LANDING_TOML;

    const HOME_FILE: &[u8] = br#"[[rules]]
pattern = { segments = ["branch"], last = "exact", value = "main" }
enforce = true
ci = false
up_to_date = true
"#;
    let mut world = World::new(config());
    world.driver.forge =
        Some(ForgeStand::with_checks_and_files(&[(b"org", b"repo", 2)], &[], &[(2, LANDING_TOML, HOME_FILE)]));
    world.driver.connect_forges();
    adopt_repository_home(&mut world, PROJECT, b"repo", 29, Role::Owned, true);
    let home = world.driver.root.project_temper_revision(PROJECT).expect("adopted home revision");
    assert_eq!(home.landing_file(), Some(HOME_FILE));
    let hex = engine::commit_text(&home.commit.expect("adopted commit"));
    let c12 = &std::str::from_utf8(&hex).expect("hex commit")[..12];

    let run = world.chat(ASK_TEMPLATE, world.owner, 20);
    // A surviving rule 2 cannot fill a hole in the home's rule list.
    let [_main, goal] = settings::stock_project_rule();
    let value = settings::Value::Rule(goal);
    world.driver.store.seed(
        Box::new([engine::Record::Forge {
            row: Box::new(Stored::Setting(settings::SettingRow {
                key: settings::SettingKey { kind: 2, scope: PROJECT, number: 2, slot: settings::SettingSlot::Change },
                edit: settings::Edit::Set(settings::SizedValue {
                    size: temper_engine_smith::kinds::size(&value),
                    value,
                }),
            })),
        }]),
        Box::new([]),
    );
    restart_stock_world(&mut world, &run);
    let before = world.driver.store.rows.clone();
    let (listing, _) = see_whole(&mut world.driver, &run, 1, "settings landing");
    assert!(listing.ends_with(&format!("from .temper/landing.toml at {c12}\n")), "{listing}");

    let (body, error) =
        host_tool(&mut world.driver, &run, 2, b"see", br#"{"address":"settings landing-rule 1 project"}"#);
    let text = std::str::from_utf8(&body).expect("see UTF-8");
    assert!(!error, "{text}");
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!("landing-rule 1 --project {PROJECT}, from .temper/landing.toml at {c12}")
    );
    let value = lines.next().expect("whole rule value");
    assert!(value.contains("\"enforce\":true"), "{value}");
    let value: serde_json::Value = serde_json::from_str(value).expect("rule JSON");
    assert_eq!(value["pattern"], json!({"segments":["6272616e6368"], "last":{"exact":"6d61696e"}}));
    assert_eq!(value["ci"], false);
    assert_eq!(lines.next(), Some("see: settings landing · settings · help landing-rule"));
    assert_eq!(lines.next(), None);

    for (completion, address, why) in [
        (
            3,
            "settings landing-rule 1",
            "the deployment has no landing rule 1; this project's is settings landing-rule 1 project",
        ),
        (
            4,
            "settings landing-rule 2 project",
            "no such setting. This says nothing about the settings: see settings lists them.",
        ),
    ] {
        let input = json!({"address":address}).to_string();
        let (body, error) = host_tool(&mut world.driver, &run, completion, b"see", input.as_bytes());
        let text = std::str::from_utf8(&body).expect("see UTF-8");
        assert!(error, "{text}");
        assert_eq!(text, format!("see {address}: not read: {why}"));
    }
    assert_eq!(world.driver.store.rows, before, "see records nothing");
}

#[test]
#[expect(clippy::too_many_lines, reason = "one stock-world table checks the forge addresses, parts and refusals")]
fn an_asking_chat_reads_the_forge() {
    let config = config();
    let mut bounds = limits();
    bounds.authority.segments = 8; // Repository, branch and file resource names.
    bounds.forge.client.answer_bytes = 65_536; // The long file is read whole before see cuts it.
    bounds.journal.transcript_bytes = 65_536;
    let mut world = World::with_limits(config, &bounds);
    configuring_repository(&mut world);
    let chat = world.chat(CHAT_TEMPLATE, world.owner, 20);
    let (branch, error) =
        host_tool(&mut world.driver, &chat, 1, b"read_branch", br#"{"repository":"org/repo","branch":"main"}"#);
    assert!(!error, "{}", String::from_utf8_lossy(&branch));
    let head = std::str::from_utf8(&branch).unwrap().trim();
    let expected_file = format!("docs/direction.md at {head}:\n{}", "rules\n".repeat(5334));
    let run = world.chat(ASK_TEMPLATE, world.owner, 21);
    assert_eq!(run.charter, ASK_CHARTER);
    let before = world.driver.store.rows.clone();
    let mut completion = 1;
    for (line, heading, content, expected_error, following) in [
        (
            "settings landing",
            "landing: by queue",
            "org/repo: no gates or tiers",
            false,
            "settings gates OWNER/NAME · settings landing-rule N · settings landing-rule N project · help landing",
        ),
        ("settings gates org/repo", "gates of org/repo:", "  none", false, "settings landing · file OWNER/NAME PATH"),
        (
            "settings landing-rule 1 project",
            "landing-rule 1 --project 1, from stock\n",
            "\"gates\":[]",
            false,
            "settings landing · settings · help landing-rule",
        ),
        (
            "file org/repo docs/direction.md",
            "docs/direction.md at ",
            "rules\n",
            false,
            "file OWNER/NAME PATH [BRANCH] · settings gates OWNER/NAME",
        ),
        (
            "file org/repo docs",
            "docs at ",
            "direction.md",
            false,
            "file OWNER/NAME PATH [BRANCH] · settings gates OWNER/NAME",
        ),
        (
            "settings gates org/none",
            "see settings gates org/none: no repository org/none here;",
            "this project has: org/repo",
            true,
            "",
        ),
        (
            "file org/none README.md",
            "see file org/none README.md: no repository org/none here;",
            "this project has: org/repo",
            true,
            "",
        ),
        (
            "file org/repo docs/direction.md nope",
            "see file org/repo docs/direction.md nope: Forge read failed: missing",
            "The forge has no branch of that name",
            true,
            "",
        ),
        (
            "file org/repo docs/none.md",
            "see file org/repo docs/none.md: Forge read failed: missing",
            "Forge read failed: missing",
            true,
            "",
        ),
    ] {
        let mut address = line.to_string();
        let mut whole = String::new();
        let mut from = 0;
        let mut parts = 0;
        loop {
            let (body, error) = host_tool(
                &mut world.driver,
                &run,
                completion,
                b"see",
                json!({"address":address}).to_string().as_bytes(),
            );
            let text = std::str::from_utf8(&body).unwrap();
            assert_eq!(error, expected_error, "{address}: {text}");
            assert!(body.len() <= usize::try_from(world.driver.env.limits.call_answer_bytes - 3).unwrap());
            if let Some(bound) = world.driver.env.limits.host_reply_bytes {
                assert!(body.len() <= usize::try_from(bound).unwrap());
            }
            assert_eq!(world.driver.store.rows, before, "{address} commits nothing");
            completion += 1;
            parts += 1;
            if error {
                assert!(!text.contains("\nsee: "));
                whole.push_str(text);
                break;
            }
            assert!(text.ends_with(&format!("see: {following}\n")), "{address}: {text}");
            let end = text.find("more: ").or_else(|| text.find("see: ")).unwrap();
            assert!(end <= usize::try_from(temper_engine_smith::SEE_PART).unwrap());
            let next = text.lines().find_map(|line| line.strip_prefix("more: "));
            let bytes = next.map_or(end, |token| token.rsplit_once('@').unwrap().1.parse::<usize>().unwrap() - from);
            whole.push_str(&text[..bytes]);
            from += bytes;
            if let Some(token) = next {
                assert!(token.starts_with(&format!("{}@", line.replace(' ', "+"))));
                address = format!("more {token}");
            } else {
                break;
            }
        }
        assert!(whole.starts_with(heading), "{line}: {whole}");
        assert!(whole.contains(content), "{line}: {whole}");
        if line == "settings landing" || line == "settings gates org/repo" {
            assert!(!whole.contains("not a setting yet"), "{line}: {whole}");
        }
        if line == "settings gates org/repo" {
            assert!(!whole.contains(".temper/ci.toml"), "{line}: {whole}");
        }
        if line == "settings landing" {
            assert!(!whole.contains("from .temper/landing.toml at"), "{line}: {whole}");
            assert!(!whole.contains("merge job:"));
            assert!(whole.contains("after landing: 2 tier retries, a verification's bound of 2h"));
            eprintln!("see settings landing:\n{whole}see: {following}");
        }
        if line == "file org/repo docs/direction.md" {
            assert!(parts > 1);
            assert_eq!(whole, expected_file);
        }
    }
}
