//! A deployment starts without a repository (testing/qa/setups.md, 5).
use super::{forge, forge_document};
use serde_json::{Value, json};
use skein_fake_forge_domain as domain;
use skein_fake_forge_forgejo as wire;
use skein_fake_forge_http::git;
use skein_fake_peers::forge::Forge;
use skein_json::tokenizer;
use skein_lib::{
    Env, Intake, Queue, Time, Token, Wall, Writer,
    base64::{self, Alphabet},
    stream::{Down, Read, Up},
};

fn request(
    service: &mut wire::Service,
    forge: &mut Forge,
    method: &str,
    target: &str,
    headers: &str,
    body: &[u8],
) -> Vec<u8> {
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: token {}\r\nContent-Length: {}\r\n{headers}\r\n",
        "a".repeat(40),
        body.len()
    );
    exchange(service, forge, head.as_bytes(), body)
}

fn exchange(service: &mut wire::Service, forge: &mut Forge, head: &[u8], body: &[u8]) -> Vec<u8> {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: forge::git_limits() };
    let fake_env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: forge.config.clone() };
    let mut server = wire::Server::new(Token::new(1), &env.limits).expect("HTTP server");
    let mut above = Queue::uncapped();
    let mut below = Queue::uncapped();
    let mut replies = Queue::uncapped();
    let mut input = Intake::with_capacity(65536);
    input.append(head).expect("request head");
    input.append(body).expect("request body");
    let mut output = Vec::new();
    let mut closed = false;
    wire::start(&mut server, service, &env, &mut above, &mut below);
    for _ in 0..256 {
        wire::resume_with_domain(
            &mut server,
            service,
            wire::Hosted { domain: &mut forge.domain, config: &forge.config },
            &env,
            &mut above,
            &mut below,
        );
        while let Some(down) = below.pop() {
            let up = match down {
                Down::Demand { read: Read::Nothing, room: 0 } | Down::Finish => None,
                Down::Demand { read, room } => {
                    input.meet(read).map(Up::Bytes).or_else(|| (room > 0).then_some(Up::Room))
                }
                Down::Send(bytes) => {
                    output.extend_from_slice(&bytes);
                    None
                }
            };
            if let Some(up) = up {
                wire::up_with_domain(
                    &mut server,
                    service,
                    wire::Hosted { domain: &mut forge.domain, config: &forge.config },
                    &env,
                    up,
                    &mut above,
                    &mut below,
                );
            }
        }
        while let Some(event) = above.pop() {
            match event {
                wire::Event::Domain(event) => domain::step(&mut forge.domain, &fake_env, event, &mut replies),
                wire::Event::Close => wire::closed(&mut server, service, &env, &mut above, &mut below),
                wire::Event::Closed => closed = true,
            }
        }
        domain::fire(&mut forge.domain, &fake_env, &mut replies);
        while let Some(reply) = replies.pop() {
            if let Ok((_, reply)) = service.target(reply) {
                wire::down(&mut server, service, &env, reply, &mut above, &mut below);
            }
        }
        service.reclaim();
        forge.domain.reclaim();
        if (closed || server.is_settled()) && below.is_empty() {
            assert!(!output.is_empty(), "exchange settles with an HTTP response");
            return output;
        }
    }
    panic!("HTTP did not settle ({} unread bytes, {} response bytes)", input.len(), output.len())
}

fn forge_service(value: &Value) -> (wire::Service, Forge) {
    let document = forge::Document::decode(&serde_json::to_vec(value).expect("JSON")).expect("forge document");
    let (forge, config) = document.seed(23);
    let mut service = wire::Service::new(config, &forge::git_limits(), 23).expect("forge service");
    forge::setup(service.setup_mut(), &[b'a'; 40]);
    (service, forge)
}

#[track_caller]
fn response_body(response: &[u8], status: u16) -> &[u8] {
    assert!(response.starts_with(format!("HTTP/1.1 {status} ").as_bytes()), "{}", String::from_utf8_lossy(response));
    let split = response.windows(4).position(|bytes| bytes == b"\r\n\r\n").expect("HTTP head");
    &response[split.checked_add(4).expect("head ends within response")..]
}

#[test]
fn an_empty_forge_serves_the_repository_its_admin_makes() {
    let mut value = forge_document();
    value["repositories"] = json!([]);
    let (mut service, mut forge) = forge_service(&value);
    service.setup_mut().org(b"work", b"temper-admin");
    let made = request(
        &mut service,
        &mut forge,
        "POST",
        "/api/v1/orgs/work/repos",
        "",
        br#"{"name":"hello","default_branch":"main","private":false,"auto_init":true}"#,
    );
    response_body(&made, 201);
    let read = request(&mut service, &mut forge, "GET", "/api/v1/repos/work/hello", "", b"");
    let repository: Value = serde_json::from_slice(response_body(&read, 200)).expect("repository JSON");
    assert_eq!(repository["id"], 1);
    assert_eq!(repository["owner"]["login"], "work");
    assert_eq!(repository["name"], "hello");
    assert!(forge.domain.branch(b"work/hello", b"main").is_some());
}

fn git_request(service: &mut wire::Service, forge: &mut Forge, call: &git::Call) -> git::Answer {
    let limits = forge::git_limits().git();
    let encoded = git::client::encode(call, &limits).expect("Git request fits the route");
    let target = core::str::from_utf8(&encoded.target).unwrap();
    let response = request(service, forge, "POST", target, "", &encoded.body);
    let body = response_body(&response, 200);
    let mut feed = tokenizer::Feed::new(body, &limits.documents.json);
    let mut decoder = git::client::decoder(call.name(), 200, Time::ZERO, &limits);
    let mut want = tokenizer::Request::Next;
    for _ in 0..=body.len() {
        want = match git::client::step(&mut decoder, &limits, &feed.answer(want)) {
            git::client::Step::Demand(next) => next,
            git::client::Step::Decoded(answer) => return answer.expect("Git answer"),
            git::client::Step::Malformed => panic!("malformed Git answer"),
        };
    }
    panic!("Git decoder did not settle")
}

#[test]
fn a_tree_larger_than_sixteen_files_round_trips_over_git() {
    // Exercise a wider tree within the HTTP pump's turn bound.
    const FILES: u8 = 17;
    let (mut service, mut fake) = forge_service(&forge_document());
    let tree: Box<[_]> = (0..FILES)
        .map(|i| domain::api::File {
            path: format!("file-{i:02}").into_bytes().into_boxed_slice(),
            content: Box::new([i, 0, 0xff]),
        })
        .collect();
    let message: Box<[u8]> = b"working tree\n".as_slice().into();
    let call = git::Call::CommitTree { parent: None, merging: None, tree: tree.clone(), message: message.clone() };
    let git::Answer::Stored(Some(commit)) = git_request(&mut service, &mut fake, &call) else { panic!("stored tree") };
    let call = git::Call::Objects { commits: Box::new([commit]) };
    assert_eq!(
        git_request(&mut service, &mut fake, &call),
        git::Answer::Objects {
            objects: Box::new([git::Object { commit, parent: None, merge_parent: None, tree, message }]),
            graph: Box::new([]),
        }
    );
}

#[test]
fn the_git_route_refuses_an_oversized_request_at_the_head() {
    const PAST_CAP: u32 = (3 << 20) + 1;
    let (mut service, mut fake) = forge_service(&forge_document());
    let head = format!("POST /.fake/git/commit-tree HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {PAST_CAP}\r\n\r\n");
    let before = fake.domain.room().commits;
    response_body(&exchange(&mut service, &mut fake, head.as_bytes(), b""), 413);
    assert_eq!(fake.domain.room().commits, before);
}

// A file at the QA forge's 32 KiB content and raw answer bounds.
const FILE_BYTES: u32 = 32_768;
const REPOSITORY: &str = "fake/widget";
const BRANCH: &str = "qa-charter";
const PATH: &str = ".temper/charters/implementer.md";

fn writable_repository() -> (wire::Service, Forge) {
    let (service, mut forge) = forge_service(&forge_document());
    let admin = service.setup().find(b"temper-admin").expect("admin account");
    domain::grant(&mut forge.domain, REPOSITORY.as_bytes(), admin.id, domain::api::Permission::Write);
    (service, forge)
}

fn post_file(service: &mut wire::Service, forge: &mut Forge, bytes: &[u8]) -> Vec<u8> {
    let length = base64::encoded_len(Alphabet::Standard, u32::try_from(bytes.len()).unwrap()).unwrap();
    let mut encoded = Writer::new(skein_lib::usize_of(length));
    base64::encode(Alphabet::Standard, bytes, &mut encoded).expect("measured base64");
    let body = json!({
        "branch": "main",
        "new_branch": BRANCH,
        "message": "Copy the implementer charter",
        "files": [{"operation": "create", "path": PATH, "content": String::from_utf8_lossy(&encoded.finish())}],
    });
    request(
        service,
        forge,
        "POST",
        &format!("/api/v1/repos/{REPOSITORY}/contents"),
        "",
        &serde_json::to_vec(&body).unwrap(),
    )
}

#[test]
fn a_file_at_the_bound_round_trips_over_forgejo() {
    let (mut service, mut forge) = writable_repository();
    let bytes = vec![b'x'; skein_lib::usize_of(FILE_BYTES)];
    let posted = post_file(&mut service, &mut forge, &bytes);
    let commit: Value = serde_json::from_slice(response_body(&posted, 201)).expect("commit JSON");
    let head = commit["commit"]["sha"].as_str().expect("commit id");

    let contents = request(
        &mut service,
        &mut forge,
        "GET",
        &format!("/api/v1/repos/{REPOSITORY}/contents/{PATH}?ref={BRANCH}"),
        "",
        b"",
    );
    let file: Value = serde_json::from_slice(response_body(&contents, 200)).expect("contents JSON");
    let encoded = file["content"].as_str().expect("base64 content");
    assert_eq!(&*base64::decode(Alphabet::Standard, encoded.as_bytes(), FILE_BYTES).unwrap(), bytes);

    // The fake's raw route reads the branch's head by commit ID.
    let raw = request(
        &mut service,
        &mut forge,
        "GET",
        &format!("/api/v1/repos/{REPOSITORY}/raw/{PATH}?ref={head}"),
        &format!("Range: bytes=0-{}\r\n", FILE_BYTES - 1),
        b"",
    );
    assert_eq!(response_body(&raw, 206), bytes);
}

#[test]
fn a_file_past_the_bound_leaves_no_branch_or_commit() {
    let (mut service, mut forge) = writable_repository();
    let commits = forge.domain.room().commits;
    let bytes = vec![b'x'; skein_lib::usize_of(FILE_BYTES + 1)];
    response_body(&post_file(&mut service, &mut forge, &bytes), 413);
    assert_eq!(forge.domain.branch(REPOSITORY.as_bytes(), BRANCH.as_bytes()), None);
    assert_eq!(forge.domain.room().commits, commits);
}
