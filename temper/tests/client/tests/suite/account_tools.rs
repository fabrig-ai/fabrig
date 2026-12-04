use skein_lib::Secret;
use temper_client_world::{
    app::{Event, Root},
    fixtures,
    front::{Joint, account_acts as accounts},
};
const KEY: &[u8] = b"test-private-key";
const ADD: &[&[u8]] = &[b"account", b"add-key", b"3", b"file", b"--key", b"tools-key"];
const SECOND: &[&[u8]] = &[b"account", b"add-key", b"3", b"file", b"--key", b"second-key"];
fn call(front: &mut Joint, root: &mut Root, number: u32, words: &[&[u8]], value: Option<Secret>) {
    let Event::Call { call, json, .. } = fixtures::call(words) else { unreachable!() };
    accounts::event(front, root, Event::Call { number, call, json, value });
}
#[test]
fn a_lost_tools_key_answer_recovers_one_account() {
    // The first owner also sees the fixture's preseeded deployment account.
    const ADDED_PARTY_ACCOUNTS: usize = 1;
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    accounts::lose_next(&mut front);
    call(&mut front, &mut root, 1, ADD, Some(Secret::new(KEY.into())));
    accounts::kept(&mut front);
    accounts::settle(&mut front, &mut root);
    accounts::lost(&mut front, &mut root);
    assert_eq!(root.agent().printed(1).expect("lost answer").status, 1);
    call(&mut front, &mut root, 2, ADD, Some(Secret::new(KEY.into())));
    assert_eq!(root.agent().printed(2).expect("original answer").status, 0);
    call(&mut front, &mut root, 4, &[b"account", b"list", b"--json"], None);
    let printed = root.agent().printed(4).expect("one account projection");
    let text = std::str::from_utf8(&printed.stdout).expect("JSON");
    assert_eq!(text.matches("\"holder\":{\"party\":").count(), ADDED_PARTY_ACCOUNTS, "{text}");
    accounts::assert_no_carried(&front);
}
#[test]
fn a_tools_connect_wait_settles_at_the_first_grant() {
    use jig_domain_accounts as a;
    use jig_domain_link::{Form, Scheme};
    use skein_lib::Duration;
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    call(&mut front, &mut root, 1, &[b"account", b"connect", b"3", b"--key", b"sign-in"], None);
    let source = accounts::signing(&front);
    front.engine.protocol.defer_grant_for = Some(source);
    front.engine.send(temper_engine_domain::Event::Account(a::Event::Visited {
        source,
        address: b"http://engine/visit".as_slice().into(),
    }));
    accounts::settle(&mut front, &mut root);
    assert_eq!(root.agent().printed(1).expect("durable visit").status, 0);
    call(&mut front, &mut root, 2, &[b"account", b"list", b"--until", b"settled"], None);
    assert!(root.agent().printed(2).is_none());
    front.engine.send(temper_engine_domain::Event::Account(a::Event::SignedIn {
        source,
        subject: b"subject".as_slice().into(),
        display: b"Test".as_slice().into(),
        declined: false,
        said: jig_domain_accounts::Said::default(),
    }));
    accounts::settle(&mut front, &mut root);
    assert!(root.agent().printed(2).is_none(), "the made source still awaits its grant");
    front.engine.protocol.defer_grant_for = None;
    front.engine.send(temper_engine_domain::Event::Account(a::Event::Component(a::FromComponent::Granted {
        account: source,
        generation: 1,
        valid: Duration::from_secs(60),
        form: Form::Credential(Scheme::Bearer),
    })));
    accounts::settle(&mut front, &mut root);
    assert_eq!(root.agent().printed(2).expect("settled watch").status, 0);
}
#[test]
fn tools_rank_reaches_the_account_holder() {
    let (mut front, mut root, account) = key_fixture();
    call(&mut front, &mut root, 3, SECOND, Some(Secret::new(KEY.into())));
    accounts::kept(&mut front);
    accounts::settle(&mut front, &mut root);
    assert_eq!(root.agent().printed(3).expect("second key kept").status, 0);
    call(&mut front, &mut root, 4, &[b"account", b"rank", account.as_bytes(), b"2"], None);
    assert_eq!(root.agent().printed(4).expect("ranked").status, 0);
    call(&mut front, &mut root, 5, &[b"account", b"list", b"--json"], None);
    let after = std::str::from_utf8(&root.agent().printed(5).expect("ranked order").stdout).expect("JSON");
    let first = after.find("\"place\":0,\"provider\":").expect("first account");
    let moved = after.find(&format!("{{\"number\":{account},\"place\":1,\"provider\":")).expect("moved account");
    assert!(first < moved, "{after}");
}
#[test]
fn tools_retry_preserves_the_engines_not_limited_refusal() {
    let (mut front, mut root, account) = key_fixture();
    call(&mut front, &mut root, 3, &[b"account", b"retry", account.as_bytes()], None);
    assert_eq!(root.agent().printed(3).expect("not limited").status, 2);
}
#[test]
fn tools_forget_removes_the_account() {
    let (mut front, mut root, account) = key_fixture();
    call(&mut front, &mut root, 3, &[b"account", b"forget", account.as_bytes()], None);
    assert_eq!(root.agent().printed(3).expect("forgotten").status, 0);
    call(&mut front, &mut root, 4, &[b"account", b"list", b"--json"], None);
    let printed = root.agent().printed(4).expect("account removed");
    assert!(skein_lib::bytes::find(&printed.stdout, b"\"party\":[]").is_some());
}
fn key_fixture() -> (Joint, Root, String) {
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    call(&mut front, &mut root, 1, ADD, Some(Secret::new(KEY.into())));
    let source = accounts::kept(&mut front);
    accounts::settle(&mut front, &mut root);
    assert_eq!(root.agent().printed(1).expect("key kept").status, 0);
    assert_ne!(source, 0);
    call(&mut front, &mut root, 2, &[b"account", b"list", b"--json"], None);
    let text = std::str::from_utf8(&root.agent().printed(2).expect("account number").stdout).expect("JSON");
    let account =
        text.split("\"number\":").nth(1).expect("party account").split(',').next().expect("number end").to_owned();
    (front, root, account)
}

#[test]
fn a_tools_chat_choice_reaches_its_task_document() {
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    call(
        &mut front,
        &mut root,
        1,
        &[
            b"chat",
            b"start",
            b"--template",
            b"ask-temper",
            b"--project",
            b"1",
            b"--model",
            b"scripted",
            b"--key",
            b"choice",
            b"Hello",
        ],
        None,
    );
    let task = fixtures::done_task(root.agent().printed(1).expect("created chat"));
    call(&mut front, &mut root, 2, &[b"task", b"show", task.to_string().as_bytes(), b"--json"], None);
    let printed = root.agent().printed(2).expect("task document");
    let text = std::str::from_utf8(&printed.stdout).expect("JSON");
    assert!(text.contains("\"main\":{\"model\":\"scripted\",\"effort\":null,\"speed\":null}"), "{text}");
}

#[test]
fn a_tools_chat_effort_reaches_its_task_document() {
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    call(
        &mut front,
        &mut root,
        1,
        &[
            b"chat",
            b"start",
            b"--template",
            b"ask-temper",
            b"--project",
            b"1",
            b"--model",
            b"effort-model",
            b"--effort",
            b"high",
            b"--key",
            b"effort-choice",
            b"Hello",
        ],
        None,
    );
    let task = fixtures::done_task(root.agent().printed(1).expect("created chat"));
    call(&mut front, &mut root, 2, &[b"task", b"show", task.to_string().as_bytes(), b"--json"], None);
    let printed = root.agent().printed(2).expect("task document");
    let text = std::str::from_utf8(&printed.stdout).expect("JSON");
    assert!(text.contains("\"main\":{\"model\":\"effort-model\",\"effort\":\"high\",\"speed\":null}"), "{text}");
}

#[test]
fn a_tools_declaration_is_visible_with_its_host_in_accounts() {
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    call(
        &mut front,
        &mut root,
        1,
        &[b"account", b"declare", b"3", b"claude_code", b"claude-work", b"--key", b"declare-login"],
        None,
    );
    let declared = root.agent().printed(1).expect("durable declaration");
    assert_eq!(declared.status, 0, "{declared:?}");
    assert!(
        skein_lib::bytes::find(
            &declared.stdout,
            b"temper program-login --config CONFIG --data DATA --cache CACHE claude-work"
        )
        .is_some()
    );
    call(&mut front, &mut root, 2, &[b"account", b"list", b"--json"], None);
    let printed = root.agent().printed(2).expect("declared source and hosts");
    assert_eq!(printed.status, 0);
    let text = std::str::from_utf8(&printed.stdout).expect("accounts JSON");
    for fact in [
        "Scripted",
        "\"kind\":\"program\",\"state\":{\"kind\":\"granted\"},\"usable\":false",
        "\"name\":\"claude-work\"",
        "\"program_hosts\":[{\"name\":\"worker\"",
        "\"connected\":true",
        "\"programs\":[{\"name\":\"claude-work\",\"state\":null",
    ] {
        assert!(text.contains(fact), "missing {fact}: {text}");
    }
}

// temper/docs/design/client/ctl/testing.md, 2: Anthropic's three ways of adding a key.
#[test]
fn anthropic_keys_stand_alone_follow_a_program_and_belong_to_the_deployment() {
    let (mut front, mut root) = accounts::anthropic_tools_fixture(fixtures::SEED);
    anthropic_key(&mut front, &mut root, 1, &[b"account", b"add-key", b"2", b"file", b"--key", b"claude-key"]);
    let first = account_list(&mut front, &mut root, 2);
    let party = first["party"].as_array().expect("personal accounts");
    assert_eq!(party.len(), 1);
    assert_anthropic(&party[0], &["key"]);
    assert!(party[0]["holder"]["party"].is_number());
    let holder = party[0]["holder"].clone();
    let key_account = party[0]["number"].clone();

    call(
        &mut front,
        &mut root,
        3,
        &[b"account", b"declare", b"2", b"claude_code", b"personal", b"--key", b"claude-login"],
        None,
    );
    assert_call_succeeded(&root, 3);
    let declared = account_list(&mut front, &mut root, 4);
    let party = declared["party"].as_array().expect("personal accounts");
    assert_eq!(party.len(), 2);
    assert_anthropic(&party[0], &["key"]);
    let program = &party[1];
    assert_anthropic(program, &["program"]);
    assert_eq!(program["holder"], holder);
    let number = program["number"].as_u64().expect("program account number").to_string();
    anthropic_key(
        &mut front,
        &mut root,
        5,
        &[b"account", b"add-key", b"2", b"file", b"--account", number.as_bytes(), b"--key", b"claude-fallback"],
    );
    let joined = account_list(&mut front, &mut root, 6);
    let party = joined["party"].as_array().expect("personal accounts");
    assert_eq!(party.len(), 2);
    assert_anthropic(&party[0], &["key"]);
    assert_eq!(party[0]["number"], key_account);
    assert_anthropic(&party[1], &["program", "key"]);
    assert_eq!(party[1]["number"], program["number"]);
    assert_eq!(party[1]["holder"], program["holder"]);
    assert_eq!(party[1]["sources"][0]["name"], "personal");

    anthropic_key(
        &mut front,
        &mut root,
        7,
        &[b"account", b"add-key", b"2", b"file", b"--deployment", b"--key", b"claude-deployment"],
    );
    let final_list = account_list(&mut front, &mut root, 8);
    assert_eq!(final_list["party"], joined["party"], "deployment addition leaves both personal accounts unchanged");
    let deployment = final_list["deployment"].as_array().expect("deployment accounts");
    let account = deployment.iter().find(|account| account["provider"] == 2).expect("deployment's Anthropic key");
    assert_anthropic(account, &["key"]);
    assert_eq!(account["holder"]["deployment"], true);
    accounts::assert_no_carried(&front);
}
fn assert_call_succeeded(root: &Root, number: u32) {
    let answer = root.agent().printed(number).expect("ctl answer");
    assert_eq!(answer.status, 0, "call {number}: {answer:?}");
}
fn anthropic_key(front: &mut Joint, root: &mut Root, number: u32, words: &[&[u8]]) {
    call(front, root, number, words, Some(Secret::new(KEY.into())));
    if root.agent().printed(number).is_some() {
        assert_call_succeeded(root, number);
    }
    accounts::kept(front);
    accounts::settle(front, root);
    assert_call_succeeded(root, number);
}
fn account_list(front: &mut Joint, root: &mut Root, number: u32) -> serde_json::Value {
    call(front, root, number, &[b"account", b"list", b"--json"], None);
    assert_call_succeeded(root, number);
    let answer = root.agent().printed(number).expect("account list");
    let document: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("account list JSON");
    document["accounts"].clone()
}
fn assert_anthropic(account: &serde_json::Value, kinds: &[&str]) {
    assert_eq!(account["provider"], 2);
    assert_eq!(account["provider_name"]["bytes"], "anthropic");
    let sources = account["sources"].as_array().expect("account sources");
    let actual: Vec<_> = sources.iter().map(|source| source["kind"].as_str().expect("source kind")).collect();
    assert_eq!(actual, kinds);
}

#[test]
fn a_forgotten_declaration_is_declared_again_under_its_name() {
    let (mut front, mut root) = accounts::tools_fixture(fixtures::SEED);
    call(
        &mut front,
        &mut root,
        1,
        &[b"account", b"declare", b"3", b"claude_code", b"claude-work", b"--key", b"declare-login"],
        None,
    );
    assert_eq!(root.agent().printed(1).expect("first declaration").status, 0);
    let worker = *front.engine.protocol.sources.last().expect("worker received the program sources");
    call(&mut front, &mut root, 2, &[b"account", b"list", b"--json"], None);
    let listed = root.agent().printed(2).expect("account holding the declaration");
    assert_eq!(listed.status, 0);
    let text = std::str::from_utf8(&listed.stdout).expect("accounts JSON");
    assert!(text.contains("\"name\":\"claude-work\",\"kind\":\"program\""), "{text}");
    let account =
        text.split("\"number\":").nth(1).expect("party account").split(',').next().expect("number end").to_owned();
    call(&mut front, &mut root, 3, &[b"account", b"forget", account.as_bytes()], None);
    assert!(root.agent().printed(3).is_none(), "forget waits for the worker's sign-out answer");
    accounts::program_signed_out(&mut front, &mut root, b"claude-work");
    let forgotten = root.agent().printed(3).expect("program signed out and account forgotten");
    assert_eq!(forgotten.status, 0, "{forgotten:?}");
    assert!(skein_lib::bytes::find(&forgotten.stdout, b"Signed out on every machine.").is_some());
    let Event::Call { call: declaration, json, .. } =
        fixtures::call(&[b"account", b"declare", b"3", b"claude_code", b"claude-work", b"--key", b"declare-again"])
    else {
        unreachable!()
    };
    accounts::press_turn(&mut front, &mut root, Event::Call { number: 4, call: declaration, json, value: None });
    front.engine.settle();
    let checked = front.engine.delivered.iter().any(|delivery| {
        matches!(delivery,
            temper_engine_domain::Delivery::Link { channel, down: jig_domain_host::LinkDown::Check { name } }
            if *channel == worker && name.as_bytes() == b"claude-work")
    });
    accounts::settle(&mut front, &mut root);
    let revived = root.agent().printed(4).expect("revived declaration");
    assert_eq!(revived.status, 0, "{revived:?}");
    assert!(
        skein_lib::bytes::find(
            &revived.stdout,
            b"temper program-login --config CONFIG --data DATA --cache CACHE claude-work"
        )
        .is_some()
    );
    assert!(checked, "the revival asks the worker to check claude-work's login");
    call(&mut front, &mut root, 5, &[b"account", b"list", b"--json"], None);
    let listed = root.agent().printed(5).expect("revived source and hosts");
    assert_eq!(listed.status, 0);
    let text = std::str::from_utf8(&listed.stdout).expect("accounts JSON");
    for fact in [
        "\"kind\":\"program\",\"state\":{\"kind\":\"granted\"},\"usable\":false",
        "\"name\":\"claude-work\"",
        "\"program_hosts\":[{\"name\":\"worker\"",
        "\"programs\":[{\"name\":\"claude-work\",\"state\":null",
    ] {
        assert!(text.contains(fact), "missing {fact}: {text}");
    }
    call(
        &mut front,
        &mut root,
        6,
        &[b"account", b"declare", b"3", b"claude_code", b"claude-work", b"--key", b"declare-taken"],
        None,
    );
    let taken = root.agent().printed(6).expect("live name refused");
    assert_eq!(taken.status, 2, "{taken:?}");
    let stderr = std::str::from_utf8(&taken.stderr).expect("refusal text");
    assert!(
        stderr.contains(concat!(
            "account declare: program name claude-work is taken\n",
            "Declare under another name. If account list shows a source of yours named claude-work, ",
            "check its login instead: account verify ACCOUNT --source program"
        )),
        "{stderr}"
    );
}
