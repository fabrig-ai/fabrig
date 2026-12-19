//! A branch-file read resolves its branch and bound before the forge is asked, renders its first phase as the
//! branch read it is, and reads the file at the head the branch answered.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
use super::super::{CallAnswer, CallKey, Domain, Work, forge};
use super::{adopted, change_start_fixture};
use crate::route::host_route::{Flight, FlightRender};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Error, Read, Repository};
use skein_lib::{Env, ReplyTo, Token};

const BRANCH: &str = "forge/forge.example/org/repo/branch";
const REPOSITORY: &str = "forge/forge.example/org/repo";
const RIGHT: Token = Token::new(502);
const KEY: CallKey = CallKey { task: 1, attempt: 1, completion: 1, position: 1 };

fn domain_with_flight(render: FlightRender) -> (Domain, Env<crate::Limits>) {
    let (mut domain, env, context) = change_start_fixture();
    let mut flight = Flight::new(KEY, b"call".as_slice().into(), b"read_file".as_slice().into(), render);
    flight.project = Some(context.project);
    domain.host_calls.begin_render(RIGHT, flight).unwrap();
    (domain, env)
}

fn forge_read(domain: &mut Domain) -> Option<(Repository, Read)> {
    for work in &domain.work {
        if let Work::Forge(forge::Event::Client(skein_forge_client::Event::Read { repository, read, .. })) = work {
            return Some((*repository, read.clone()));
        }
    }
    None
}

fn call(domain: &mut Domain, env: &Env<crate::Limits>, tool: crate::Tool) {
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let body = crate::Call { completion: 1, position: 1, tool };
    crate::route::tools::relay_payload(domain, env, &mut decision, ReplyTo::new(RIGHT), KEY, body, None, None);
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, false);
}

fn file(branch: &[u8], max_bytes: u32) -> crate::Tool {
    crate::Tool::ReadBranchFile { repository: None, branch: branch.into(), path: b"file".as_slice().into(), max_bytes }
}

fn named(read: Read) -> crate::Tool {
    crate::Tool::ReadNamed { repository: None, read }
}

#[test]
fn a_branch_read_names_the_default_branch_and_the_answer_bound_before_the_forge_is_asked() {
    let provider = adopted(1).provider;
    let default = adopted(1).settings.default_branch;
    let (_, env, _) = change_start_fixture();
    let bound = env.limits.forge.client.answer_bytes;
    let branch = |name: &[u8]| Read::Branch { branch: name.into() };
    let protection = |name: &[u8]| Read::Protection { branch: name.into() };
    let phase = |name: &[u8], max_bytes| FlightRender::BranchFile {
        repository: provider,
        branch: name.into(),
        path: b"file".as_slice().into(),
        max_bytes,
    };
    let read = |read: Read| FlightRender::ForgeRead(Box::new(read));
    // The tool, the read the forge is asked first, and what the call waits to render afterwards.
    let rows = [
        (named(Read::Branch { branch: Box::new([]) }), branch(&default), read(branch(&default))),
        (named(Read::Protection { branch: Box::new([]) }), protection(&default), read(protection(&default))),
        (file(b"main", 0), branch(b"main"), phase(b"main", bound)),
        (file(b"", 0), branch(&default), phase(&default, bound)),
        (file(b"main", 2), branch(b"main"), phase(b"main", 2)),
        (file(b"missing", 0), branch(b"missing"), phase(b"missing", bound)),
    ];
    for (tool, first, waiting) in rows {
        let (mut domain, env) = domain_with_flight(FlightRender::Plain);
        call(&mut domain, &env, tool.clone());
        assert_eq!(forge_read(&mut domain), Some((provider, first)), "{tool:?}");
        let flight = domain.host_calls.render(&RIGHT).expect("the call's flight");
        assert_eq!(format!("{:?}", flight.render), format!("{waiting:?}"), "{tool:?}");
        assert_eq!(domain.forge_reading.len(), 1, "{tool:?}: one read is in flight for the call");
    }
}

#[test]
fn a_branch_answer_starts_the_file_read_at_that_head_and_any_other_answer_renders_the_branch() {
    let provider = adopted(1).provider;
    let head = [7; 32];
    let branch = Read::Branch { branch: b"main".as_slice().into() };
    let file = Read::File { head, path: b"file".as_slice().into(), max_bytes: 2 };
    for (answer, next, rendered) in [
        (Ok(Answer::Commit(head)), Some(file.clone()), file.clone()),
        (Err(Error::Missing), None, branch.clone()),
        (Err(Error::Forbidden), None, branch.clone()),
        (Ok(Answer::Protection(None)), None, branch),
    ] {
        let render = FlightRender::BranchFile {
            repository: provider,
            branch: b"main".as_slice().into(),
            path: b"file".as_slice().into(),
            max_bytes: 2,
        };
        let (mut domain, env) = domain_with_flight(render);
        domain.limits.authority.segments = env.limits.authority.segments;
        crate::route::host_route::read(
            &mut domain,
            ReplyTo::new(RIGHT),
            CallAnswer::ForgeRead(Box::new(answer.clone())),
        );
        let flight = domain.host_calls.render(&RIGHT).expect("the call's flight stays for its last phase");
        let rendered = FlightRender::ForgeRead(Box::new(rendered));
        assert_eq!(format!("{:?}", flight.render), format!("{rendered:?}"), "{answer:?}");
        assert_eq!(forge_read(&mut domain), next.map(|read| (provider, read)), "{answer:?}");
    }
}

#[test]
fn a_read_naming_no_adopted_repository_is_refused_naming_the_ones_there_are() {
    let unknown = Some(Box::from(b"org/unknown".as_slice()));
    for tool in [
        crate::Tool::ReadBranchFile {
            repository: unknown.clone(),
            branch: Box::new([]),
            path: b"file".as_slice().into(),
            max_bytes: 0,
        },
        crate::Tool::ReadNamed { repository: unknown.clone(), read: Read::Branch { branch: Box::new([]) } },
    ] {
        let (mut domain, env) = domain_with_flight(FlightRender::Plain);
        call(&mut domain, &env, tool.clone());
        assert_eq!(forge_read(&mut domain), None, "{tool:?}: no read reaches the forge");
        assert!(domain.forge_reading.is_empty());
        let crate::Request::Worker(crate::WorkerRequest::Deliver(crate::Delivery::Host(host))) =
            crate::tests::host_ports::next(&mut domain, &env)
        else {
            panic!("{tool:?}: the refusal is delivered for rendering")
        };
        let crate::HostDelivery::Render { answer: CallAnswer::ReadRepositoryRefused { named, repositories }, .. } =
            *host
        else {
            panic!("{tool:?}: a repository refusal")
        };
        assert_eq!(named.as_deref(), Some(b"org/unknown".as_slice()));
        assert_eq!(repositories.len(), 1, "{tool:?}: the one adopted repository is named");
    }
}

/// The authority names a tool's reads are judged by, one per check, as slash-joined segments.
fn authority_names(domain: &Domain, tool: &crate::Tool) -> Vec<String> {
    let project = domain.forge.repository(adopted(1).provider).unwrap().project;
    let mut checks = skein_lib::List::with_capacity(5);
    super::super::reads::checks(domain, project, tool, &mut checks);
    checks
        .iter()
        .map(|check| {
            let jig_domain_core::engine::host::CallCheck::Read(effect) = check else { panic!("a read check") };
            let segments: Vec<_> =
                effect.name.segments.iter().map(|segment| String::from_utf8_lossy(segment)).collect();
            segments.join("/")
        })
        .collect()
}

#[test]
fn a_branch_file_read_is_judged_by_its_branch_then_by_the_repositorys_file_authority() {
    let (mut domain, env, _) = change_start_fixture();
    domain.limits.authority.segments = env.limits.authority.segments;
    let default = format!("{BRANCH}/main");
    let other = format!("{BRANCH}/other");
    for (tool, expected) in [
        (file(b"", 0), vec![default.as_str(), REPOSITORY]),
        (file(b"main", 0), vec![default.as_str(), REPOSITORY]),
        (file(b"other", 0), vec![other.as_str(), REPOSITORY]),
        (file(b"other", 2), vec![other.as_str(), REPOSITORY]),
        (named(Read::Branch { branch: Box::new([]) }), vec![default.as_str()]),
        (named(Read::Branch { branch: b"other".as_slice().into() }), vec![other.as_str()]),
    ] {
        assert_eq!(authority_names(&domain, &tool), expected, "{tool:?}");
    }
}
