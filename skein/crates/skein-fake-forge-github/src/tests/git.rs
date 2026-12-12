use super::fixtures::{self as f, Harness, boxed};
use crate::{
    GitCall, Minted,
    installations::{Kind, Reach, Scope},
    service::{Outcome, Request},
};
use skein_fake_forge_domain::{self as domain, api};
use skein_fake_forge_http::git::{self, Call};
use skein_forge::github::{
    document::{Document, Kind as DocumentKind},
    request::{Method, Scope as Requested},
};
use skein_lib::{
    Duration, List, ReplyTo, Secret, Token, Wall,
    base64::{self, Alphabet},
};

fn basic(login: &[u8], token: &[u8]) -> Secret {
    let value = f::parts(&[login, b":", token]);
    let length = base64::encoded_len(Alphabet::Standard, u32::try_from(value.len()).expect("bounded basic header"))
        .expect("bounded basic header");
    let mut encoded = skein_lib::Writer::new(usize::try_from(length).expect("bounded basic header"));
    base64::encode(Alphabet::Standard, &value, &mut encoded).expect("fixture basic credential");
    Secret::new(f::parts(&[b"Basic ", &encoded.finish()]))
}
fn call(h: &mut Harness, call: &Call, authorization: Option<&Secret>) -> crate::service::Response {
    let encoded = git::client::encode(call, &crate::git::limits(&h.limits)).expect("fixture git call");
    #[expect(clippy::manual_map, reason = "step code spells Option transformations with exhaustive matches")]
    let authorization = match authorization {
        Some(secret) => Some(secret.expose()),
        None => None,
    };
    h.ask(Method::Post, &encoded.target, authorization, &encoded.body)
}
fn clone() -> Call {
    Call::Clone { repository: boxed(b"acme/widgets") }
}
const REPOSITORY: &[u8] = b"acme/widgets";
const TRUNK: &[u8] = b"trunk";
const FIRST: u64 = 1; // The fixture repository's initial commit.

fn push(commit: u64) -> Call {
    update(commit, FIRST)
}
fn update(commit: u64, parent: u64) -> Call {
    Call::Push { repository: boxed(REPOSITORY), branch: boxed(TRUNK), commit, expected: Some(parent) }
}
fn branch_head(h: &Harness, branch: &[u8]) -> Result<api::Answer, api::Error> {
    h.domain.inspect(&h.env.limits, REPOSITORY, &api::Read::Branch { branch: boxed(branch) })
}
fn head(h: &Harness) -> Result<api::Answer, api::Error> {
    branch_head(h, TRUNK)
}
fn commit(h: &mut Harness) -> u64 {
    domain::grant(&mut h.domain, b"acme/widgets", f::BOT, api::Permission::Write);
    commit_files(h, h.first, None, &[])
}
#[test]
fn a_minted_token_clones_and_pushes_on_the_private_route() {
    let mut h = Harness::new();
    let mut expected = List::with_capacity(4);
    for (contents, mint) in [(true, 1), (false, 2)] {
        let token = h.mint(1, contents).token;
        assert_eq!(h.service.installations().minted(), mint);
        let authorization = basic(b"x-access-token", token.expose());
        let parent = h.first;
        let next = commit(&mut h);
        assert_eq!(call(&mut h, &clone(), Some(&authorization)).status, 200);
        let push = Call::Push {
            repository: boxed(b"acme/widgets"),
            branch: boxed(b"trunk"),
            commit: next,
            expected: Some(parent),
        };
        assert_eq!(call(&mut h, &push, Some(&authorization)).status, 200);
        assert_eq!(head(&h), Ok(api::Answer::Commit(next)));
        h.first = next;
        for writes in [false, true] {
            expected.push(GitCall { minted: Some(Minted { installation: 1, mint }), writes, status: 200 }).unwrap();
        }
    }
    assert!(h.service.git_calls().iter().eq(expected.iter()));
}
struct Row {
    authorization: Option<Secret>,
    repository: &'static [u8],
    status: u16,
    minted: Option<Minted>,
}

#[test]
fn the_private_route_refuses_each_failing_credential() {
    let limits = crate::Limits {
        installations: crate::installations::Limits { tokens: 8, ..f::limits().installations },
        ..f::limits()
    };
    let mut config = f::config();
    config.tokens = List::with_capacity(1);
    config.tokens.push((Secret::new(boxed(b"person-token")), 31, None)).unwrap();
    let mut h = Harness::with(limits, config);
    let next = commit(&mut h);
    let now = h.now;
    let valid = h.service.installations_mut().mint(1, Scope::Contents, now).unwrap().0;
    let revoked = h.service.installations_mut().mint(1, Scope::Full, now).unwrap().0;
    assert!(h.service.installations_mut().revoke(revoked.expose()));
    let expired = h.service.installations_mut().mint(1, Scope::Full, Wall::EPOCH).unwrap().0;
    // The fixture clock is before an hour; move to the expiry boundary.
    h.now = Wall::from_nanos(crate::installations::TOKEN_LIFE.as_nanos());
    assert!(h.service.installations_mut().suspend(3, false));
    let suspended = h.service.installations_mut().mint(3, Scope::Full, h.now).unwrap().0;
    assert!(h.service.installations_mut().suspend(3, true));
    let deleted = h.service.installations_mut().mint(2, Scope::Full, h.now).unwrap().0;
    assert!(h.service.installations_mut().remove(2));
    let other = h.service.installations_mut().install(23, b"example", Kind::User, Reach::All, h.now).unwrap();
    let foreign = h.service.installations_mut().mint(other, Scope::Full, h.now).unwrap().0;
    assert!(h.service.installations_mut().set_reach(1, f::listed(&[2])));
    let issued = Some(Minted { installation: 1, mint: 1 });
    let rows = [
        Row { authorization: None, repository: b"acme/widgets", status: 401, minted: None },
        Row { authorization: Some(f::bearer(valid.expose())), repository: b"acme/widgets", status: 401, minted: None },
        Row {
            authorization: Some(basic(b"someone", valid.expose())),
            repository: b"acme/widgets",
            status: 403,
            minted: issued,
        },
        Row {
            authorization: Some(basic(b"x-access-token", b"person-token")),
            repository: b"acme/widgets",
            status: 403,
            minted: None,
        },
        Row {
            authorization: Some(basic(b"x-access-token", b"unknown")),
            repository: b"acme/widgets",
            status: 403,
            minted: None,
        },
        Row {
            authorization: Some(basic(b"x-access-token", revoked.expose())),
            repository: b"acme/widgets",
            status: 403,
            minted: None,
        },
        Row {
            authorization: Some(basic(b"x-access-token", expired.expose())),
            repository: b"acme/widgets",
            status: 403,
            minted: Some(Minted { installation: 1, mint: 3 }),
        },
        Row {
            authorization: Some(basic(b"x-access-token", suspended.expose())),
            repository: b"acme/widgets",
            status: 403,
            minted: Some(Minted { installation: 3, mint: 4 }),
        },
        Row {
            authorization: Some(basic(b"x-access-token", deleted.expose())),
            repository: b"acme/widgets",
            status: 403,
            minted: None,
        },
        Row {
            authorization: Some(basic(b"x-access-token", foreign.expose())),
            repository: b"acme/widgets",
            status: 404,
            minted: Some(Minted { installation: other, mint: 6 }),
        },
        Row {
            authorization: Some(basic(b"x-access-token", valid.expose())),
            repository: b"acme/tools",
            status: 404,
            minted: issued,
        },
    ];
    for row in rows {
        let before = h.calls;
        let request = Call::Push {
            repository: boxed(row.repository),
            branch: boxed(b"trunk"),
            commit: next,
            expected: Some(h.first),
        };
        assert_eq!(call(&mut h, &request, row.authorization.as_ref()).status, row.status);
        assert_eq!(h.calls, before, "refusal never reaches the domain");
        assert_eq!(head(&h), Ok(api::Answer::Commit(h.first)));
        assert_eq!(
            h.service.git_calls().iter().last(),
            Some(&GitCall { minted: row.minted, writes: true, status: row.status })
        );
    }
}
#[test]
fn a_tokens_life_is_the_scenarios() {
    let life = Duration::from_secs(2);
    let mut h = Harness::with(f::limits(), crate::Config { token_life: life, ..f::config() });
    let start = h.now.as_nanos();
    let token = h.mint(1, true);
    assert_eq!(token.expires.as_nanos(), start.checked_add(life.as_nanos()).unwrap());
    let authorization = basic(b"x-access-token", token.token.expose());
    for (offset, status) in [(life.as_nanos().checked_sub(1).unwrap(), 200), (life.as_nanos(), 403)] {
        h.now = Wall::from_nanos(start.checked_add(offset).unwrap());
        assert_eq!(call(&mut h, &clone(), Some(&authorization)).status, status);
    }
}
#[test]
fn the_git_record_keeps_the_newest_calls() {
    let mut h = Harness::with(crate::Limits { git_records: 2, ..f::limits() }, f::config());
    let token = h.mint(1, false).token;
    let authorization = basic(b"x-access-token", token.expose());
    assert_eq!(call(&mut h, &clone(), None).status, 401);
    let first = h.first;
    assert_eq!(call(&mut h, &push(first), Some(&authorization)).status, 403);
    assert_eq!(call(&mut h, &clone(), Some(&authorization)).status, 200);
    let expected = [
        GitCall { minted: Some(Minted { installation: 1, mint: 1 }), writes: true, status: 403 },
        GitCall { minted: Some(Minted { installation: 1, mint: 1 }), writes: false, status: 200 },
    ];
    assert!(h.service.git_calls().iter().eq(expected.iter()));
}
#[test]
fn a_protected_branch_refuses_a_tokens_push_as_the_domain_does() {
    let protection = api::Protection {
        linear: false,
        code_owners: false,
        bypassing_users: Box::new([]),
        queue: false,
        branch: boxed(b"trunk"),
        contexts: Box::new([]),
        approvals: 0,
        dismiss_stale: false,
    };
    let mut h = Harness::with_protection(f::limits(), f::config(), f::domain_config(), Some(protection));
    let next = commit(&mut h);
    let token = h.mint(1, true).token;
    let authorization = basic(b"x-access-token", token.expose());
    assert_eq!(call(&mut h, &push(next), Some(&authorization)).status, 403);
    assert_eq!(head(&h), Ok(api::Answer::Commit(h.first)));
    assert_eq!(h.service.git_calls().iter().last().unwrap().status, 403);
}
#[test]
fn private_git_does_not_require_rest_headers() {
    let mut h = Harness::new();
    let token = h.mint(1, true).token;
    let authorization = basic(b"x-access-token", token.expose());
    let encoded = git::client::encode(&clone(), &crate::git::limits(&h.limits)).unwrap();
    let outcome = h.service.request(
        &Request {
            validator: None,
            method: Method::Post,
            target: &encoded.target,
            body: &encoded.body,
            authorization: Some(authorization.expose()),
            version: None,
            agent: false,
        },
        h.now,
        ReplyTo::new(Token::new(77)),
    );
    let Outcome::Call(pending, event) = outcome else { panic!("git domain call") };
    let result = h.drive(event);
    let Outcome::Reply(response) = h.service.finish(pending, result, ReplyTo::new(Token::new(77)), &h.domain) else {
        panic!("git reply")
    };
    assert_eq!(response.status, 200);
}
#[test]
fn zero_token_life_and_zero_git_records_are_refused() {
    assert_eq!(
        crate::Service::new(crate::Config { token_life: Duration::ZERO, ..f::config() }, &f::limits(), 1).err(),
        Some(crate::Problem::Config)
    );
    assert_eq!(
        crate::Service::new(f::config(), &crate::Limits { git_records: 0, ..f::limits() }, 1).err(),
        Some(crate::Problem::Limits)
    );
}

#[test]
fn github_fake_git_keeps_documents_refs_out_of_heads_but_reads_their_history() {
    use super::read_support as r;
    use skein_forge::api as client;
    const REF: &[u8] = b"refs/temper/temper/1/d2";
    let mut h = r::harness();
    let first = h.first;
    let one = commit(&mut h);
    let two = domain::commit_tree(
        &mut h.domain,
        &h.env.limits,
        Some(one),
        None,
        Box::new([api::File { path: boxed(b"plan.md"), content: boxed(b"plan bytes") }]),
        b"second save\n",
    )
    .unwrap();
    let minted = h.mint(1, false).token;
    let authorization = basic(b"x-access-token", minted.expose());
    let call_push = |commit, expected| Call::PushRef {
        repository: boxed(b"acme/widgets"),
        reference: boxed(REF),
        commit,
        expected,
    };
    let fetch = Call::Fetch { repository: boxed(b"acme/widgets"), want: api::Want::Ref(boxed(REF)) };
    let initial = call(&mut h, &clone(), Some(&authorization));
    for (request, status) in
        [(call_push(one, None), 200), (call_push(two, Some(first)), 409), (call_push(two, Some(one)), 200)]
    {
        assert_eq!(call(&mut h, &request, Some(&authorization)).status, status, "{request:?}");
    }
    let fetched = call(&mut h, &fetch, Some(&authorization));
    let answer = git::server::encode(&git::Answer::Commit(two), &crate::git::limits(&h.limits)).unwrap();
    assert_eq!((fetched.status, fetched.body), (200, answer));
    assert_eq!(call(&mut h, &clone(), Some(&authorization)).body, initial.body);
    let token = f::bearer(minted.expose());
    assert_eq!(
        r::read(&mut h, &token, client::Read::Branches { prefix: boxed(b"refs/temper/") }),
        Ok(client::Answer::Branches(Box::new([])))
    );
    let head = r::object(two);
    for (name, answer) in [
        (REF, Ok(client::Answer::Commit(head))),
        (b"refs/heads/trunk", Ok(client::Answer::Commit(r::object(first)))),
        (b"refs/temper/temper/1/d", Err(client::Error::Missing)),
    ] {
        assert_eq!(r::read(&mut h, &token, client::Read::Ref { name: boxed(name) }), answer, "{name:?}");
    }
    let expected = [
        client::CommitMessage {
            id: head,
            parents: Box::new([r::object(one)]),
            message: boxed(b"second save\n"),
            time: h.domain.object(two).unwrap().time,
        },
        client::CommitMessage {
            id: r::object(one),
            parents: Box::new([r::object(first)]),
            message: boxed(b"next"),
            time: h.domain.object(one).unwrap().time,
        },
    ];
    let client::Answer::Commits { commits, more } =
        r::read(&mut h, &token, client::Read::History { head, page: 1 }).unwrap()
    else {
        panic!("history")
    };
    assert!(more, "three commits at two per page");
    for (row, expected) in commits.iter().zip(&expected) {
        assert_eq!(row.id, expected.id);
        assert_eq!(row.parents, expected.parents);
        assert_eq!(row.message, expected.message);
        assert_eq!(row.time, expected.time);
    }
    assert_eq!(commits.len(), expected.len());
    let client::Answer::Commits { commits, more } =
        r::read(&mut h, &token, client::Read::History { head, page: 2 }).unwrap()
    else {
        panic!("history")
    };
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].id, r::object(first));
    assert!(!more);
    let client::Answer::File { bytes, .. } =
        r::read(&mut h, &token, client::Read::File { head, path: boxed(b"plan.md"), max_bytes: 128 }).unwrap()
    else {
        panic!("file")
    };
    assert_eq!(&*bytes, b"plan bytes");
}

const ORGANIZATION_INSTALLATION: u64 = 1; // The fixture's all-repositories installation.
const WORKFLOW: &[u8] = b".github/workflows/ci.yml";
const WORKFLOW_CONTENT: &[u8] = b"name: ci";
const WORKFLOW_TREE: &[(&[u8], &[u8])] = &[(WORKFLOW, WORKFLOW_CONTENT)];
const WORKFLOW_REFUSAL: &[u8] = br#"{"error":"workflows","path":"LmdpdGh1Yi93b3JrZmxvd3MvY2kueW1s"}"#;
// Looks similar, but does not sit under `.github/workflows/`.
const ORDINARY_PATH: &[u8] = b".github/workflows-other/ci.yml";
const NEW_BRANCH: &[u8] = b"work";

fn git_harness() -> Harness {
    let mut h = Harness::with_workflows();
    domain::grant(&mut h.domain, REPOSITORY, f::BOT, api::Permission::Write);
    h
}

fn credentials(h: &mut Harness, scope: Requested) -> Secret {
    let response = h.mint_response(ORGANIZATION_INSTALLATION, scope);
    let (_, Document::Minted(minted)) = h.decode(DocumentKind::Minted, &response) else { panic!("minted token") };
    basic(b"x-access-token", minted.token.expose())
}

fn commit_files(h: &mut Harness, parent: u64, merge: Option<u64>, files: &[(&[u8], &[u8])]) -> u64 {
    let mut tree = List::with_capacity(u32::try_from(files.len()).unwrap());
    for (path, content) in files {
        tree.push(api::File { path: boxed(path), content: boxed(content) }).unwrap();
    }
    domain::commit_tree(&mut h.domain, &h.env.limits, Some(parent), merge, tree.into_boxed(), b"next")
        .expect("fixture commit")
}

fn workflow_refused(h: &mut Harness, request: &Call, auth: &Secret) {
    let reply = call(h, request, Some(auth));
    assert_eq!(reply.status, 403);
    assert_eq!(reply.body.as_ref(), WORKFLOW_REFUSAL);
}

#[test]
fn a_token_with_workflows_can_push_a_new_workflow() {
    for scope in [Requested::Workflows, Requested::Full] {
        let mut h = git_harness();
        let auth = credentials(&mut h, scope);
        let next = commit_files(&mut h, FIRST, None, WORKFLOW_TREE);
        let reply = call(&mut h, &push(next), Some(&auth));
        assert_eq!(reply.status, 200);
        assert_eq!(head(&h), Ok(api::Answer::Commit(next)));
    }
}

#[test]
fn a_token_without_workflows_cannot_push_a_new_workflow() {
    for (scope, withhold) in [(Requested::Contents, false), (Requested::Full, true)] {
        let mut h = git_harness();
        if withhold {
            h.service.withhold_permission(ORGANIZATION_INSTALLATION, b"workflows");
        }
        let auth = credentials(&mut h, scope);
        let next = commit_files(&mut h, FIRST, None, WORKFLOW_TREE);
        workflow_refused(&mut h, &push(next), &auth);
        assert_eq!(head(&h), Ok(api::Answer::Commit(FIRST)));
    }
}

fn known_workflow(h: &mut Harness) -> u64 {
    let before = commit_files(h, FIRST, None, WORKFLOW_TREE);
    // Set up the parent as an already uploaded workflow; this is not the push under test.
    let _answer = h
        .drive(domain::Event::Call {
            reply_to: ReplyTo::new(Token::new(77)),
            user: f::BOT,
            repository: boxed(REPOSITORY),
            op: api::Op::Git(api::Git::Push { branch: boxed(TRUNK), commit: before, expected: Some(FIRST) }),
        })
        .expect("fixture workflow push");
    before
}

#[test]
fn contents_tokens_cannot_edit_or_remove_a_workflow() {
    let mut h = git_harness();
    let before = known_workflow(&mut h);
    let auth = credentials(&mut h, Requested::Contents);
    let changed = [(WORKFLOW, b"edited".as_slice())];
    for files in [&changed[..], &[]] {
        let next = commit_files(&mut h, before, None, files);
        workflow_refused(&mut h, &update(next, before), &auth);
        assert_eq!(head(&h), Ok(api::Answer::Commit(before)));
    }
}

#[test]
fn workflow_refusals_choose_the_first_path_across_both_parent_histories() {
    let mut h = git_harness();
    let auth = credentials(&mut h, Requested::Contents);
    let other = [(b".github/workflows/z.yml".as_slice(), b"name: z".as_slice())];
    let left = commit_files(&mut h, FIRST, None, &other);
    let right = commit_files(&mut h, FIRST, None, WORKFLOW_TREE);
    let merge = commit_files(&mut h, left, Some(right), &other);
    workflow_refused(&mut h, &push(merge), &auth);
    assert_eq!(head(&h), Ok(api::Answer::Commit(FIRST)));
}

#[test]
fn branch_creation_refuses_commits_with_new_workflow_changes() {
    let mut h = git_harness();
    let auth = credentials(&mut h, Requested::Contents);
    let commit = commit_files(&mut h, FIRST, None, WORKFLOW_TREE);
    for request in [
        Call::Create { repository: boxed(REPOSITORY), branch: boxed(NEW_BRANCH), commit },
        Call::PushNew { repository: boxed(REPOSITORY), branch: boxed(NEW_BRANCH), commit },
    ] {
        workflow_refused(&mut h, &request, &auth);
        assert_eq!(branch_head(&h, NEW_BRANCH), Err(api::Error::Missing(api::What::Branch)));
    }
}

#[test]
fn an_unchanged_workflow_does_not_guard_ordinary_pushes() {
    let mut h = git_harness();
    let mut parent = known_workflow(&mut h);
    for (scope, edit) in [
        (Requested::Contents, b"first edit".as_slice()),
        (Requested::Full, b"second edit"),
        (Requested::Workflows, b"third edit"),
    ] {
        let auth = credentials(&mut h, scope);
        let next = commit_files(&mut h, parent, None, &[(WORKFLOW, WORKFLOW_CONTENT), (ORDINARY_PATH, edit)]);
        let reply = call(&mut h, &update(next, parent), Some(&auth));
        assert_eq!(reply.status, 200);
        assert_eq!(head(&h), Ok(api::Answer::Commit(next)));
        parent = next;
    }
}

#[test]
fn ordinary_branch_creation_works_with_any_token_scope() {
    const EXISTING_COMMIT_BRANCH: &[u8] = b"existing-commit";
    for scope in [Requested::Contents, Requested::Full, Requested::Workflows] {
        let mut h = git_harness();
        let auth = credentials(&mut h, scope);
        let known = known_workflow(&mut h);
        let new = commit_files(&mut h, known, None, &[(WORKFLOW, WORKFLOW_CONTENT), (ORDINARY_PATH, b"ordinary file")]);
        for (request, branch, expected) in [
            (
                Call::Create { repository: boxed(REPOSITORY), branch: boxed(EXISTING_COMMIT_BRANCH), commit: known },
                EXISTING_COMMIT_BRANCH,
                known,
            ),
            (Call::PushNew { repository: boxed(REPOSITORY), branch: boxed(NEW_BRANCH), commit: new }, NEW_BRANCH, new),
        ] {
            let reply = call(&mut h, &request, Some(&auth));
            assert_eq!(reply.status, 200);
            assert_eq!(branch_head(&h, branch), Ok(api::Answer::Commit(expected)));
        }
    }
}
