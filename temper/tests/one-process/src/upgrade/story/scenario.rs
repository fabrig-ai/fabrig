//! Scripted acts and the checks after the new build opens.
use super::{CoreRecord, Record, STATE, fixtures, golden, referee};
/// The restart probe uses an agent without a checkout, so reopening its run
/// cannot create another review snapshot or move a branch.
pub(super) fn install_probe_way(transport: &temper_fake_git_hosted::Typed) {
    const WAYS: &[u8] = b"offer = ['change', 'upgrade-probe']\n";
    const PROBE: &[u8] = br#"headline = "Upgrade probe"
start = "probe"
[tasks.probe]
executor = { agent = "upgrade-probe" }
contract = "report"
"#;
    let change = temper_protocol_ways::stock_ways().iter().find(|way| way.name == b"change").expect("stock change");
    let mut forge = transport.forge.borrow_mut();
    let env = skein_lib::Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH, limits: forge.config.clone() };
    for (path, body) in [
        (b".temper/ways.toml".as_slice(), WAYS),
        (b".temper/ways/change.toml".as_slice(), change.text),
        (b".temper/ways/upgrade-probe.toml".as_slice(), PROBE),
        (b".temper/charters/implementer.md".as_slice(), b"+++\nsettings = 'implementer'\n+++\nImplement the change.\n"),
        (
            b".temper/charters/upgrade-probe.md".as_slice(),
            b"+++\nsettings = 'triager'\n+++\nRecord the probe's result.\n",
        ),
        (b".temper/charters/reviewer.md".as_slice(), b"+++\nsettings = 'reviewer'\n+++\nReview the change.\n"),
        (b".temper/charters/chat.md".as_slice(), b"+++\nsettings = 'chat'\n+++\nReply to the person.\n"),
    ] {
        skein_fake_forge_domain::advance(&mut forge.domain, &env, b"playground/widget", b"main", path, body, 2)
            .expect("seed the source's ways");
    }
    while forge.domain.pop_observation().is_some() {}
}
pub(super) fn provider() -> skein_fake_peers::llm::Peer {
    let mut scripts = golden::llm_scripts();
    if !STATE.with(|s| s.borrow().upgrade) {
        let csv = scripts["cued"]
            .as_array_mut()
            .expect("cued")
            .iter_mut()
            .find(|script| {
                script["cue"].as_str().is_some_and(|cue| cue.starts_with("## Task\n\nAdd CSV export to widget"))
            })
            .expect("CSV chat");
        csv["turns"] = serde_json::json!([
            {"lines":[{"text":"The CSV plan is ready."},{"call":"wait","arguments":{}}],"finish":"tool_calls","tokens":2}
        ]);
    }
    let coding = scripts["cued"]
        .as_array_mut()
        .expect("cued")
        .iter_mut()
        .find(|s| s["cue"] == "## Task\n\nGolden coding in flight")
        .expect("coding script");
    coding["turns"].as_array_mut().expect("coding turns").insert(1, serde_json::json!({"lines":[{"pieces":[{"text":"Write after the remembered message.","hold":"upgrade-write"}]},{"call":"effect_forge", "arguments":{"repository":{"forge":1,"repository":1},"resource":{"kind":"repository"},"write":{"kind":"create_issue","key":"upgrade-write","title":"Upgrade once","body":"kept across starts"}}}],"finish":"tool_calls","tokens":7}));
    if STATE.with(|s| s.borrow().upgrade) {
        // The retained conversation may already hold assistant turns.
        coding["inputs"] = serde_json::json!([{"cue":"", "turn":0}]);
        coding["turns"] = serde_json::json!([{"lines":[{"call":"finish","arguments":{"form":"report","text":"Continued after upgrade","fields":{}}}],"finish":"tool_calls","tokens":1}]);
    }
    if STATE.with(|s| s.borrow().upgrade) {
        // Match both the retained chat and the live copy chat. The latter
        // must not select the original CSV script again after the upgrade.
        let cue = "## Task\n\nAdd CSV export to widget";
        let cued = scripts["cued"].as_array_mut().expect("system scripts");
        cued.retain(|script| !script["cue"].as_str().is_some_and(|text| text.starts_with(cue)));
        cued.push(serde_json::json!({
            "cue":cue,
            "inputs":[{"cue":"Resume paused chat", "turn":0}, {"cue":"", "turn":1}],
            "turns":[
                {"lines":[{"text":"Paused chat resumed"},{"call":"wait","arguments":{}}],"finish":"tool_calls","tokens":2},
                {"lines":[{"call":"wait","arguments":{}}],"finish":"tool_calls","tokens":1}
            ]
        }));
    }
    let document =
        temper_fake::llm::Document::decode(&serde_json::to_vec(&scripts).expect("scripts")).expect("LLM scripts");
    temper_fake::llm::peer(temper_fake::llm::configuration(
        &document,
        temper_playground::documents::KEY,
        temper_playground::documents::seeds(fixtures::SEED).llm,
    ))
    .expect("peer")
}

pub(super) fn forge_peer(transport: &temper_fake_git_hosted::Typed) -> skein_fake_peers::forge::Peer {
    let document = temper_fake::forge::Document::decode(temper_playground::stories::A.forge).expect("forge document");
    let seed = temper_playground::documents::seeds(fixtures::SEED).forge;
    let (_, mut table) = document.seed(seed);
    let table = STATE.with(|s| {
        let s = s.borrow();
        let mut tokens =
            skein_lib::List::with_capacity(table.tokens.len() + u32::try_from(s.tokens.len()).expect("tokens"));
        for token in table.tokens.into_boxed() {
            tokens.push(token).expect("token room");
        }
        for token in &s.tokens {
            tokens.push(token.clone()).expect("token room");
        }
        table.tokens = tokens;
        let mut users =
            skein_lib::List::with_capacity(table.users.len() + u32::try_from(s.users.len()).expect("users"));
        for user in table.users.into_boxed() {
            users.push(user).expect("user room");
        }
        for user in &s.users {
            users.push(user.clone()).expect("user room");
        }
        table.users = users;
        table
    });
    let mut peer = skein_fake_peers::forge::Peer::new(
        document.listen(),
        temper_fake::limits::peer(),
        table,
        temper_fake::forge::git_limits(),
        transport.forge.clone(),
        seed,
    )
    .expect("forge peer")
    .without_records();
    let token = temper_fake::credential::credential(seed, temper_fake::credential::ADMIN_TOKEN);
    temper_fake::forge::setup(peer.setup_mut(), &token);
    peer
}

pub(super) fn mutations(ledger: &[skein_fake_forge_domain::Observation]) -> Vec<skein_fake_forge_domain::Observation> {
    ledger
        .iter()
        .filter(|o| {
            !matches!(
                o,
                skein_fake_forge_domain::Observation::Refused { .. }
                    | skein_fake_forge_domain::Observation::Rejected { .. }
            )
        })
        .cloned()
        .collect()
}

pub(super) fn continued(store: &referee::Store) -> Result<(), String> {
    let (task, old_attempt) = STATE.with(|s| (s.borrow().task, s.borrow().attempt));
    let start = store
        .agent_records
        .iter()
        .find_map(|row| match row {
            referee::AgentRecord::Start { task: t, attempt, input: Some(input), .. }
                if *t == task && *attempt > old_attempt =>
            {
                Some(input)
            }
            _ => None,
        })
        .ok_or_else(|| String::from("mid-run task gets a new attempt"))?;
    if store.rows.values().any(|row| matches!(row, temper_engine_domain::Record::Forge {row} if matches!(row.as_ref(),temper_engine_domain_forge::Stored::Flight {task:t,..} if *t == task))) { return Err(String::from("recovered claim's forge write settled")); }
    let new = store
        .rows
        .values()
        .find_map(|row| match row {
            temper_engine_domain::Record::Core(Record::Tasks(
                jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
            )) if task.spec.words.as_ref() == b"After upgrade" => Some(task.number),
            _ => None,
        })
        .ok_or_else(|| String::from("new chat allocated"))?;
    STATE.with(|s| {
        let s = s.borrow();
        let maps = s.before.as_ref().ok_or_else(|| String::from("before"))?;
        let header = maps.deployment().map_err(|problem| format!("old header: {problem}"))?;
        if new <= header.tasks {
            return Err(String::from("new task above every kept task"));
        }
        if start.activation <= header.runs {
            return Err(String::from("new attempt above every kept attempt"));
        }
        let resumed = store
            .rows
            .values()
            .find_map(|r| match r {
                temper_engine_domain::Record::Core(Record::Core(CoreRecord::Turn(turn)))
                    if turn.task == 1 && skein_lib::bytes::find(&turn.transcript, b"Paused chat resumed").is_some() =>
                {
                    Some(turn)
                }
                _ => None,
            })
            .ok_or_else(|| String::from("paused chat's resumed turn"))?;
        if resumed.read.is_none_or(|number| number <= header.messages) {
            return Err(String::from("new message above every kept message"));
        }

        Ok(())
    })?;

    Ok(())
}
